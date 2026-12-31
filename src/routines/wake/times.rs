use chrono::{DateTime, Local};

use crate::routines::{EVERY_DAY, Routine, SHORTEST, Start, memo};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Times {
    pub daily: Vec<(u16, u8)>,
    pub once: Vec<DateTime<Local>>,
    pub every: Option<u32>,
    pub next: Option<DateTime<Local>>,
}

impl Times {
    pub fn of(routines: &[Routine], now: DateTime<Local>) -> Self {
        let mut times = Self::default();
        for routine in routines.iter().filter(|routine| routine.timed()) {
            let every = match &routine.start {
                Start::Time => {
                    let days = if routine.days == 0 { EVERY_DAY } else { routine.days };
                    times.daily.extend(routine.at.map(|at| (at, days)));
                    None
                }
                Start::Once(_) => {
                    times.once.extend(routine.next(now, 0).filter(|at| *at > now));
                    None
                }
                Start::Every(minutes) => Some(*minutes),
                Start::Change(watch) => u32::try_from(watch.pause()).ok(),
                Start::Work(_) => None,
            };
            let every = every.map(|minutes| minutes.max(SHORTEST));
            times.every = [times.every, every].into_iter().flatten().min();
            if cfg!(target_os = "android") {
                let next = routine.next(now, memo::last(&routine.id)).map(|at| at.max(now));
                times.next = [times.next, next].into_iter().flatten().min();
            }
        }
        times.daily.sort_unstable();
        times.daily.dedup();
        times.once.sort_unstable();
        times.once.dedup();
        times
    }

    #[cfg(not(target_os = "android"))]
    pub fn none(&self) -> bool {
        self.daily.is_empty() && self.once.is_empty() && self.every.is_none()
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::routines::{WEEKDAYS, Watch};

    #[test]
    fn only_routines_that_start_by_themselves_wake_orryn() {
        let now = Local.with_ymd_and_hms(2026, 12, 30, 15, 0, 0).unwrap();
        let later = Local.with_ymd_and_hms(2027, 1, 5, 9, 0, 0).unwrap();
        let one = |start| Routine::new("One", "Do it", start);
        assert!(Times::of(&[one(Start::Time), one(Start::Work(String::new()))], now).none());
        let timed = Routine { at: Some(450), days: WEEKDAYS, ..one(Start::Time) };
        let off = Routine { on: false, ..one(Start::Every(60)) };
        let watched = one(Start::Change(Watch::File("Downloads".into())));
        let over = one(Start::Once(now.timestamp() - 60));
        let all = [timed.clone(), timed, off, watched, one(Start::Every(120)), one(Start::Once(later.timestamp())), over];
        let times = Times::of(&all, now);
        assert_eq!((times.daily, times.once, times.every), (vec![(450, WEEKDAYS)], vec![later], Some(SHORTEST)));
    }
}
