use chrono::{DateTime, Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};

use crate::voice::alike;

pub const EVERY_DAY: u8 = 0b111_1111;
const LATE: u32 = 60;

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
}

impl Routine {
    pub fn when(&self) -> String {
        let Some(at) = self.at else {
            return format!("Say “{}”", self.name);
        };
        let days = match self.days {
            EVERY_DAY | 0 => "Every day".to_string(),
            0b001_1111 => "Weekdays".into(),
            0b110_0000 => "Weekends".into(),
            some => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                .iter()
                .enumerate()
                .filter(|(day, _)| some & (1 << day) != 0)
                .map(|(_, name)| *name)
                .collect::<Vec<_>>()
                .join(", "),
        };
        format!("{days} at {}", clock(at))
    }

    fn due(&self, now: DateTime<Local>) -> bool {
        let Some(at) = self.at.filter(|_| self.on) else {
            return false;
        };
        let minute = now.hour() * 60 + now.minute();
        let today = 1 << now.weekday().num_days_from_monday();
        (self.days == 0 || self.days & today != 0)
            && self.ran != now.num_days_from_ce()
            && (u32::from(at)..u32::from(at) + LATE).contains(&minute)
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
    routines
        .iter()
        .find(|routine| routine.on && !routine.name.is_empty() && short(said) && alike(said, &routine.name))
}

pub fn due(routines: &mut [Routine], now: DateTime<Local>) -> Vec<String> {
    let mut asks = Vec::new();
    for routine in routines.iter_mut().filter(|routine| routine.due(now)) {
        routine.ran = now.num_days_from_ce();
        asks.push(routine.ask.clone());
    }
    asks
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn routine(at: Option<u16>, days: u8) -> Routine {
        Routine {
            name: "Good morning".into(),
            ask: "What is on my calendar today?".into(),
            at,
            days,
            on: true,
            ..Routine::default()
        }
    }

    #[test]
    fn a_timed_routine_runs_once_a_day_and_not_hours_late() {
        let mut all = [routine(Some(8 * 60), 0b001_1111)];
        let day = |day, hour, minute| Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap();
        assert!(due(&mut all, day(23, 7, 59)).is_empty());
        assert_eq!(due(&mut all, day(23, 8, 5)).len(), 1);
        assert!(due(&mut all, day(23, 8, 6)).is_empty());
        assert!(due(&mut all, day(24, 9, 30)).is_empty());
        assert!(due(&mut all, day(26, 8, 5)).is_empty());
        assert_eq!(due(&mut all, day(28, 8, 5)).len(), 1);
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
    fn times_are_read_the_way_people_write_them() {
        for (text, at) in [("7:30", 450), ("07.05", 425), ("9 pm", 1260), ("12am", 0), ("12:15 pm", 735), ("18", 1080)] {
            assert_eq!(minutes(text), Some(at), "{text}");
        }
        for text in ["", "25:00", "8:75", "soon"] {
            assert_eq!(minutes(text), None, "{text}");
        }
    }
}
