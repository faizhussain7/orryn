use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub total: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub id: String,
    pub name: String,
    pub total: Duration,
    pub then: Vec<Part>,
    ends: Option<i64>,
    left: Duration,
}

#[derive(Default)]
pub struct Timers {
    pub all: Vec<Timer>,
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Timer {
    pub fn left(&self, now: i64) -> Duration {
        match self.ends {
            Some(ends) => Duration::from_millis(u64::try_from(ends - now).unwrap_or(0)),
            None => self.left,
        }
    }

    pub fn running(&self) -> bool {
        self.ends.is_some()
    }
}

impl Timers {
    pub fn start(&mut self, id: &str, name: &str, total: Duration, now: i64) {
        self.run(vec![Part { id: id.to_string(), name: name.to_string(), total }], now);
    }

    pub fn run(&mut self, parts: Vec<Part>, now: i64) {
        let mut parts = parts.into_iter();
        let Some(Part { id, name, total }) = parts.next() else {
            return;
        };
        self.cancel(&id);
        let ends = Some(now + total.as_millis() as i64);
        self.all.push(Timer { id, name, total, then: parts.collect(), ends, left: total });
    }

    pub fn get(&self, id: &str) -> Option<&Timer> {
        self.all.iter().find(|timer| timer.id == id)
    }

    pub fn cancel(&mut self, id: &str) {
        self.all.retain(|timer| timer.id != id);
    }

    pub fn toggle(&mut self, id: &str, now: i64) {
        if let Some(timer) = self.all.iter_mut().find(|timer| timer.id == id) {
            timer.left = timer.left(now);
            timer.ends = match timer.ends {
                Some(_) => None,
                None => Some(now + timer.left.as_millis() as i64),
            };
        }
    }

    pub fn due(&mut self, now: i64) -> Vec<Timer> {
        let (done, rest): (Vec<Timer>, Vec<Timer>) = std::mem::take(&mut self.all)
            .into_iter()
            .partition(|timer| timer.running() && timer.left(now).is_zero());
        self.all = rest;
        for timer in &done {
            self.run(timer.then.clone(), timer.ends.unwrap_or(now));
        }
        done
    }

    pub fn wake(&self, now: i64) -> Option<Duration> {
        self.all
            .iter()
            .filter(|timer| timer.running())
            .map(|timer| Duration::from_millis(timer.left(now).as_millis() as u64 % 1000 + 1))
            .min()
    }
}

pub fn clock(left: Duration) -> String {
    let seconds = left.as_millis().div_ceil(1000);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn span(text: &str) -> Option<Duration> {
    let text = text.trim().to_lowercase();
    if let Some((minutes, seconds)) = text.split_once(':') {
        let minutes: u64 = minutes.trim().parse().ok()?;
        let seconds: u64 = seconds.trim().parse().ok()?;
        return some(minutes * 60 + seconds);
    }
    let mut total = 0.0;
    let mut rest = text.as_str();
    let mut found = false;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        rest = &rest[start..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let value: f64 = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
        total += value
            * match rest.chars().next() {
                Some('h') => 3600.0,
                Some('s') => 1.0,
                _ => 60.0,
            };
        found = true;
    }
    found.then(|| some(total as u64)).flatten()
}

fn some(seconds: u64) -> Option<Duration> {
    (1..=86_400).contains(&seconds).then(|| Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timer_counts_down_pauses_and_rings_once() {
        let mut timers = Timers::default();
        timers.start("tea", "Tea", Duration::from_secs(60), 1_000);
        assert_eq!(clock(timers.get("tea").unwrap().left(11_000)), "0:50");
        timers.toggle("tea", 11_000);
        assert_eq!(clock(timers.get("tea").unwrap().left(500_000)), "0:50");
        assert!(timers.due(500_000).is_empty());
        timers.toggle("tea", 500_000);
        assert_eq!(timers.due(551_000).len(), 1);
        assert!(timers.due(552_000).is_empty());
    }

    #[test]
    fn work_goes_into_its_break_by_itself() {
        let part = |id: &str, seconds: u64| Part { id: id.into(), name: id.into(), total: Duration::from_secs(seconds) };
        let mut timers = Timers::default();
        timers.run(vec![part("work", 60), part("break", 30)], 0);
        assert!(timers.get("break").is_none());
        let done = timers.due(61_000);
        assert_eq!((done.len(), done[0].then[0].name.as_str()), (1, "break"));
        assert_eq!(clock(timers.get("break").unwrap().left(61_000)), "0:29");
        assert!(timers.due(90_000)[0].then.is_empty());
        assert!(timers.all.is_empty());
    }

    #[test]
    fn spans_are_read_the_way_people_write_them() {
        for (text, seconds) in [("5m", 300), ("90s", 90), ("1h 30m", 5400), ("10 minutes", 600), ("2:30", 150), ("20", 1200)] {
            assert_eq!(span(text), Some(Duration::from_secs(seconds)), "{text}");
        }
        assert_eq!(span("soon"), None);
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }
}
