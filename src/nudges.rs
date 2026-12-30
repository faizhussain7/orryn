use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::personal::expiry::Told;
use crate::state::OrrynState;

pub const DAY: i64 = 24 * 60 * 60 * 1000;
const REST: i64 = 14 * DAY;
const REFUSALS: u8 = 2;
const CUE_LASTS: Duration = Duration::from_secs(10 * 60);

const FIRST_CHATS: usize = 3;
const SETTLED_CHATS: usize = 5;
const SETTLED_DAYS: i64 = 4;
const MANY_CHATS: usize = 10;
const MUCH_TYPING: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nudge {
    Personalize,
    Sync,
    Backup,
    Device,
    Voice,
    Cloud,
    Service,
}

impl Nudge {
    pub const ALL: [Self; 7] =
        [Self::Personalize, Self::Sync, Self::Backup, Self::Device, Self::Voice, Self::Cloud, Self::Service];

    fn key(self) -> String {
        format!("{self:?}")
    }

    fn fits(self, facts: &Facts, cued: bool) -> bool {
        match self {
            Self::Personalize => !facts.personal && facts.chats >= FIRST_CHATS,
            Self::Sync => facts.devices && !facts.in_step,
            Self::Backup => !facts.backed_up && (facts.papers || facts.chats >= MANY_CHATS),
            Self::Device => !facts.devices && (cued || facts.chats >= SETTLED_CHATS && facts.days >= SETTLED_DAYS),
            Self::Voice => !facts.spoke && facts.typed >= MUCH_TYPING,
            Self::Cloud => !facts.cloud && cued,
            Self::Service => !facts.services && cued,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    SetUp,
    Later,
    Never,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    refused: u8,
    until: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nudges {
    pub shown_at: i64,
    answers: BTreeMap<String, Answer>,
    pub opened: BTreeSet<String>,
    pub backed_up_at: i64,
    pub spoke: bool,
    pub told: BTreeMap<String, Told>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Facts {
    pub chats: usize,
    pub typed: usize,
    pub days: i64,
    pub personal: bool,
    pub papers: bool,
    pub devices: bool,
    pub in_step: bool,
    pub cloud: bool,
    pub services: bool,
    pub backed_up: bool,
    pub spoke: bool,
}

impl Facts {
    pub fn of(state: &OrrynState, now: i64) -> Self {
        let first = state.sessions.iter().map(|chat| chat.updated_at).min().unwrap_or(now);
        let messages = || state.sessions.iter().flat_map(|chat| &chat.messages);
        Self {
            chats: state.sessions.len(),
            typed: messages().filter(|message| message.user).count(),
            days: (now - first) / DAY,
            personal: state.personal.locked || !state.personal.empty(),
            papers: !state.personal.papers.is_empty(),
            devices: !state.friends().is_empty(),
            in_step: state.in_step(),
            cloud: state.accounts().next().is_some(),
            services: !state.servers.is_empty(),
            backed_up: state.nudges.backed_up_at > 0,
            spoke: state.nudges.spoke || state.settings.hey_orryn || messages().any(|message| message.heard.is_some()),
        }
    }
}

impl Nudges {
    pub fn free(&self, now: i64) -> bool {
        now - self.shown_at >= DAY
    }

    fn allows(&self, nudge: Nudge, now: i64) -> bool {
        self.answers.get(&nudge.key()).is_none_or(|answer| answer.refused < REFUSALS && now >= answer.until)
    }

    pub fn due(&self, facts: &Facts, cue: Option<Nudge>, now: i64) -> Option<Nudge> {
        let good = |nudge: &Nudge| self.allows(*nudge, now) && nudge.fits(facts, cue == Some(*nudge));
        let mut wanted = cue.into_iter().chain(Nudge::ALL);
        self.free(now).then(|| wanted.find(good))?
    }

    pub fn answer(&mut self, nudge: Nudge, reply: Reply, now: i64) {
        let answer = self.answers.entry(nudge.key()).or_default();
        answer.until = now + REST;
        answer.refused = match reply {
            Reply::SetUp => answer.refused,
            Reply::Later => answer.refused.saturating_add(1),
            Reply::Never => REFUSALS,
        };
    }
}

static CUE: Mutex<Option<(Nudge, Instant)>> = Mutex::new(None);

pub fn cue(nudge: Nudge) {
    *CUE.lock() = Some((nudge, Instant::now()));
}

pub fn cued() -> Option<Nudge> {
    CUE.lock().filter(|(_, at)| at.elapsed() < CUE_LASTS).map(|(nudge, _)| nudge)
}

pub fn spent() {
    CUE.lock().take();
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 400 * DAY;

    fn at_home() -> Facts {
        Facts { chats: 40, typed: 200, days: 90, personal: true, devices: true, in_step: true, cloud: true, services: true, backed_up: true, spoke: true, papers: true }
    }

    #[test]
    fn each_reminder_comes_only_when_it_is_true() {
        let table: [(&str, Facts, Option<Nudge>, Option<Nudge>); 16] = [
            ("everything is set up", at_home(), None, None),
            ("a new user", Facts::default(), None, None),
            ("two chats are too early", Facts { chats: 2, ..Facts::default() }, None, None),
            ("a few chats, nothing about the user", Facts { chats: 3, ..Facts::default() }, None, Some(Nudge::Personalize)),
            ("devices that share nothing", Facts { in_step: false, ..at_home() }, None, Some(Nudge::Sync)),
            ("many chats, never backed up", Facts { backed_up: false, papers: false, ..at_home() }, None, Some(Nudge::Backup)),
            ("one document, never backed up", Facts { chats: 1, backed_up: false, ..at_home() }, None, Some(Nudge::Backup)),
            ("few chats, no document", Facts { chats: 6, papers: false, backed_up: false, ..at_home() }, None, None),
            ("no other device after days", Facts { devices: false, in_step: false, ..at_home() }, None, Some(Nudge::Device)),
            ("no other device on day one", Facts { devices: false, in_step: false, days: 1, ..at_home() }, None, None),
            ("asked for another device", Facts { devices: false, days: 0, ..at_home() }, Some(Nudge::Device), Some(Nudge::Device)),
            ("types a lot", Facts { spoke: false, ..at_home() }, None, Some(Nudge::Voice)),
            ("no cloud model", Facts { cloud: false, ..at_home() }, None, None),
            ("too heavy for this device", Facts { cloud: false, ..at_home() }, Some(Nudge::Cloud), Some(Nudge::Cloud)),
            ("needs a service", Facts { services: false, personal: false, ..at_home() }, Some(Nudge::Service), Some(Nudge::Service)),
            ("a cue that no longer fits", at_home(), Some(Nudge::Cloud), None),
        ];
        for (when, facts, cue, wanted) in table {
            assert_eq!(Nudges::default().due(&facts, cue, NOW), wanted, "{when}");
        }
    }

    #[test]
    fn at_most_one_a_day() {
        let facts = Facts { chats: 3, ..Facts::default() };
        let mut nudges = Nudges { shown_at: NOW, ..Nudges::default() };
        assert_eq!(nudges.due(&facts, Some(Nudge::Device), NOW + DAY - 1), None);
        assert_eq!(nudges.due(&facts, None, NOW + DAY), Some(Nudge::Personalize));
        nudges.answer(Nudge::Personalize, Reply::SetUp, NOW + DAY);
        assert_eq!(nudges.due(&facts, None, NOW + 2 * DAY), None);
    }

    #[test]
    fn not_now_waits_two_weeks_and_two_of_them_end_it() {
        let facts = Facts { chats: 3, ..Facts::default() };
        let mut nudges = Nudges::default();
        nudges.answer(Nudge::Personalize, Reply::Later, NOW);
        assert_eq!(nudges.due(&facts, None, NOW + 13 * DAY), None);
        assert_eq!(nudges.due(&facts, None, NOW + 14 * DAY), Some(Nudge::Personalize));
        nudges.answer(Nudge::Personalize, Reply::Later, NOW + 14 * DAY);
        assert_eq!(nudges.due(&facts, None, NOW + 300 * DAY), None);
    }

    #[test]
    fn never_means_never_and_only_for_that_one() {
        let facts = Facts { chats: 12, ..Facts::default() };
        let mut nudges = Nudges::default();
        nudges.answer(Nudge::Personalize, Reply::Never, NOW);
        assert_eq!(nudges.due(&facts, Some(Nudge::Personalize), NOW + 300 * DAY), Some(Nudge::Backup));
        for _ in 0..9 {
            nudges.answer(Nudge::Backup, Reply::SetUp, NOW);
        }
        assert_eq!(nudges.due(&facts, None, NOW + 14 * DAY), Some(Nudge::Backup), "choosing Set up is not a refusal");
    }

    #[test]
    fn the_answers_survive_a_restart_and_a_newer_orryn() {
        let mut nudges = Nudges::default();
        nudges.answer(Nudge::Voice, Reply::Never, NOW);
        let text = serde_json::to_string(&nudges).unwrap();
        assert_eq!(serde_json::from_str::<Nudges>(&text).unwrap(), nudges);
        let newer = r#"{"answers":{"Hologram":{"refused":1}},"later":true}"#;
        assert_eq!(serde_json::from_str::<Nudges>(newer).unwrap().shown_at, 0);
    }
}
