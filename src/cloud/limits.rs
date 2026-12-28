use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{DateTime, Local, Utc};
use parking_lot::Mutex;

use super::{Account, Service, list};

const SHORT_REST: i64 = 60;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limits {
    pub left: Option<u64>,
    pub of: Option<u64>,
    pub resets: Option<i64>,
    pub free_only: bool,
}

impl Limits {
    pub fn words(&self) -> Option<String> {
        let left = self.left?;
        let what = if self.free_only { "free messages" } else { "messages" };
        let mut words = match self.of {
            Some(of) => format!("{left} of {of} {what} left"),
            None => format!("{left} {what} left"),
        };
        if let Some(at) = self.resets.filter(|at| *at > Utc::now().timestamp()) {
            words.push_str(&format!(", until {}", clock(at)));
        }
        Some(words)
    }
}

static LEFT: LazyLock<Mutex<HashMap<String, Limits>>> = LazyLock::new(Mutex::default);
static RESTING: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(Mutex::default);

pub fn clock(at: i64) -> String {
    let Some(at) = DateTime::<Utc>::from_timestamp(at, 0).map(|at| at.with_timezone(&Local)) else {
        return "later".into();
    };
    if at.date_naive() == Local::now().date_naive() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%a %H:%M").to_string()
    }
}

pub fn left(account: &str) -> Option<Limits> {
    LEFT.lock().get(account).cloned()
}

pub fn keep(account: &str, limits: Limits) {
    LEFT.lock().insert(account.to_string(), limits);
}

pub fn spent(account: &Account, free: bool) {
    if let Some(known) = LEFT.lock().get_mut(&account.id).filter(|known| free || !known.free_only) {
        known.left = known.left.map(|left| left.saturating_sub(1));
    }
}

pub fn rest(id: &str, until: Option<i64>) -> i64 {
    let until = until.unwrap_or_else(|| Utc::now().timestamp() + SHORT_REST);
    RESTING.lock().insert(id.to_string(), until);
    until
}

pub fn resting(id: &str) -> Option<i64> {
    let mut all = RESTING.lock();
    let until = *all.get(id)?;
    if until > Utc::now().timestamp() {
        return Some(until);
    }
    all.remove(id);
    None
}

pub fn ask(account: &Account) {
    if account.service == Service::OpenRouter
        && let Some(limits) = list::openrouter_limits(account)
    {
        keep(&account.id, limits);
    }
}

pub fn moment(text: &str, now: i64) -> Option<i64> {
    let text = text.trim();
    if let Ok(number) = text.parse::<f64>() {
        return Some(match number {
            ms if ms > 1e11 => (ms / 1000.0).ceil() as i64,
            at if at > 1e9 => at as i64,
            wait => now + wait.ceil().max(0.0) as i64,
        });
    }
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Some(at.timestamp());
    }
    if let Ok(at) = DateTime::parse_from_rfc2822(text) {
        return Some(at.timestamp());
    }
    let (mut total, mut number, mut rest) = (0.0, String::new(), text.chars().peekable());
    while let Some(c) = rest.next() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
            continue;
        }
        let amount: f64 = std::mem::take(&mut number).parse().ok()?;
        total += amount
            * match c {
                'd' => 86_400.0,
                'h' => 3_600.0,
                'm' if rest.next_if_eq(&'s').is_some() => 0.001,
                'm' => 60.0,
                's' => 1.0,
                _ => return None,
            };
    }
    (number.is_empty() && total > 0.0).then(|| now + total.ceil() as i64)
}

pub fn read(header: impl Fn(&str) -> Option<String>, now: i64) -> (Limits, Option<i64>) {
    let first = |names: &[&str]| names.iter().find_map(|name| header(name));
    let resets = first(&["x-ratelimit-reset-requests", "anthropic-ratelimit-requests-reset", "x-ratelimit-reset"])
        .and_then(|text| moment(&text, now));
    let count = |names: &[&str]| first(names)?.trim().parse().ok();
    let limits = Limits {
        left: count(&["x-ratelimit-remaining-requests", "anthropic-ratelimit-requests-remaining", "x-ratelimit-remaining"]),
        of: count(&["x-ratelimit-limit-requests", "anthropic-ratelimit-requests-limit", "x-ratelimit-limit"]),
        resets,
        free_only: false,
    };
    let wait = header("retry-after").and_then(|text| moment(&text, now)).or(resets);
    (limits, wait)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_write_a_reset_time_is_read() {
        let now = 1_800_000_000;
        for (text, at) in [
            ("30", Some(now + 30)),
            ("1.2", Some(now + 2)),
            ("1800003600000", Some(1_800_003_600)),
            ("1800003600", Some(1_800_003_600)),
            ("2m59.56s", Some(now + 180)),
            ("7.66s", Some(now + 8)),
            ("120ms", Some(now + 1)),
            ("1h2m", Some(now + 3_720)),
            ("2027-01-15T08:00:30Z", Some(now + 30)),
            ("Fri, 15 Jan 2027 08:01:00 GMT", Some(now + 60)),
            ("soon", None),
            ("", None),
            ("12x", None),
        ] {
            assert_eq!(moment(text, now), at, "{text}");
        }
    }

    #[test]
    fn a_short_wait_is_told_apart_from_the_daily_reset() {
        let headers = [
            ("x-ratelimit-remaining-requests", "0"),
            ("x-ratelimit-limit-requests", "1000"),
            ("x-ratelimit-reset-requests", "2m"),
            ("retry-after", "4"),
        ];
        let find = |name: &str| headers.iter().find(|(known, _)| *known == name).map(|(_, value)| value.to_string());
        let (limits, wait) = read(find, 1_000_000_000);
        assert_eq!((limits.left, limits.of, limits.resets), (Some(0), Some(1000), Some(1_000_000_120)));
        assert_eq!(wait, Some(1_000_000_004));
        assert_eq!(read(|_| None, 0), (Limits::default(), None));
    }

    #[test]
    fn a_rest_ends_by_itself() {
        rest("limits-test", Some(Utc::now().timestamp() + 50));
        assert!(resting("limits-test").is_some());
        rest("limits-test", Some(Utc::now().timestamp() - 1));
        assert_eq!(resting("limits-test"), None);
    }
}
