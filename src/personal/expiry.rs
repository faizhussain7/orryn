use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Duration;

use chrono::{DateTime, Local, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};

use super::{Document, Personal};
use crate::state::SharedState;

const STAGES: [i64; 3] = [7, 30, 60];
const AWAKE: Range<u32> = 9..21;
pub const EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    expires: Option<NaiveDate>,
    stage: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub id: String,
    pub title: String,
    pub left: i64,
    pub expires: NaiveDate,
}

impl Due {
    pub fn words(&self) -> (String, String) {
        let when = match self.left {
            0 => "today".to_string(),
            1 => "tomorrow".to_string(),
            left => format!("in {left} days"),
        };
        (format!("{} expires {when}", self.title), format!("On {}. It is in My documents.", self.expires.format("%-d %B %Y")))
    }
}

fn stage(left: i64) -> Option<i64> {
    STAGES.into_iter().find(|stage| (0..=*stage).contains(&left))
}

pub fn mark(told: &mut BTreeMap<String, Told>, paper: &Document, today: NaiveDate) {
    match paper.left(today).and_then(stage) {
        Some(stage) => told.insert(paper.id.clone(), Told { expires: paper.expires, stage }),
        None => told.remove(&paper.id),
    };
}

pub fn due(personal: &Personal, told: &BTreeMap<String, Told>, today: NaiveDate) -> Vec<Due> {
    let papers = personal.papers.iter().zip(personal.titles());
    papers
        .filter_map(|(paper, (id, title))| {
            let (expires, left) = (paper.expires?, paper.left(today)?);
            let stage = stage(left)?;
            let known = told.get(&id).is_some_and(|told| told.expires == Some(expires) && told.stage <= stage);
            (!known).then_some(Due { id, title, left, expires })
        })
        .collect()
}

pub fn awake(now: DateTime<Local>) -> bool {
    AWAKE.contains(&now.hour())
}

pub fn needed(state: &SharedState) -> bool {
    let state = state.read();
    state.settings.expiry_alerts && state.personal.papers.iter().any(|paper| paper.expires.is_some())
}

#[cfg(target_os = "android")]
pub fn watch(on: bool) {
    crate::platform::dates::watch(on);
}

#[cfg(not(target_os = "android"))]
pub fn watch(_on: bool) {}

pub fn tend(state: &SharedState, now: DateTime<Local>) {
    if !awake(now) || !needed(state) || !crate::notify::allowed() {
        return;
    }
    let today = now.date_naive();
    let due = {
        let state = state.read();
        due(&state.personal, &state.nudges.told, today)
    };
    if due.is_empty() {
        return;
    }
    state.write().heed(today);
    for one in due {
        let (title, body) = one.words();
        crate::notify::expiring(&one.id, title, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::personal::{Owner, Sort};

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, d).unwrap()
    }

    fn paper(id: &str, sort: Sort, expires: Option<NaiveDate>) -> Document {
        Document { id: id.into(), sort, number: "X1234567".into(), expires, ..Document::default() }
    }

    #[test]
    fn each_document_is_told_at_sixty_thirty_and_seven_days() {
        let personal = Personal { papers: vec![paper("p", Sort::Passport, Some(day(6, 30)))], ..Personal::default() };
        let mut told = BTreeMap::new();
        let mut days = Vec::new();
        let mut today = day(4, 1);
        while today <= day(7, 5) {
            if let [one] = &due(&personal, &told, today)[..] {
                days.push(one.left);
                mark(&mut told, &personal.papers[0], today);
            }
            today = today.succ_opt().unwrap();
        }
        assert_eq!(days, [60, 30, 7]);
    }

    #[test]
    fn a_device_that_was_off_tells_once_when_it_is_back() {
        let personal = Personal { papers: vec![paper("p", Sort::Visa, Some(day(6, 30)))], ..Personal::default() };
        let mut told = BTreeMap::new();
        mark(&mut told, &personal.papers[0], day(5, 5));
        assert!(due(&personal, &told, day(5, 20)).is_empty());
        assert_eq!(due(&personal, &told, day(6, 28))[0].left, 2);
        assert!(due(&personal, &told, day(7, 1)).is_empty(), "an expired one is shown in the list, not told again");
    }

    #[test]
    fn a_renewed_document_starts_over_and_one_without_a_date_is_quiet() {
        let old = paper("p", Sort::Passport, Some(day(6, 30)));
        let mut told = BTreeMap::new();
        mark(&mut told, &old, day(6, 28));
        let new = Personal { papers: vec![paper("p", Sort::Passport, Some(day(9, 30))), paper("q", Sort::Other, None)], ..Personal::default() };
        assert!(due(&new, &told, day(7, 1)).is_empty());
        assert_eq!(due(&new, &told, day(8, 5)).len(), 1);
        mark(&mut told, &new.papers[0], day(7, 1));
        assert!(told.is_empty());
    }

    #[test]
    fn the_notice_never_holds_a_number() {
        let owner = Some(Owner { id: "o".into(), name: "Omar Khan".into() });
        let personal = Personal { papers: vec![Document { owner, ..paper("p", Sort::Passport, Some(day(6, 30))) }], ..Personal::default() };
        let words = |today| due(&personal, &BTreeMap::new(), today)[0].words();
        assert_eq!(words(day(5, 31)), ("Passport (Omar Khan) expires in 30 days".into(), "On 30 June 2027. It is in My documents.".into()));
        assert_eq!(words(day(6, 29)).0, "Passport (Omar Khan) expires tomorrow");
        assert_eq!(words(day(6, 30)).0, "Passport (Omar Khan) expires today");
        assert!(!format!("{:?}", words(day(6, 1))).contains("X1234567"));
    }

    #[test]
    fn nothing_is_told_at_night() {
        use chrono::TimeZone;
        let at = |hour| Local.with_ymd_and_hms(2027, 6, 1, hour, 30, 0).unwrap();
        assert!(!awake(at(3)) && awake(at(9)) && awake(at(20)) && !awake(at(21)));
    }
}
