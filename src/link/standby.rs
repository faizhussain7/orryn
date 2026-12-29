use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use super::guest::{SILENCE, reach};
use super::host::{Seat, here, serve, welcomes};
use super::wire::Line;
use super::{Asked, Device, Told, learnt, told};
use crate::cloud::Account;
use crate::state::{OrrynState, SharedState};

const QUIET: Duration = Duration::from_secs(80);
const FRESH: Duration = Duration::from_secs(100);
const FIRST: Duration = Duration::from_secs(5);
const LONGEST: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Standing {
    #[default]
    Trying,
    Ready,
    Old,
}

#[derive(Default)]
struct Now {
    over: bool,
    hurry: bool,
    standing: Standing,
    line: Option<Arc<Line>>,
}

struct Keeper {
    key: String,
    now: Mutex<Now>,
    said: Condvar,
}

enum End {
    Asked(Arc<Line>, Box<Asked<'static>>),
    Old,
    Lost,
}

static KEEPERS: LazyLock<Mutex<HashMap<String, Arc<Keeper>>>> = LazyLock::new(Mutex::default);
static HOME: OnceLock<SharedState> = OnceLock::new();
static PAUSED: AtomicBool = AtomicBool::new(false);
static HEARD: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

impl Keeper {
    fn end(&self) {
        let mut now = self.now.lock();
        now.over = true;
        if let Some(line) = now.line.take() {
            line.close();
        }
        self.said.notify_all();
    }

    fn turn_to(&self, standing: Standing, line: Option<Arc<Line>>) -> bool {
        let mut now = self.now.lock();
        now.standing = standing;
        now.line = line;
        let on = !now.over;
        drop(now);
        told();
        on
    }

    fn rest(&self, time: Duration) -> bool {
        let mut now = self.now.lock();
        if !now.over && !now.hurry {
            self.said.wait_for(&mut now, time);
        }
        now.hurry = false;
        !now.over
    }
}

pub fn note(id: &str) {
    HEARD.lock().insert(id.to_string(), Instant::now());
}

pub(super) fn heard(id: &str) -> bool {
    standing(id) == Some(Standing::Ready) || HEARD.lock().get(id).is_some_and(|at| at.elapsed() < FRESH)
}

pub fn standing(id: &str) -> Option<Standing> {
    KEEPERS.lock().get(id).map(|keeper| keeper.now.lock().standing)
}

fn pairs(state: &OrrynState) -> Vec<(Account, Device)> {
    if !state.settings.share {
        return Vec::new();
    }
    let ours = state.computers().filter(|account| !account.base.is_empty());
    ours.filter_map(|account| {
        let device = state.devices.iter().find(|device| device.key == account.key)?;
        Some((account.clone(), device.clone()))
    })
    .collect()
}

pub(super) fn sync(state: &SharedState) {
    let _ = HOME.set(state.clone());
    let wanted = if PAUSED.load(Ordering::Acquire) { Vec::new() } else { pairs(&state.read()) };
    let mut keepers = KEEPERS.lock();
    keepers.retain(|id, keeper| {
        let stays = wanted.iter().any(|(account, _)| account.id == *id && account.key == keeper.key);
        if !stays {
            keeper.end();
        }
        stays
    });
    for (account, _) in &wanted {
        if keepers.contains_key(&account.id) {
            continue;
        }
        let keeper = Arc::new(Keeper { key: account.key.clone(), now: Mutex::default(), said: Condvar::new() });
        let (id, shared, mine) = (account.id.clone(), state.clone(), keeper.clone());
        let spawned = std::thread::Builder::new().name("orryn-standby".into()).spawn(move || run(&mine, &id, &shared));
        if spawned.is_ok() {
            keepers.insert(account.id.clone(), keeper);
        }
    }
    drop(keepers);
    let names: Vec<&str> = wanted.iter().map(|(account, _)| account.name.as_str()).collect();
    crate::background::stand_by(&names);
}

#[cfg(target_os = "android")]
pub fn pause() {
    PAUSED.store(true, Ordering::Release);
    if let Some(state) = HOME.get() {
        sync(state);
        told();
    }
}

pub fn back() {
    if PAUSED.swap(false, Ordering::AcqRel)
        && let Some(state) = HOME.get()
    {
        sync(state);
    }
    hurry(false);
}

pub fn hurry(moved: bool) {
    for keeper in KEEPERS.lock().values() {
        let mut now = keeper.now.lock();
        if let Some(line) = now.line.take_if(|_| moved) {
            line.close();
        }
        now.hurry = moved || now.standing != Standing::Ready;
        keeper.said.notify_all();
    }
}

fn run(keeper: &Keeper, id: &str, state: &SharedState) {
    let mut wait = FIRST;
    loop {
        let found = pairs(&state.read()).into_iter().find(|(account, _)| account.id == id && account.key == keeper.key);
        let Some((account, device)) = found else {
            return;
        };
        let start = Instant::now();
        let standing = match stand(keeper, &account, &device, state) {
            End::Asked(line, words) => {
                wait = FIRST;
                if !keeper.turn_to(Standing::Ready, None) {
                    return;
                }
                let shared = state.clone();
                let _ = std::thread::Builder::new().name("orryn-link".into()).spawn(move || {
                    let _seat = Seat::take();
                    serve(&line, &device, &shared, *words);
                    line.finish();
                });
                continue;
            }
            End::Old => {
                wait = LONGEST;
                Standing::Old
            }
            End::Lost => {
                if start.elapsed() > LONGEST {
                    wait = FIRST;
                }
                Standing::Trying
            }
        };
        if !keeper.turn_to(standing, None) || !keeper.rest(wait) {
            return;
        }
        wait = (wait * 2).min(LONGEST);
    }
}

fn stand(keeper: &Keeper, account: &Account, device: &Device, state: &SharedState) -> End {
    let Ok(line) = reach(account, state) else {
        return End::Lost;
    };
    if line.say(&Asked::Wait(here(device, state))).is_err() {
        return End::Lost;
    }
    match line.hear::<Told>(SILENCE) {
        Ok(Some(Told::Here(there))) => learnt(&account.id, there, state),
        Ok(_) => return End::Lost,
        Err(_) => return End::Old,
    }
    if !keeper.turn_to(Standing::Ready, Some(line.clone())) {
        return End::Lost;
    }
    while let Ok(Some(words)) = line.hear::<Asked>(QUIET) {
        note(&account.id);
        match words {
            _ if !welcomes(device, state) => break,
            Asked::Look if line.say(&Told::Here(here(device, state))).is_ok() => {}
            Asked::Look => break,
            words => return End::Asked(line, Box::new(words)),
        }
    }
    line.close();
    End::Lost
}
