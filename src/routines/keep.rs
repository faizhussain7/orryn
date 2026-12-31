use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::Local;
use parking_lot::{Condvar, Mutex};

use super::watch::{Change, compare, marks};
use super::{Due, Routine, Watch, memo, wake};
use crate::agent::Wake;
use crate::chat::Chat;
use crate::notify;
use crate::state::SharedState;
use crate::tools::ToolCall;

const LOOK_AGAIN: Duration = Duration::from_secs(30);
const REST: Duration = Duration::from_secs(20 * 60);
const SOON: i64 = 3 * 60;

static KEEPING: AtomicBool = AtomicBool::new(false);
static HURRY: Mutex<bool> = Mutex::new(false);
static HURRIED: Condvar = Condvar::new();
static LOOKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static SCREEN: Mutex<Option<Wake>> = Mutex::new(None);
static TROUBLE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub fn trouble(id: &str) -> Option<String> {
    TROUBLE.lock().as_ref()?.get(id).cloned()
}

fn told(id: &str, problem: Option<String>) {
    let mut all = TROUBLE.lock();
    let all = all.get_or_insert_with(HashMap::new);
    match problem {
        Some(problem) => all.insert(id.to_string(), problem),
        None => all.remove(id),
    };
}

pub fn begin(state: &SharedState, wake: Wake) {
    *SCREEN.lock() = Some(wake.clone());
    if KEEPING.swap(true, Ordering::AcqRel) {
        return hurry();
    }
    let state = state.clone();
    let keeping = std::thread::Builder::new().name("orryn-routines".into()).spawn(move || {
        loop {
            tick(&state, &wake);
            wake::plan(&state);
            let timed = state.read().settings.routines.iter().any(Routine::timed);
            let mut hurry = HURRY.lock();
            if !*hurry {
                HURRIED.wait_for(&mut hurry, if timed { LOOK_AGAIN } else { REST });
            }
            *hurry = false;
        }
    });
    if keeping.is_err() {
        KEEPING.store(false, Ordering::Release);
    }
}

pub fn leave() {
    if KEEPING.load(Ordering::Acquire) {
        memo::keep();
    }
}

pub fn hurry() {
    *HURRY.lock() = true;
    HURRIED.notify_all();
}

pub fn tick(state: &SharedState, wake: &Wake) {
    let now = Local::now();
    let waiting = {
        let state = state.read();
        let routines = &state.settings.routines;
        routines.iter().any(|one| super::over(one, now) || one.next(now, memo::last(&one.id)).is_some_and(|time| time <= now))
    };
    if !waiting {
        return;
    }
    let due = {
        let mut state = state.write();
        let routines = &mut state.settings.routines;
        routines.retain(|one| !super::over(one, now));
        memo::only(&routines.iter().map(|one| one.id.as_str()).collect());
        let due = super::due(routines, now);
        if due.iter().any(|due| !matches!(due, Due::Look(..))) {
            state.save_settings();
        }
        due
    };
    for due in due {
        match due {
            Due::Run(routine) => carry_out(&routine, None, state, wake),
            Due::Missed(routine) => notify::alert(&routine.name, &format!("Orryn was off on {}, so this was not done.", routine.when())),
            Due::Look(routine, watch) => look_at(routine, watch, state, wake),
        }
    }
}

fn seen(id: &str, watch: &Watch, state: &SharedState) -> Result<Option<Change>, String> {
    let settings = state.read().settings.clone();
    let lines = watch.look(&settings, Some(state))?;
    let change = memo::seen(id).map(|before| compare(&before, &lines));
    memo::saw(id, marks(&lines));
    Ok(change.flatten())
}

fn look_at(routine: Routine, watch: Watch, state: &SharedState, wake: &Wake) {
    if !LOOKING.lock().get_or_insert_with(HashSet::new).insert(routine.id.clone()) {
        return;
    }
    let (state, wake, id) = (state.clone(), wake.clone(), routine.id.clone());
    let looking = std::thread::Builder::new().name("orryn-watch".into()).spawn(move || {
        let found = seen(&routine.id, &watch, &state);
        let still = state.read().settings.routines.iter().any(|one| one.id == routine.id && one.on && one.start == routine.start);
        if still && let Ok(Some(change)) = &found {
            carry_out(&routine, Some((&watch, change)), &state, &wake);
        }
        told(&routine.id, found.err());
        done_looking(&routine.id);
        wake();
    });
    if looking.is_err() {
        done_looking(&id);
    }
}

fn done_looking(id: &str) {
    if let Some(looking) = LOOKING.lock().as_mut() {
        looking.remove(id);
    }
}

fn carry_out(routine: &Routine, change: Option<(&Watch, &Change)>, state: &SharedState, wake: &Wake) {
    let ask = routine.ask.trim();
    if ask.is_empty() {
        let body = change.map_or_else(|| routine.when(), |(watch, change)| format!("{} changed\n{}", watch.name(), change.short()));
        return notify::alert(&routine.name, &body);
    }
    let paper = change.map(|(watch, change)| (format!("What changed in {}", watch.name()), change.whole()));
    let Some(device) = &routine.device else {
        Chat::errand(ask, paper, state, wake.clone());
        return;
    };
    let name = state.read().computers().find(|one| one.id == *device).map(|one| one.name.clone());
    match name {
        Some(name) => {
            Chat::order(ask, ToolCall::AskDevice { id: device.clone(), name, job: ask.to_string() }, state, wake.clone());
        }
        None => notify::alert(&routine.name, "The device this routine runs on is not connected any more, so it was not done."),
    }
}

pub fn run_now(routine: &Routine, state: &SharedState, wake: &Wake) {
    carry_out(routine, None, state, wake);
}

fn busy() -> bool {
    LOOKING.lock().as_ref().is_some_and(|looking| !looking.is_empty()) || !crate::background::working().is_empty()
}

fn next_is_near(state: &SharedState) -> bool {
    let now = Local::now();
    let state = state.read();
    let mut next = state.settings.routines.iter().filter_map(|one| one.next(now, memo::last(&one.id)));
    next.any(|time| (time - now).num_seconds() < SOON)
}

pub fn see_through(state: &SharedState, limit: Option<Duration>, over: impl Fn() -> bool) {
    let begun = Instant::now();
    let mut calm = 0;
    while !over() && limit.is_none_or(|limit| begun.elapsed() < limit) {
        std::thread::sleep(Duration::from_secs(1));
        calm = if busy() || limit.is_none() && next_is_near(state) { 0 } else { calm + 1 };
        if calm > 5 {
            break;
        }
    }
    memo::keep();
}

#[cfg(target_os = "android")]
pub fn while_closed(state: &SharedState, stop: &AtomicBool) {
    const LONGEST: Duration = Duration::from_secs(9 * 60);
    let wake = SCREEN.lock().clone().unwrap_or_else(|| std::sync::Arc::new(|| {}));
    tick(state, &wake);
    see_through(state, Some(LONGEST), || stop.load(Ordering::Acquire));
}

#[cfg(not(target_os = "android"))]
pub(super) fn needs_a_chat(settings: &crate::state::AppSettings) -> bool {
    let now = Local::now();
    let due = settings.routines.iter().filter(|one| one.next(now, memo::last(&one.id)).is_some_and(|time| time <= now));
    let mut needed = false;
    for routine in due {
        let super::Start::Change(watch) = &routine.start else {
            needed = true;
            continue;
        };
        if !watch.looks_alone() {
            needed = true;
            continue;
        }
        let lines = watch.look(settings, None);
        let changed = match (&lines, memo::seen(&routine.id)) {
            (Ok(lines), Some(before)) => compare(&before, lines).is_some(),
            (Ok(lines), None) => {
                memo::saw(&routine.id, marks(lines));
                false
            }
            (Err(_), _) => false,
        };
        memo::mark(&routine.id, if changed { 0 } else { now.timestamp() });
        needed |= changed;
    }
    memo::keep();
    needed
}
