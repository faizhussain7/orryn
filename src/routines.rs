pub mod keep;
mod memo;
pub mod said;
pub mod wake;
pub mod watch;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

pub use watch::Watch;

use crate::voice::alike;

pub const EVERY_DAY: u8 = 0b111_1111;
pub const WEEKDAYS: u8 = 0b001_1111;
pub const WEEKENDS: u8 = 0b110_0000;
pub const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const SHORTEST: u32 = 15;
const LATE: i64 = 60;
const TOO_LATE: i64 = 12 * 60;
const WEEK: i64 = 7;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum Start {
    #[default]
    Time,
    Once(i64),
    Every(u32),
    Change(Watch),
    Work(String),
}

impl Start {
    pub fn settled(self) -> Result<Self, String> {
        Ok(match self {
            Self::Change(watch) => Self::Change(watch.settled()?),
            Self::Work(place) if !place.is_empty() && !crate::files::patterned(&place) => Self::Work(crate::files::named_folder(&place)?),
            start => start,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    pub id: String,
    pub name: String,
    pub ask: String,
    #[serde(default)]
    pub at: Option<u16>,
    #[serde(default)]
    pub days: u8,
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub ran: i32,
    #[serde(default)]
    pub start: Start,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Due {
    Run(Routine),
    Look(Routine, Watch),
    Missed(Routine),
}

pub fn local(day: NaiveDate, at: u16) -> Option<DateTime<Local>> {
    let time = day.and_hms_opt(u32::from(at / 60), u32::from(at % 60), 0)?;
    Local.from_local_datetime(&time).earliest().or_else(|| Local.from_local_datetime(&(time + Duration::hours(1))).earliest())
}

fn moment(at: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(at, 0).single()
}

pub fn span(minutes: u32) -> String {
    let told = |count: u32, one: &str| if count == 1 { one.to_string() } else { format!("{count} {one}s") };
    match minutes {
        minutes if minutes > 0 && minutes % 1440 == 0 => told(minutes / 1440, "day"),
        minutes if minutes > 0 && minutes % 60 == 0 => told(minutes / 60, "hour"),
        minutes => told(minutes, "minute"),
    }
}

pub fn date(at: DateTime<Local>, now: DateTime<Local>) -> String {
    let year = if at.year() == now.year() { "" } else { " %Y" };
    at.format(&format!("%-d %B{year}, %H:%M")).to_string()
}

impl Routine {
    pub fn new(name: &str, ask: &str, start: Start) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            ask: ask.to_string(),
            days: EVERY_DAY,
            on: true,
            start,
            ..Self::default()
        }
    }

    fn on_days(&self) -> Option<String> {
        Some(match self.days {
            EVERY_DAY | 0 => return None,
            WEEKDAYS => "Weekdays".into(),
            WEEKENDS => "Weekends".into(),
            some => DAYS.iter().enumerate().filter(|(day, _)| some & (1 << day) != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(", "),
        })
    }

    pub fn when(&self) -> String {
        match &self.start {
            Start::Time => match self.at {
                Some(at) => format!("{} at {}", self.on_days().unwrap_or_else(|| "Every day".into()), clock(at)),
                None => format!("Say “{}”", self.name),
            },
            Start::Once(at) => moment(*at).map_or_else(String::new, |at| date(at, Local::now())),
            Start::Every(minutes) => match self.on_days() {
                Some(days) => format!("{days}, every {}", span(*minutes)),
                None => format!("Every {}", span(*minutes)),
            },
            Start::Change(watch) => format!("When {} changes", watch.name()),
            Start::Work(place) if place.is_empty() => "After Orryn changes your files".into(),
            Start::Work(place) => format!("After Orryn changes files in {place}"),
        }
    }

    pub fn timed(&self) -> bool {
        self.on
            && match &self.start {
                Start::Time => self.at.is_some(),
                Start::Work(_) => false,
                Start::Once(_) | Start::Every(_) | Start::Change(_) => true,
            }
    }

    fn may_run_on(&self, day: NaiveDate) -> bool {
        self.days == 0 || self.days & (1 << day.weekday().num_days_from_monday()) != 0
    }

    pub fn next(&self, now: DateTime<Local>, last: i64) -> Option<DateTime<Local>> {
        if !self.timed() {
            return None;
        }
        let after = |minutes: i64| moment(last + minutes * 60);
        match &self.start {
            Start::Time => {
                let at = self.at?;
                let today = now.date_naive();
                let days = (0..=WEEK).map(|ahead| today + Duration::days(ahead)).filter(|day| self.may_run_on(*day));
                days.filter_map(|day| local(day, at)).find(|time| {
                    let over = time.date_naive() == today && self.ran == now.num_days_from_ce();
                    !over && now < *time + Duration::minutes(LATE)
                })
            }
            Start::Once(at) => moment(*at),
            Start::Every(minutes) => {
                let next = after(i64::from(*minutes))?.max(now - Duration::days(1));
                if self.may_run_on(next.max(now).date_naive()) {
                    return Some(next);
                }
                let days = (1..=WEEK).map(|ahead| next.max(now).date_naive() + Duration::days(ahead));
                days.into_iter().find(|day| self.may_run_on(*day)).and_then(|day| local(day, 0))
            }
            Start::Change(watch) => after(watch.pause()),
            Start::Work(_) => None,
        }
    }
}

pub fn clock(at: u16) -> String {
    format!("{:02}:{:02}", at / 60, at % 60)
}

pub fn minutes(text: &str) -> Option<u16> {
    let text = text.trim().to_lowercase();
    let late = text.ends_with("pm");
    let early = text.ends_with("am");
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c == ' ' || c == '.');
    let (hour, minute) = digits.split_once([':', '.', ' ']).unwrap_or((digits, "0"));
    let hour: u16 = hour.trim().parse().ok()?;
    let minute: u16 = minute.trim().parse().ok()?;
    let hour = match hour {
        12 if early => 0,
        1..=11 if late => hour + 12,
        _ => hour,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

pub fn called<'a>(routines: &'a [Routine], said: &str) -> Option<&'a Routine> {
    let short = |text: &str| text.split_whitespace().count() < 9;
    let mut sayable = routines.iter().filter(|routine| routine.on && !routine.name.is_empty() && !routine.ask.is_empty());
    sayable.find(|routine| short(said) && alike(said, &routine.name))
}

pub fn due(routines: &mut [Routine], now: DateTime<Local>) -> Vec<Due> {
    let mut all = Vec::new();
    for routine in routines.iter_mut() {
        let Some(time) = routine.next(now, memo::last(&routine.id)).filter(|time| *time <= now) else {
            continue;
        };
        let given = routine.clone();
        match &routine.start {
            Start::Change(watch) => {
                memo::mark(&routine.id, now.timestamp());
                all.push(Due::Look(given, watch.clone()));
                continue;
            }
            Start::Once(_) => routine.on = false,
            Start::Every(_) => memo::mark(&routine.id, now.timestamp()),
            Start::Time | Start::Work(_) => {}
        }
        routine.ran = now.num_days_from_ce();
        let missed = matches!(routine.start, Start::Once(_)) && now - time > Duration::minutes(TOO_LATE);
        all.push(if missed { Due::Missed(given) } else { Due::Run(given) });
    }
    all
}

pub fn put(routines: &mut Vec<Routine>, routine: Routine) {
    memo::begin(&routine.id, if matches!(routine.start, Start::Every(_)) { Local::now().timestamp() } else { 0 });
    match routines.iter_mut().find(|one| one.id == routine.id) {
        Some(one) => *one = routine,
        None => routines.push(routine),
    }
}

pub fn over(routine: &Routine, now: DateTime<Local>) -> bool {
    matches!(routine.start, Start::Once(at) if !routine.on && now.timestamp() - at > WEEK * 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routine(at: Option<u16>, days: u8) -> Routine {
        Routine { at, days, ..Routine::new("Good morning", "What is on my calendar today?", Start::Time) }
    }

    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap()
    }

    #[test]
    fn a_timed_routine_runs_once_a_day_and_not_hours_late() {
        let mut all = [routine(Some(8 * 60), WEEKDAYS)];
        assert!(due(&mut all, at(23, 7, 59)).is_empty());
        assert_eq!(due(&mut all, at(23, 8, 5)).len(), 1);
        assert!(due(&mut all, at(23, 8, 6)).is_empty());
        assert!(due(&mut all, at(24, 9, 30)).is_empty());
        assert!(due(&mut all, at(26, 8, 5)).is_empty());
        assert_eq!(due(&mut all, at(28, 8, 5)).len(), 1);
    }

    #[test]
    fn the_next_time_skips_days_that_are_off_and_times_that_are_over() {
        let mut one = routine(Some(8 * 60), WEEKDAYS);
        assert_eq!(one.next(at(23, 7, 0), 0), Some(at(23, 8, 0)));
        assert_eq!(one.next(at(23, 9, 1), 0), Some(at(24, 8, 0)));
        assert_eq!(one.next(at(26, 7, 0), 0), Some(at(28, 8, 0)));
        one.ran = at(23, 8, 0).num_days_from_ce();
        assert_eq!(one.next(at(23, 8, 1), 0), Some(at(24, 8, 0)));
        one.on = false;
        assert_eq!(one.next(at(23, 7, 0), 0), None);
        assert_eq!(routine(None, EVERY_DAY).next(at(23, 7, 0), 0), None);
    }

    #[test]
    fn a_date_runs_once_and_is_only_told_when_it_is_long_over() {
        let on = |time: DateTime<Local>| [Routine::new("Call the bank", "", Start::Once(time.timestamp()))];
        let mut soon = on(at(23, 9, 0));
        assert!(due(&mut soon, at(23, 8, 59)).is_empty());
        assert!(matches!(&due(&mut soon, at(23, 9, 0))[..], [Due::Run(_)]));
        assert!(due(&mut soon, at(23, 9, 1)).is_empty() && !soon[0].on);
        assert!(over(&soon[0], at(31, 9, 1)) && !over(&soon[0], at(24, 9, 0)));
        assert!(matches!(&due(&mut on(at(20, 9, 0)), at(23, 9, 0))[..], [Due::Missed(_)]));
    }

    #[test]
    fn a_repeating_routine_waits_its_time_and_keeps_to_its_days() {
        let mut all = vec![];
        put(&mut all, Routine { days: WEEKDAYS, ..Routine::new("Stretch", "", Start::Every(120)) });
        memo::mark(&all[0].id, at(24, 10, 0).timestamp());
        assert!(due(&mut all, at(24, 11, 59)).is_empty());
        assert_eq!(due(&mut all, at(24, 12, 0)).len(), 1);
        assert!(due(&mut all, at(24, 12, 1)).is_empty());
        assert!(due(&mut all, at(26, 12, 0)).is_empty());
        assert_eq!(all[0].next(at(26, 12, 0), at(24, 12, 0).timestamp()), Some(at(28, 0, 0)));
    }

    #[test]
    fn a_routine_answers_to_its_name() {
        let all = [routine(None, 0)];
        assert!(called(&all, "Good morning.").is_some());
        assert!(called(&all, "good mornin").is_some());
        assert!(called(&all, "good night").is_none());
        assert_eq!(all[0].when(), "Say “Good morning”");
    }

    #[test]
    fn each_kind_of_start_is_told_in_plain_words() {
        let told = |start| Routine::new("Look", "", start).when();
        assert_eq!(told(Start::Every(120)), "Every 2 hours");
        assert_eq!(told(Start::Every(15)), "Every 15 minutes");
        assert_eq!(told(Start::Work("Projects/shop".into())), "After Orryn changes files in Projects/shop");
        assert_eq!(told(Start::Change(Watch::Page("https://www.example.com/news".into()))), "When example.com/news changes");
        assert_eq!(routine(Some(450), WEEKENDS).when(), "Weekends at 07:30");
    }

    #[test]
    fn routines_saved_by_an_older_orryn_still_open() {
        let old = r#"{"id":"a","name":"Good night","ask":"Wish me good night","at":1320,"days":127,"on":true,"ran":0}"#;
        let one: Routine = serde_json::from_str(old).unwrap();
        assert_eq!((one.start.clone(), one.when()), (Start::Time, "Every day at 22:00".into()));
    }

    #[test]
    fn times_are_read_the_way_people_write_them() {
        for (text, at) in [("7:30", 450), ("07.05", 425), ("9 pm", 1260), ("12am", 0), ("12:15 pm", 735), ("18", 1080)] {
            assert_eq!(minutes(text), Some(at), "{text}");
        }
        for text in ["", "25:00", "8:75", "soon"] {
            assert_eq!(minutes(text), None, "{text}");
        }
    }
}
