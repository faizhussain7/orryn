use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::platform::status;

const CHECK: Duration = Duration::from_secs(20);
const LONGEST_REST: Duration = Duration::from_millis(400);
const LOW: i32 = 20;
const VERY_LOW: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Hot,
    Warm,
    VeryLow,
    Low,
    Saver,
}

impl Reason {
    fn rest(self) -> f32 {
        match self {
            Reason::Hot => 1.5,
            Reason::VeryLow => 1.0,
            Reason::Warm | Reason::Low | Reason::Saver => 0.5,
        }
    }

    pub fn note(self) -> &'static str {
        let phone = cfg!(any(target_os = "android", target_os = "ios"));
        match self {
            Reason::Hot if phone => "Your phone is hot, so Orryn is taking it slowly",
            Reason::Warm if phone => "Your phone is warm, so Orryn is going easier",
            Reason::Hot => "This computer is hot, so Orryn is taking it slowly",
            Reason::Warm => "This computer is warm, so Orryn is going easier",
            Reason::VeryLow | Reason::Low => "The battery is low, so Orryn is going easier",
            Reason::Saver => "Battery saver is on, so Orryn is going easier",
        }
    }
}

fn judge(heat: u8, battery: Option<&status::Battery>) -> Option<Reason> {
    let draining = battery.filter(|battery| battery.state == "On battery" && battery.level >= 0);
    let level = draining.map_or(100, |battery| battery.level);
    if heat >= 2 {
        Some(Reason::Hot)
    } else if level <= VERY_LOW {
        Some(Reason::VeryLow)
    } else if heat == 1 {
        Some(Reason::Warm)
    } else if level <= LOW {
        Some(Reason::Low)
    } else if draining.is_some_and(|battery| battery.saver) {
        Some(Reason::Saver)
    } else {
        None
    }
}

static LAST: Mutex<Option<(Instant, Option<Reason>)>> = Mutex::new(None);

pub fn check() -> Option<Reason> {
    if cfg!(test) {
        return None;
    }
    let mut last = LAST.lock();
    if let Some((at, reason)) = *last
        && at.elapsed() < CHECK
    {
        return reason;
    }
    let reason = judge(status::heat(), status::battery().as_ref());
    *last = Some((Instant::now(), reason));
    reason
}

pub fn known() -> Option<Reason> {
    LAST.try_lock().and_then(|last| last.and_then(|(_, reason)| reason))
}

pub struct Pace {
    on: bool,
    since: Instant,
}

impl Pace {
    pub fn new(on: bool) -> Self {
        Self { on, since: Instant::now() }
    }

    pub fn beat(&mut self) {
        if !self.on {
            return;
        }
        let worked = self.since.elapsed();
        if let Some(reason) = check() {
            std::thread::sleep(worked.mul_f32(reason.rest()).min(LONGEST_REST));
        }
        self.since = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(level: i32, state: &str, saver: bool) -> status::Battery {
        status::Battery { level, state: state.into(), saver }
    }

    #[test]
    fn heat_and_a_low_battery_slow_orryn_down_but_a_charger_does_not() {
        assert_eq!(judge(0, None), None);
        assert_eq!(judge(0, Some(&battery(80, "On battery", false))), None);
        assert_eq!(judge(0, Some(&battery(20, "On battery", false))), Some(Reason::Low));
        assert_eq!(judge(0, Some(&battery(5, "On battery", false))), Some(Reason::VeryLow));
        assert_eq!(judge(0, Some(&battery(5, "Charging", true))), None);
        assert_eq!(judge(0, Some(&battery(60, "On battery", true))), Some(Reason::Saver));
        assert_eq!(judge(1, Some(&battery(5, "On battery", false))), Some(Reason::VeryLow));
        assert_eq!(judge(1, Some(&battery(5, "Charging", false))), Some(Reason::Warm));
        assert_eq!(judge(2, None), Some(Reason::Hot));
        assert_eq!(judge(0, Some(&battery(-1, "On battery", false))), None);
    }
}
