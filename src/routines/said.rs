use chrono::{DateTime, Duration, Local, NaiveDate};

use super::{DAYS, EVERY_DAY, SHORTEST, Start, WEEKDAYS, WEEKENDS, Watch, local, minutes};

const MORNING: u16 = 9 * 60;

pub const FORMS: &str = "7:30, mon,fri 18:00, 2027-01-31 09:00, in 20 minutes, every 2 hours, change: file, link or $ command, work: folder (after files in it changed)";

#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    pub start: Start,
    pub at: Option<u16>,
    pub days: u8,
}

impl Said {
    fn new(start: Start) -> Self {
        Self { start, at: None, days: EVERY_DAY }
    }
}

fn after<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        let rest = text.get(..word.len()).filter(|start| start.eq_ignore_ascii_case(word)).map(|_| &text[word.len()..])?;
        rest.starts_with([':', ' ']).then(|| rest.trim_start_matches([':', ' ']))
    })
}

fn days_in(words: &[&str]) -> u8 {
    words.iter().fold(0, |days, word| {
        let word = word.trim_end_matches('s');
        let one = DAYS.iter().position(|day| word.len() > 2 && word.is_char_boundary(3) && word[..3].eq_ignore_ascii_case(day));
        let one = one.filter(|_| ["mon", "tue", "wed", "thu", "thur", "fri", "sat", "sun"].contains(&word) || word.ends_with("day"));
        days | match word {
            "weekday" => WEEKDAYS,
            "weekend" => WEEKENDS,
            "day" | "daily" => EVERY_DAY,
            _ => one.map_or(0, |day| 1 << day),
        }
    })
}

pub fn time_in(words: &[&str]) -> Option<u16> {
    let half = |word: &str| word == "am" || word == "pm";
    words.iter().enumerate().find_map(|(at, word)| {
        let next = words.get(at + 1).copied().filter(|next| half(next));
        let timed = word.contains(':') || word.ends_with("am") || word.ends_with("pm") || next.is_some() || at > 0 && words[at - 1] == "at";
        (timed && word.starts_with(|c: char| c.is_ascii_digit())).then(|| minutes(&format!("{word}{}", next.unwrap_or_default()))).flatten()
    })
}

fn length(text: &str) -> Option<u32> {
    let text = text.trim();
    let text = if text.starts_with(|c: char| c.is_ascii_digit()) { text.to_string() } else { format!("1 {text}") };
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let count: u32 = text[..split].parse().ok()?;
    let unit = text[split..].trim();
    let each = match unit {
        unit if unit.starts_with("mo") => return None,
        unit if unit.starts_with('m') => 1,
        unit if unit.starts_with('h') => 60,
        unit if unit.starts_with('w') => 7 * 1440,
        "d" | "day" | "days" => 1440,
        _ => return None,
    };
    count.checked_mul(each).filter(|minutes| (1..=60 * 1440).contains(minutes))
}

fn date_in(words: &[&str], today: NaiveDate) -> Option<NaiveDate> {
    words.iter().find_map(|word| match *word {
        "today" | "tonight" => Some(today),
        "tomorrow" => Some(today + Duration::days(1)),
        word => NaiveDate::parse_from_str(word, "%Y-%m-%d").ok(),
    })
}

fn unread() -> String {
    format!("Write when as one of these: {FORMS}")
}

pub fn read(text: &str, now: DateTime<Local>) -> Result<Said, String> {
    let text = text.trim();
    if let Some(what) = after(text, &["when", "change", "changes", "watch"]) {
        let what = what.trim_end_matches(" changes");
        return Watch::read(what).map(|watch| Said::new(Start::Change(watch))).ok_or_else(unread);
    }
    if let Some(place) = after(text, &["after work in", "after work", "work"]).or_else(|| ["work", "after work"].contains(&text).then_some("")) {
        return Ok(Said::new(Start::Work(place.trim().trim_end_matches('/').to_string())));
    }
    let lower = text.to_lowercase();
    let lower = match lower.split_once('t') {
        Some((day, time)) if NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok() => format!("{day} {time}"),
        _ => lower,
    };
    if let Some(wait) = lower.strip_prefix("in ") {
        let wait = length(wait).ok_or_else(unread)?;
        return Ok(Said::new(Start::Once((now + Duration::minutes(i64::from(wait))).timestamp())));
    }
    let words: Vec<&str> = lower.split([' ', ',']).filter(|word| !word.is_empty()).collect();
    let time = time_in(&words);
    if let Some(day) = date_in(&words, now.date_naive()) {
        let at = local(day, time.unwrap_or(MORNING)).ok_or_else(unread)?;
        if at <= now {
            return Err(format!("{} is over already. It is {} now", at.format("%Y-%m-%d %H:%M"), now.format("%Y-%m-%d %H:%M")));
        }
        return Ok(Said::new(Start::Once(at.timestamp())));
    }
    let days = days_in(&words);
    if let Some(length) = lower.strip_prefix("every ").filter(|_| time.is_none()).and_then(length) {
        return Ok(match length {
            1440 => Said { at: Some(MORNING), ..Said::new(Start::Time) },
            _ => Said::new(Start::Every(length.max(SHORTEST))),
        });
    }
    let time = time.or_else(|| words.iter().find_map(|word| minutes(word)).filter(|_| days != 0 || words.len() == 1));
    match (time, days) {
        (None, 0) => Err(unread()),
        (time, days) => Ok(Said {
            start: Start::Time,
            at: Some(time.unwrap_or(MORNING)),
            days: if days == 0 { EVERY_DAY } else { days },
        }),
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 30, 15, 0, 0).unwrap()
    }

    fn once(day: u32, month: u32, year: i32, hour: u32, minute: u32) -> Start {
        Start::Once(Local.with_ymd_and_hms(year, month, day, hour, minute, 0).unwrap().timestamp())
    }

    #[test]
    fn times_and_days_are_read() {
        let read = |text: &str| read(text, now()).map(|said| (said.at.unwrap(), said.days));
        assert_eq!(read("7:30"), Ok((450, EVERY_DAY)));
        assert_eq!(read("every day at 7"), Ok((420, EVERY_DAY)));
        assert_eq!(read("weekdays 7:30"), Ok((450, WEEKDAYS)));
        assert_eq!(read("mon,fri 18:00"), Ok((1080, 0b001_0001)));
        assert_eq!(read("Every Monday at 9 pm"), Ok((1260, 1)));
        assert_eq!(read("daily"), Ok((540, EVERY_DAY)));
        assert_eq!(read("every saturday"), Ok((540, 0b010_0000)));
        assert!(read("sometime").is_err() && read("").is_err() && read("every month").is_err());
    }

    #[test]
    fn dates_and_waits_are_read_and_the_past_is_refused() {
        let read = |text: &str| read(text, now()).map(|said| said.start);
        assert_eq!(read("2027-01-31 09:15"), Ok(once(31, 1, 2027, 9, 15)));
        assert_eq!(read("2027-01-31T09:15"), Ok(once(31, 1, 2027, 9, 15)));
        assert_eq!(read("tomorrow 8 am"), Ok(once(31, 12, 2026, 8, 0)));
        assert_eq!(read("in 20 minutes"), Ok(once(30, 12, 2026, 15, 20)));
        assert_eq!(read("in an hour"), Err(unread()));
        assert_eq!(read("in 1 hour"), Ok(once(30, 12, 2026, 16, 0)));
        assert!(read("today 9:00").unwrap_err().contains("over already"));
    }

    #[test]
    fn repeats_changes_and_work_are_read() {
        let read = |text: &str| read(text, now()).map(|said| said.start);
        assert_eq!(read("every 2 hours"), Ok(Start::Every(120)));
        assert_eq!(read("every 90m"), Ok(Start::Every(90)));
        assert_eq!(read("every hour"), Ok(Start::Every(60)));
        assert_eq!(read("every 5 min"), Ok(Start::Every(SHORTEST)));
        assert_eq!(read("change: https://example.com/a"), Ok(Start::Change(Watch::Page("https://example.com/a".into()))));
        assert_eq!(read("changes $ git status"), Ok(Start::Change(Watch::Command("git status".into()))));
        assert_eq!(read("work: Projects/shop/"), Ok(Start::Work("Projects/shop".into())));
        assert_eq!(read("after work"), Ok(Start::Work(String::new())));
    }
}
