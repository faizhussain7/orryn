use std::time::Duration;

use super::{VIEW, change, state};
use crate::agent::Stop;

const RECENT: u64 = 1_500;
const DONE: u64 = 5_000;
const AGAIN: Duration = Duration::from_millis(300);

pub fn take_over(held: bool) {
    change(|view| {
        view.held = held;
        view.yours = held;
    });
}

fn held() -> bool {
    VIEW.lock().held
}

fn touched(within: u64) -> bool {
    state().ok().and_then(|now| now.user).is_some_and(|ago| ago < within)
}

pub fn wait_for_user(stop: &Stop) -> bool {
    if !held() && !touched(RECENT) {
        return false;
    }
    while !stop.now() {
        let yours = held() || touched(DONE);
        change(|view| view.yours = yours);
        if !yours {
            return true;
        }
        std::thread::sleep(AGAIN);
    }
    take_over(false);
    true
}
