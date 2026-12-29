use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;

use super::guest::{SILENCE, explain, reach};
use super::things::{Act, Change, Found, Index, Key, Kind, Plan, Thing, plan};
use super::wire::{Line, Trouble};
use super::{Asked, Device, Told, name, told};
use crate::cloud::Account;
use crate::state::{Brought, OrrynState, SharedState};

pub const SYNC: &str = "Keep chats in sync";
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
        state.computers().filter(|account| account.sync).map(|account| account.id.clone()).collect()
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
    let Some(account) = state.read().computers().find(|account| account.id == id && account.sync).cloned() else {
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
    }
}

fn picture(id: &str, state: &SharedState) -> Option<String> {
    let held = {
        let state = state.read();
        let all = state.sessions.iter().flat_map(crate::state::pictures);
        all.into_iter().find(|picture| picture.id == id && !picture.bytes.is_empty()).map(|picture| picture.bytes.clone())
    };
    held.or_else(|| crate::state::read_picture(id)).map(|bytes| STANDARD.encode(bytes))
}

fn fill<E>(thing: &mut Thing, state: &SharedState, mut ask: impl FnMut(&str) -> Result<Option<String>, E>) -> Result<(), E> {
    for picture in thing.pictures() {
        if state.read().has_picture(&picture.id) {
            continue;
        }
        if let Some(bytes) = ask(&picture.id)?.and_then(|text| STANDARD.decode(text).ok()) {
            picture.bytes = bytes.into();
        }
    }
    Ok(())
}

pub(super) fn serve(line: &Line, device: &Device, state: &SharedState) {
    let refusal = || {
        let state = state.read();
        let on = state.settings.share && state.devices.iter().any(|known| known.key == device.key && known.sync);
        match (on, state.sealed()) {
            (true, false) => None,
            (true, true) => Some(format!("{} cannot open its saved chats right now", name())),
            _ => Some(format!("Turn on \"{SYNC}\" for this device in Orryn on {} too, under Your devices", name())),
        }
    };
    if let Some(why) = refusal() {
        let _ = line.say(&Told::Refused(why));
        return;
    }
    let mut said = line.say(&Told::Index(OrrynState::index(state)));
    while said.is_ok() {
        let words = match line.hear::<Asked>(PATIENCE) {
            Ok(Some(words)) => words,
            _ => return,
        };
        if let Some(why) = refusal() {
            let _ = line.say(&Told::Refused(why));
            return;
        }
        said = match words {
            Asked::Fetch(keys) => line.say(&Told::Things(find(&keys, state))),
            Asked::Picture(id) => line.say(&Told::Picture(picture(&id, state))),
            Asked::Keep(changes) => match keep(line, changes, state) {
                Ok(kept) => line.say(&Told::Kept(kept)),
                Err(trouble) => Err(trouble),
            },
            _ => return,
        };
    }
}

fn find(keys: &[Key], state: &SharedState) -> Vec<Option<Found>> {
    let mut heavy = 0;
    let mut found = Vec::new();
    for key in keys {
        if heavy >= HEAVY {
            break;
        }
        let thing = state.read().thing(key);
        heavy += thing.as_ref().map_or(0, weight);
        found.push(thing.map(|thing| Found { print: thing.print(), thing }));
    }
    found
}

fn keep(line: &Line, mut changes: Vec<Change>, state: &SharedState) -> Result<Vec<Option<String>>, Trouble> {
    for thing in changes.iter_mut().filter_map(|change| change.thing.as_mut()) {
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
        if now.as_ref().is_some_and(|now| now.busy) || now.map(|now| now.print) != over {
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
}

pub(super) fn round(account: &Account, state: &SharedState) -> Result<(), String> {
    if state.read().sealed() {
        return Err("The saved chats here cannot be opened right now. Restart Orryn to try again".into());
    }
    let round = Round { line: reach(account, state)?, account, state };
    let Told::Index(there) = round.ask(&Asked::Index)? else {
        return Err(round.lost(&Trouble::Lost));
    };
    let ties = state.read().ties_with(&account.id);
    let plans = plan(&OrrynState::index(state), &there, &ties);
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
    round.settle(&lost, ties);
    give.extend(round.fetch(take)?);
    round.give(give, &there)?;
    round.line.finish();
    Ok(())
}

impl Round<'_> {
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
            words = self.ask(&Asked::Given(picture(&id, self.state)))?;
        }
        let Told::Kept(kept) = words else {
            return Err(self.lost(&Trouble::Lost));
        };
        let ties = keys.into_iter().zip(mine).zip(kept).filter_map(|((key, mine), theirs)| Some((key, mine.zip(Some(theirs?)))));
        self.state.write().tie(&self.account.id, ties);
        Ok(())
    }
}
