use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;

use super::guest::{SILENCE, explain, reach};
use super::things::{Act, Change, Found, Index, Key, Kind, Plan, TALKS, Thing, Tie, plan};
use super::wire::{Line, Trouble};
use super::{Asked, Device, Told, name, told};
use crate::cloud::Account;
use crate::state::{Brought, OrrynState, SharedState};

pub const SYNC: &str = "Keep chats in sync";
pub const SYNC_ABOUT: &str = "Keep me and my people in sync";
pub const SYNC_PAPERS: &str = "Keep my documents in sync";
const EVERY: Duration = Duration::from_secs(60);
const LATER: Duration = Duration::from_secs(300);
const SOON: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(30);
const HANDFUL: usize = 40;
const HEAVY: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Busy,
    Done(i64),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Talks,
    Own,
}

impl Part {
    fn of(self, all: BTreeSet<Kind>) -> BTreeSet<Kind> {
        all.into_iter().filter(|kind| TALKS.contains(kind) == (self == Self::Talks)).collect()
    }
}

fn names(kinds: &BTreeSet<Kind>) -> String {
    let all = [(Kind::Chat, SYNC), (Kind::About, SYNC_ABOUT), (Kind::Paper, SYNC_PAPERS)];
    let named: Vec<String> = all.iter().filter(|(kind, _)| kinds.contains(kind)).map(|(_, name)| format!("\"{name}\"")).collect();
    named.join(" and ")
}

fn unshared(kinds: &BTreeSet<Kind>, there: &str) -> String {
    format!("Turn on {} for this device in Orryn on {there} too, under Your devices", names(kinds))
}

static PHASES: Mutex<BTreeMap<String, Phase>> = Mutex::new(BTreeMap::new());
static DUE: Mutex<Option<Instant>> = Mutex::new(None);

pub fn phase(id: &str) -> Option<Phase> {
    PHASES.lock().get(id).cloned()
}

pub fn hurry() {
    let soon = Instant::now() + SOON;
    let mut due = DUE.lock();
    *due = Some(due.map_or(soon, |due| due.min(soon)));
}

pub fn tend(state: &SharedState) -> Option<Duration> {
    let with: Vec<String> = {
        let state = state.read();
        state.computers().filter(|account| !account.shares().is_empty()).map(|account| account.id.clone()).collect()
    };
    if with.is_empty() {
        return None;
    }
    let now = Instant::now();
    let mut due = DUE.lock();
    if due.is_none_or(|due| due <= now) {
        let away = with.iter().all(|id| matches!(phase(id), Some(Phase::Failed(_))));
        *due = Some(now + if away { LATER } else { EVERY });
        for id in &with {
            start(id, state);
        }
    }
    due.map(|due| due.saturating_duration_since(now))
}

pub fn start(id: &str, state: &SharedState) {
    let found = state.read().computers().find(|account| account.id == id && !account.shares().is_empty()).cloned();
    let Some(account) = found else {
        return;
    };
    if PHASES.lock().insert(id.to_string(), Phase::Busy) == Some(Phase::Busy) {
        return;
    }
    let state = state.clone();
    let round = move || {
        let phase = match round(&account, &state) {
            Ok(()) => Phase::Done(chrono::Utc::now().timestamp()),
            Err(problem) => Phase::Failed(problem),
        };
        PHASES.lock().insert(account.id, phase);
        told();
    };
    if std::thread::Builder::new().name("orryn-sync".into()).spawn(round).is_err() {
        PHASES.lock().remove(id);
    }
}

fn weight(thing: &Thing) -> usize {
    match thing {
        Thing::Chat(chat) => chat.every_message().map(|message| message.body.len() + 2_000 * message.blocks.len()).sum(),
        Thing::Memory(memory) => memory.text.len(),
        Thing::Project(project) => project.files.iter().map(|file| file.text.len()).sum(),
        Thing::About(profile) => profile.photo.len(),
        Thing::Person(person) => person.photo.len(),
        Thing::Paper(_) => 0,
    }
}

fn bytes(id: &str, state: &SharedState, kinds: &BTreeSet<Kind>) -> Option<String> {
    let state = state.read();
    let found = if kinds.contains(&Kind::Paper) {
        let copy = state.personal.papers.iter().flat_map(|paper| &paper.copies).find(|copy| copy.id == id);
        copy.and_then(|copy| state.copy_of(copy).ok())
    } else if kinds.contains(&Kind::Chat) {
        let mut all = state.sessions.iter().flat_map(crate::state::pictures);
        let held = all.find(|picture| picture.id == id && !picture.bytes.is_empty()).map(|picture| picture.bytes.clone());
        held.or_else(|| crate::state::read_picture(id).map(Into::into))
    } else {
        None
    };
    found.map(|bytes| STANDARD.encode(bytes))
}

fn fill<E>(thing: &mut Thing, state: &SharedState, mut ask: impl FnMut(&str) -> Result<Option<String>, E>) -> Result<(), E> {
    let paper = matches!(thing, Thing::Paper(_));
    for (id, bytes) in thing.missing() {
        let known = state.read();
        if if paper { known.has_copy(id) } else { known.has_picture(id) } {
            continue;
        }
        drop(known);
        if let Some(found) = ask(id)?.and_then(|text| STANDARD.decode(text).ok()) {
            *bytes = found.into();
        }
    }
    Ok(())
}

pub(super) fn serve(line: &Line, device: &Device, state: &SharedState, part: Part) {
    let allowed = || {
        let state = state.read();
        let known = state.devices.iter().find(|known| known.key == device.key).filter(|_| state.settings.share);
        let kinds = part.of(known.map(Device::shares).unwrap_or_default());
        match (kinds.is_empty(), state.sealed()) {
            (false, false) => Ok(kinds),
            (false, true) => Err(format!("{} cannot open what it has saved right now", name())),
            (true, _) => Err(unshared(&part.of(Kind::ALL.into()), &name())),
        }
    };
    let kinds = match allowed() {
        Ok(kinds) => kinds,
        Err(why) => {
            let _ = line.say(&Told::Refused(why));
            return;
        }
    };
    let mut said = line.say(&Told::Index(Index { kinds: kinds.clone(), ..OrrynState::index(state, &kinds) }));
    while said.is_ok() {
        let words = match line.hear::<Asked>(PATIENCE) {
            Ok(Some(words)) => words,
            _ => return,
        };
        let kinds = match allowed() {
            Ok(kinds) => kinds,
            Err(why) => {
                let _ = line.say(&Told::Refused(why));
                return;
            }
        };
        said = match words {
            Asked::Fetch(keys) => line.say(&Told::Things(find(&keys, state, &kinds))),
            Asked::Picture(id) => line.say(&Told::Picture(bytes(&id, state, &kinds))),
            Asked::Keep(changes) => match keep(line, changes, state, &kinds) {
                Ok(kept) => line.say(&Told::Kept(kept)),
                Err(trouble) => Err(trouble),
            },
            _ => return,
        };
    }
}

fn find(keys: &[Key], state: &SharedState, kinds: &BTreeSet<Kind>) -> Vec<Option<Found>> {
    let mut heavy = 0;
    let mut found = Vec::new();
    for key in keys {
        if heavy >= HEAVY {
            break;
        }
        let thing = state.read().thing(key).filter(|_| kinds.contains(&key.kind));
        heavy += thing.as_ref().map_or(0, weight);
        found.push(thing.map(|thing| Found { print: thing.print(), thing }));
    }
    found
}

fn keep(
    line: &Line,
    mut changes: Vec<Change>,
    state: &SharedState,
    allowed: &BTreeSet<Kind>,
) -> Result<Vec<Option<String>>, Trouble> {
    let may = |key: &Key| allowed.contains(&key.kind);
    for thing in changes.iter_mut().filter(|change| may(&change.key)).filter_map(|change| change.thing.as_mut()) {
        fill(thing, state, |id| {
            line.say(&Told::Want(id.to_string()))?;
            match line.hear::<Asked>(SILENCE)? {
                Some(Asked::Given(picture)) => Ok(picture),
                _ => Err(Trouble::Lost),
            }
        })?;
    }
    let kinds: BTreeSet<Kind> = changes.iter().map(|change| change.key.kind).collect();
    let mut state = state.write();
    let mut kept = Vec::new();
    for Change { key, over, thing } in changes {
        let now = state.entry(&key);
        if !may(&key) || now.as_ref().is_some_and(|now| now.busy) || now.map(|now| now.print) != over {
            kept.push(None);
            continue;
        }
        kept.push(match thing {
            Some(thing) if thing.key() == key => match state.bring(thing) {
                Brought::Whole => state.entry(&key).map(|now| now.print),
                Brought::Mixed | Brought::Full => None,
            },
            Some(_) => None,
            None => {
                state.lose(&key);
                Some(String::new())
            }
        });
    }
    state.settle(&kinds);
    drop(state);
    told();
    Ok(kept)
}

struct Gift {
    key: Key,
    over: Option<String>,
    drop: bool,
}

struct Round<'a> {
    line: Arc<Line>,
    account: &'a Account,
    state: &'a SharedState,
    kinds: BTreeSet<Kind>,
}

pub(super) fn round(account: &Account, state: &SharedState) -> Result<(), String> {
    if state.read().sealed() {
        return Err("What is saved here cannot be opened right now. Restart Orryn to try again".into());
    }
    let shares = account.shares();
    let (talks, own) = (Part::Talks.of(shares.clone()), Part::Own.of(shares));
    let first = if talks.is_empty() { Ok(()) } else { exchange(account, state, talks, &Asked::Index) };
    if own.is_empty() {
        return first;
    }
    if !account.personal {
        return first.and(Err(format!("Install the newest Orryn on {} to keep this in sync", account.name)));
    }
    first.and(exchange(account, state, own, &Asked::Own))
}

fn exchange(account: &Account, state: &SharedState, wanted: BTreeSet<Kind>, words: &Asked) -> Result<(), String> {
    let mut round = Round { line: reach(account, state)?, account, state, kinds: wanted };
    let Told::Index(there) = round.ask(words)? else {
        return Err(round.lost(&Trouble::Lost));
    };
    let mut closed = BTreeSet::new();
    if !there.kinds.is_empty() {
        closed = round.kinds.difference(&there.kinds).copied().collect();
        round.kinds.retain(|kind| there.kinds.contains(kind));
    }
    round.run(there.only(&round.kinds))?;
    if closed.is_empty() { Ok(()) } else { Err(unshared(&closed, &account.name)) }
}

impl Round<'_> {
    fn run(&self, there: Index) -> Result<(), String> {
        let ties: Vec<Tie> = {
            let ties = self.state.read().ties_with(&self.account.id);
            ties.into_iter().filter(|tie| self.kinds.contains(&tie.key.kind)).collect()
        };
        let plans = plan(&OrrynState::index(self.state, &self.kinds), &there, &ties);
        let (mut take, mut give) = (Vec::new(), Vec::new());
        let (mut ties, mut lost) = (Vec::new(), Vec::new());
        for plan in plans {
            match plan.act {
                Act::Take | Act::Blend => take.push(plan),
                Act::Give => give.push(Gift { key: plan.key, over: plan.theirs, drop: false }),
                Act::Drop => give.push(Gift { key: plan.key, over: plan.theirs, drop: true }),
                Act::Lose => lost.push(plan),
                Act::Tie => ties.push((plan.key, plan.mine.zip(plan.theirs))),
                Act::Untie => ties.push((plan.key, None)),
            }
        }
        self.settle(&lost, ties);
        give.extend(self.fetch(take)?);
        self.give(give, &there)?;
        self.line.finish();
        Ok(())
    }

    fn lost(&self, trouble: &Trouble) -> String {
        explain(&self.account.name, trouble)
    }

    fn ask(&self, words: &Asked) -> Result<Told<'static>, String> {
        self.line.say(words).map_err(|trouble| self.lost(&trouble))?;
        match self.line.hear::<Told>(SILENCE).map_err(|trouble| self.lost(&trouble))? {
            Some(Told::Refused(why)) => Err(why),
            Some(words) => Ok(words),
            None => Err(self.lost(&Trouble::Lost)),
        }
    }

    fn settle(&self, lost: &[Plan], mut ties: Vec<(Key, Option<(String, String)>)>) {
        let mut state = self.state.write();
        let mut kinds = BTreeSet::new();
        for plan in lost {
            if state.entry(&plan.key).map(|now| now.print) == plan.mine {
                state.lose(&plan.key);
                kinds.insert(plan.key.kind);
                ties.push((plan.key.clone(), None));
            }
        }
        if !kinds.is_empty() {
            state.settle(&kinds);
        }
        if !ties.is_empty() {
            state.tie(&self.account.id, ties);
        }
    }

    fn fetch(&self, mut take: Vec<Plan>) -> Result<Vec<Gift>, String> {
        let mut back = Vec::new();
        while !take.is_empty() {
            let keys = take.iter().take(HANDFUL).map(|plan| plan.key.clone()).collect();
            let Told::Things(mut found) = self.ask(&Asked::Fetch(keys))? else {
                return Err(self.lost(&Trouble::Lost));
            };
            if found.is_empty() || found.len() > take.len() {
                return Err(self.lost(&Trouble::Lost));
            }
            for one in found.iter_mut().flatten() {
                fill(&mut one.thing, self.state, |id| match self.ask(&Asked::Picture(id.to_string()))? {
                    Told::Picture(picture) => Ok(picture),
                    _ => Err(self.lost(&Trouble::Lost)),
                })?;
            }
            let plans: Vec<Plan> = take.drain(..found.len()).collect();
            back.extend(self.bring(plans.into_iter().zip(found)));
        }
        Ok(back)
    }

    fn bring(&self, all: impl Iterator<Item = (Plan, Option<Found>)>) -> Vec<Gift> {
        let mut state = self.state.write();
        let (mut ties, mut back, mut kinds) = (Vec::new(), Vec::new(), BTreeSet::new());
        for (plan, found) in all {
            let Some(Found { print, thing }) = found.filter(|found| found.thing.key() == plan.key) else {
                continue;
            };
            let here = state.entry(&plan.key);
            if here.as_ref().is_some_and(|here| here.busy) || here.map(|here| here.print) != plan.mine {
                continue;
            }
            let (kept, copy, mut changed) = match state.thing(&plan.key).filter(|_| plan.act == Act::Blend) {
                Some(mine) => {
                    let theirs = thing.print();
                    let (kept, copy) = mine.blend(thing);
                    let changed = kept.print() != theirs;
                    (kept, copy, changed)
                }
                None => (thing, None, false),
            };
            kinds.insert(plan.key.kind);
            match state.bring(kept) {
                Brought::Full => continue,
                Brought::Mixed => changed = true,
                Brought::Whole => {}
            }
            if let Some(copy) = copy {
                let key = copy.key();
                if state.bring(copy) != Brought::Full {
                    back.push(Gift { key, over: None, drop: false });
                }
            }
            if changed {
                back.push(Gift { key: plan.key, over: Some(print), drop: false });
            } else if let Some(now) = state.entry(&plan.key) {
                ties.push((plan.key, Some((now.print, print))));
            }
        }
        state.settle(&kinds);
        state.tie(&self.account.id, ties);
        drop(state);
        told();
        back
    }

    fn give(&self, give: Vec<Gift>, there: &Index) -> Result<(), String> {
        let mut room = there.room;
        let mut give = give.into_iter().peekable();
        while give.peek().is_some() {
            let (mut changes, mut mine, mut heavy) = (Vec::new(), Vec::new(), 0);
            while changes.len() < HANDFUL && heavy < HEAVY {
                let Some(Gift { key, over, drop }) = give.next() else {
                    break;
                };
                let (entry, thing) = {
                    let state = self.state.read();
                    (state.entry(&key), state.thing(&key))
                };
                if entry.as_ref().is_some_and(|entry| entry.busy) || entry.is_none() != drop {
                    continue;
                }
                if over.is_none() && entry.as_ref().is_some_and(|entry| entry.loose) {
                    if room == 0 {
                        continue;
                    }
                    room -= 1;
                }
                heavy += thing.as_ref().map_or(0, weight);
                mine.push(entry.map(|entry| entry.print));
                changes.push(Change { key, over, thing });
            }
            if !changes.is_empty() {
                self.hand_over(changes, mine)?;
            }
        }
        Ok(())
    }

    fn hand_over(&self, changes: Vec<Change>, mine: Vec<Option<String>>) -> Result<(), String> {
        let keys: Vec<Key> = changes.iter().map(|change| change.key.clone()).collect();
        let mut words = self.ask(&Asked::Keep(changes))?;
        while let Told::Want(id) = words {
            words = self.ask(&Asked::Given(bytes(&id, self.state, &self.kinds)))?;
        }
        let Told::Kept(kept) = words else {
            return Err(self.lost(&Trouble::Lost));
        };
        let ties = keys.into_iter().zip(mine).zip(kept).filter_map(|((key, mine), theirs)| Some((key, mine.zip(Some(theirs?)))));
        self.state.write().tie(&self.account.id, ties);
        Ok(())
    }
}
