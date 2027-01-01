use chrono::{DateTime, Datelike, Duration, Local, NaiveDate};

use crate::personal::dates::coming;

use super::{DAYS, EVERY_DAY, SHORTEST, Start, WEEKDAYS, WEEKENDS, Watch, local, minutes};

const MORNING: u16 = 9 * 60;
const SMALL: &[&str] = &["at", "on", "every", "each", "and", "the", "of"];

pub const FORMS: &str = "change: https://site.com, folder or file, change: $ command, 7:30, mon-fri 8:00, tue,sat 18:00, 2027-01-31 09:00, in 20 minutes, every 2 hours, work: Projects/site (after Orryn's changes)";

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

fn day(word: &str) -> Option<usize> {
    let word = word.trim_end_matches('s');
    let whole = ["mon", "tue", "wed", "thu", "thur", "fri", "sat", "sun"].contains(&word) || word.ends_with("day");
    DAYS.iter().position(|day| whole && word.get(..3).is_some_and(|start| start.eq_ignore_ascii_case(day)))
}

fn days_of(word: &str) -> Option<u8> {
    if let Some((first, last)) = word.split_once('-') {
        let (first, last) = (day(first)?, day(last)?);
        let count = (last + DAYS.len() - first) % DAYS.len();
        return Some((0..=count).fold(0, |days, step| days | 1 << ((first + step) % DAYS.len())));
    }
    match word.trim_end_matches('s') {
        "weekday" => Some(WEEKDAYS),
        "weekend" => Some(WEEKENDS),
        "day" | "daily" => Some(EVERY_DAY),
        _ => day(word).map(|day| 1 << day),
    }
}

fn joined(text: &str) -> String {
    let text = text.replace(['\u{2013}', '\u{2014}'], "-");
    [" - ", "- ", " -", " to ", " through ", " until "].iter().fold(text, |text, gap| text.replace(gap, "-"))
}

fn clock(word: &str) -> String {
    match word.rsplit_once(':') {
        Some((start, seconds)) if start.contains(':') && seconds.len() == 2 => start.into(),
        _ => word.into(),
    }
}

fn split<'a>(words: &[&'a str]) -> (Vec<Option<u16>>, Vec<&'a str>) {
    let half = |word: &str| word == "am" || word == "pm";
    let number = |word: &str| word.starts_with(|c: char| c.is_ascii_digit());
    let (mut times, mut rest) = (Vec::new(), Vec::new());
    for (at, word) in words.iter().enumerate() {
        let next = words.get(at + 1).copied().filter(|next| half(next));
        let before = at.checked_sub(1).map(|at| words[at]);
        let timed = word.contains(':') || word.ends_with("am") || word.ends_with("pm") || next.is_some() || before == Some("at");
        if number(word) && timed {
            times.push(minutes(&format!("{}{}", clock(word), next.unwrap_or_default())));
        } else if !(half(word) && before.is_some_and(number)) {
            rest.push(*word);
        }
    }
    (times, rest)
}

fn length(text: &str) -> Option<u32> {
    let text = text.trim();
    let text = if text.starts_with(|c: char| c.is_ascii_digit()) { text.to_string() } else { format!("1 {text}") };
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let count: u32 = text[..split].parse().ok()?;
    let unit = text[split..].trim();
    let each = match unit {
        "m" | "min" | "mins" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hour" | "hours" => 60,
        "w" | "week" | "weeks" => 7 * 1440,
        "d" | "day" | "days" => 1440,
        _ => return None,
    };
    count.checked_mul(each).filter(|minutes| (1..=60 * 1440).contains(minutes))
}

fn date_in(words: &[&str], today: NaiveDate) -> Option<NaiveDate> {
    match words {
        ["today" | "tonight"] => Some(today),
        ["tomorrow"] => Some(today + Duration::days(1)),
        _ => {
            let bare = |word: &&str| {
                let digits = word.trim_end_matches(|c: char| c.is_alphabetic());
                let counted = !digits.is_empty() && ["st", "nd", "rd", "th"].contains(&&word[digits.len()..]);
                if counted { digits.to_string() } else { word.to_string() }
            };
            coming(&words.iter().map(bare).collect::<Vec<_>>().join(" "), today)
        }
    }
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
    let spaced = joined(&lower);
    let words: Vec<&str> = spaced.split([' ', ',']).filter(|word| !word.is_empty()).collect();
    let (times, rest) = split(&words);
    if let Some(length) = lower.strip_prefix("every ").filter(|_| times.is_empty()).and_then(length) {
        return Ok(match length {
            1440 => Said { at: Some(MORNING), ..Said::new(Start::Time) },
            _ => Said::new(Start::Every(length.max(SHORTEST))),
        });
    }
    let time = match times[..] {
        [] => None,
        [Some(time)] => Some(time),
        _ => return Err(unread()),
    };
    let rest: Vec<&str> = rest.into_iter().filter(|word| !SMALL.contains(word)).collect();
    if let Some(day) = date_in(&rest, now.date_naive()) {
        let at = local(day, time.unwrap_or(MORNING)).ok_or_else(unread)?;
        if at <= now {
            return Err(format!("{} is over already. It is {} now", at.format("%Y-%m-%d %H:%M"), now.format("%Y-%m-%d %H:%M")));
        }
        return Ok(Said::new(Start::Once(at.timestamp())));
    }
    let (named, others): (Vec<&str>, Vec<&str>) = rest.into_iter().partition(|word| days_of(word).is_some());
    let days = named.iter().filter_map(|word| days_of(word)).fold(0, |days, one| days | one);
    let time = match (time, &others[..]) {
        (time, []) => time,
        (None, [hour]) => Some(minutes(hour).ok_or_else(unread)?),
        _ => return Err(unread()),
    };
    if time.is_none() && days == 0 {
        return Err(unread());
    }
    Ok(Said { start: Start::Time, at: Some(time.unwrap_or(MORNING)), days: if days == 0 { EVERY_DAY } else { days } })
}

pub fn first(text: &str, now: DateTime<Local>) -> Result<DateTime<Local>, String> {
    const SUCH: &str = "Write when such as friday 3pm or 2027-01-31 18:00";
    let said = read(text, now).map_err(|problem| if problem == unread() { SUCH.to_string() } else { problem })?;
    let next = || {
        (0..=7).find_map(|ahead| {
            let day = now.date_naive() + Duration::days(ahead);
            let wanted = said.days & 1 << day.weekday().num_days_from_monday() != 0;
            local(day, said.at?).filter(|at| wanted && *at > now)
        })
    };
    match said.start {
        Start::Once(at) => DateTime::from_timestamp(at, 0).map(|at| at.with_timezone(&Local)),
        Start::Time => next(),
        _ => None,
    }
    .ok_or_else(|| SUCH.to_string())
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
        assert_eq!(read("mon-fri 08:00"), Ok((480, WEEKDAYS)));
        assert_eq!(read("Monday to Friday at 8 am"), Ok((480, WEEKDAYS)));
        assert_eq!(read("sat \u{2013} mon 10:00"), Ok((600, 0b110_0001)));
        assert_eq!(read("mon 9"), Ok((540, 1)));
        assert_eq!(read("tue, thu and sat 18:30:00"), Ok((1110, 0b010_1010)));
        assert!(read("sometime").is_err() && read("").is_err() && read("every month").is_err());
    }

    #[test]
    fn what_is_not_understood_is_never_guessed() {
        for text in ["mon-fry 8:00", "first monday 9:00", "8 in the evening", "mon 8:00 and 18:00", "every hour on weekdays", "9:75", "15 foo 9:00", "jours ouvrables 8:00"] {
            assert_eq!(read(text, now()), Err(unread()), "{text}");
        }
    }

    #[test]
    fn an_event_takes_the_first_time_it_means() {
        let first = |text: &str| first(text, now()).map(|at| at.format("%Y-%m-%d %H:%M").to_string());
        assert_eq!(first("15 January 9:00"), Ok("2027-01-15 09:00".into()));
        assert_eq!(first("wednesday 14:00"), Ok("2027-01-06 14:00".into()));
        assert_eq!(first("wednesday 16:00"), Ok("2026-12-30 16:00".into()));
        assert_eq!(first("3pm"), Ok("2026-12-31 15:00".into()));
        assert_eq!(first("in 2 hours"), Ok("2026-12-30 17:00".into()));
        assert!(first("every 2 hours").is_err() && first("soon").unwrap_err().starts_with("Write when"));
    }

    #[test]
    fn dates_and_waits_are_read_and_the_past_is_refused() {
        let read = |text: &str| read(text, now()).map(|said| said.start);
        assert_eq!(read("2027-01-31 09:15"), Ok(once(31, 1, 2027, 9, 15)));
        assert_eq!(read("2027-01-31T09:15"), Ok(once(31, 1, 2027, 9, 15)));
        assert_eq!(read("On 15 January at 9:00"), Ok(once(15, 1, 2027, 9, 0)));
        assert_eq!(read("January 15th, 2027 9:00"), Ok(once(15, 1, 2027, 9, 0)));
        assert_eq!(read("Friday 15 January 9 pm"), Ok(once(15, 1, 2027, 21, 0)));
        assert_eq!(read("2027-01-31T09:15:00"), Ok(once(31, 1, 2027, 9, 15)));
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
