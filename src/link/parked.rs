use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use super::wire::Line;
use super::{Asked, Device, Here, Told, host, learnt, told};
use crate::state::SharedState;

const PULSE: Duration = Duration::from_secs(45);
const ANSWER: Duration = Duration::from_secs(12);
const TICK: Duration = Duration::from_millis(250);

struct Spot {
    key: String,
    line: Arc<Line>,
    free: bool,
}

static SPOTS: Mutex<Vec<Spot>> = Mutex::new(Vec::new());
static CAME: Condvar = Condvar::new();

fn free(line: &Arc<Line>) {
    if let Some(spot) = SPOTS.lock().iter_mut().find(|spot| Arc::ptr_eq(&spot.line, line)) {
        spot.free = true;
    }
    CAME.notify_all();
}

fn leave(line: &Arc<Line>) {
    SPOTS.lock().retain(|spot| !Arc::ptr_eq(&spot.line, line));
    CAME.notify_all();
}

fn claim(key: &str, until: Instant) -> Option<Arc<Line>> {
    let mut spots = SPOTS.lock();
    loop {
        if let Some(spot) = spots.iter_mut().rev().find(|spot| spot.key == key && spot.free) {
            spot.free = false;
            return Some(spot.line.clone());
        }
        if CAME.wait_until(&mut spots, until).timed_out() {
            return None;
        }
    }
}

fn look(line: &Line) -> Option<Here> {
    line.say(&Asked::Look).ok()?;
    match line.hear::<Told>(ANSWER) {
        Ok(Some(Told::Here(here))) => Some(here),
        _ => None,
    }
}

pub(super) fn has(key: &str) -> bool {
    SPOTS.lock().iter().any(|spot| spot.key == key)
}

pub(super) fn ask(key: &str, wait: Duration) -> Option<Here> {
    let until = Instant::now() + wait;
    loop {
        let line = claim(key, until)?;
        match look(&line) {
            Some(here) => {
                free(&line);
                return Some(here);
            }
            None => leave(&line),
        }
    }
}

pub(super) fn take(key: &str, wait: Duration) -> Option<Arc<Line>> {
    let until = Instant::now() + wait;
    loop {
        let line = claim(key, until)?;
        let well = look(&line).is_some();
        leave(&line);
        if well {
            return Some(line);
        }
    }
}

pub(super) fn drop_all(key: &str) {
    SPOTS.lock().retain(|spot| spot.key != key);
    CAME.notify_all();
}

pub(super) fn clear() {
    SPOTS.lock().clear();
    CAME.notify_all();
}

fn due(line: &Arc<Line>, until: Instant) -> bool {
    let mut spots = SPOTS.lock();
    loop {
        let Some(spot) = spots.iter_mut().find(|spot| Arc::ptr_eq(&spot.line, line)) else {
            return false;
        };
        let late = Instant::now() >= until;
        if late && spot.free {
            spot.free = false;
            return true;
        }
        CAME.wait_until(&mut spots, if late { Instant::now() + TICK } else { until });
    }
}

pub(super) fn wait(line: Arc<Line>, device: &Device, state: &SharedState) {
    {
        let mut spots = SPOTS.lock();
        spots.retain(|spot| spot.key != device.key || !spot.free);
        spots.push(Spot { key: device.key.clone(), line: line.clone(), free: true });
    }
    CAME.notify_all();
    told();
    while due(&line, Instant::now() + PULSE) {
        match look(&line).filter(|_| host::welcomes(device, state)) {
            Some(here) => {
                learnt(&device.id, here, state);
                free(&line);
            }
            None => {
                leave(&line);
                line.close();
            }
        }
    }
    told();
}
