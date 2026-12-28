use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Datelike, Timelike};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::agent::Wake;
use crate::llm::{self, ChatMsg};
use crate::reasoning;
use crate::state::{OrrynState, SharedState};

const WANTED: usize = 4;
const VERSION: u8 = 2;
const MAX_OUTPUT: usize = 600;
const FRESH_SECONDS: i64 = 12 * 60 * 60;
const NEXT: usize = 3;
const CONTEXT_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Write,
    Plan,
    Learn,
    Make,
    Yours,
}

const READY: [(Kind, [&str; 4]); 4] = [
    (
        Kind::Plan,
        [
            "Plan a cheap dinner for four, with a shopping list",
            "Plan a relaxed weekend trip with a budget",
            "Give me a 20 minute workout with a timer",
            "Split my week into focus time and breaks",
        ],
    ),
    (
        Kind::Learn,
        [
            "Quiz me on world capitals",
            "Explain compound interest with a chart",
            "Teach me ten useful travel phrases in Spanish",
            "Explain how rainbows form, in simple words",
        ],
    ),
    (
        Kind::Write,
        [
            "Write a polite email to move a meeting",
            "Write a warm birthday message for a friend",
            "Write a short story about a lost robot",
            "Write a thank you note to my team",
        ],
    ),
    (
        Kind::Make,
        [
            "Make a tip calculator I can use",
            "Compare renting and buying a home in a table",
            "Make flash cards for the planets",
            "Make a packing list I can tick off",
        ],
    ),
];

fn ready_made(turn: usize) -> impl Iterator<Item = (Kind, String)> {
    READY.into_iter().enumerate().map(move |(at, (kind, all))| (kind, all[(turn + at) % all.len()].to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Starters {
    pub made_at: i64,
    #[serde(default)]
    pub version: u8,
    pub questions: Vec<String>,
}

#[derive(Default)]
struct Job {
    questions: Mutex<Vec<String>>,
    stop: AtomicBool,
    done: AtomicBool,
    changed: AtomicBool,
}

#[derive(Default)]
pub struct Suggestions {
    session: String,
    shown: Vec<String>,
    job: Option<Arc<Job>>,
    turn: usize,
}

impl Suggestions {
    pub fn want(&mut self, session: &str, state: &SharedState, wake: Wake) {
        let new_screen = self.session != session;
        if new_screen {
            self.session = session.to_string();
        }
        let (saved, made_at, ready) = {
            let state = state.read();
            let saved = state.starters.first().filter(|s| s.version == VERSION);
            (
                saved.map(|s| s.questions.clone()).unwrap_or_default(),
                saved.map_or(0, |s| s.made_at),
                able(&state),
            )
        };
        if new_screen {
            self.shown = saved;
        }
        let stale = chrono::Utc::now().timestamp() - made_at > FRESH_SECONDS;
        let missing = self.shown.is_empty() && self.job.is_none();
        if ready && !self.running() && (missing || (new_screen && stale)) {
            self.start(state, wake);
        }
    }

    pub fn ideas(&self, day: usize) -> Vec<(Kind, String)> {
        let yours = self.questions().into_iter().map(|question| (Kind::Yours, question));
        yours.chain(ready_made(day + self.turn)).take(WANTED).collect()
    }

    pub fn refresh(&mut self, state: &SharedState, wake: Wake) {
        self.turn += 1;
        if !self.running() && able(&state.read()) {
            self.shown.clear();
            self.start(state, wake);
        }
    }

    fn start(&mut self, state: &SharedState, wake: Wake) {
        let job: Arc<Job> = Arc::default();
        self.job = Some(job.clone());
        let prompt = prompt(&state.read());
        let state = state.clone();
        let _ = std::thread::Builder::new()
            .name("orryn-suggest".into())
            .spawn(move || {
                generate(&job, &state, prompt, &wake);
                let questions = job.questions.lock().clone();
                if questions.len() >= 2 {
                    state.write().save_starters(Starters {
                        made_at: chrono::Utc::now().timestamp(),
                        version: VERSION,
                        questions,
                    });
                }
                job.done.store(true, Ordering::Release);
                job.changed.store(true, Ordering::Release);
                wake();
            });
    }

    pub fn running(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| !job.done.load(Ordering::Acquire))
    }

    pub fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    fn questions(&self) -> Vec<String> {
        if !self.shown.is_empty() {
            return self.shown.clone();
        }
        self.job
            .as_ref()
            .map(|job| job.questions.lock().clone())
            .unwrap_or_default()
    }

    pub fn thinking(&self) -> bool {
        self.shown.is_empty() && self.running()
    }

    pub fn changed(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.changed.swap(false, Ordering::AcqRel))
    }
}

#[derive(Default)]
pub struct FollowUps {
    key: (String, u64),
    job: Option<Arc<Job>>,
}

impl FollowUps {
    pub fn start(
        &mut self,
        (session, reply): (&str, u64),
        question: &str,
        answer: &str,
        state: &SharedState,
        wake: Wake,
    ) {
        self.stop();
        if !able(&state.read()) {
            return;
        }
        self.key = (session.to_string(), reply);
        let job: Arc<Job> = Arc::default();
        self.job = Some(job.clone());
        let prompt = format!(
            "I asked: {}\nYou answered: {}\n\nWrite {NEXT} short questions I could ask you next about this exact topic. \
             Under 8 words each, each ending with a question mark. One per line and nothing else.",
            clip(question),
            clip(answer)
        );
        let state = state.clone();
        let _ = std::thread::Builder::new()
            .name("orryn-follow".into())
            .spawn(move || generate(&job, &state, prompt, &wake));
    }

    pub fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn questions(&self, session: &str, reply: u64) -> Vec<String> {
        let mut found = match &self.job {
            Some(job) if self.key.1 == reply && self.key.0 == session => {
                job.questions.lock().clone()
            }
            _ => Vec::new(),
        };
        found.truncate(NEXT);
        found
    }

    pub fn changed(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.changed.swap(false, Ordering::AcqRel))
    }
}

fn able(state: &OrrynState) -> bool {
    state.engine_ready && state.in_cloud().is_none()
}

fn clip(text: &str) -> String {
    text.chars().take(CONTEXT_CHARS).collect()
}

fn publish(job: &Job, text: &str, wake: &Wake) {
    let found = questions(text);
    let mut current = job.questions.lock();
    if found.len() > current.len() {
        *current = found;
        job.changed.store(true, Ordering::Release);
        drop(current);
        wake();
    }
}

fn generate(job: &Job, state: &SharedState, prompt: String, wake: &Wake) {
    if state.read().settings.go_easy && crate::care::check().is_some() {
        return;
    }
    let engine = llm::build_quiet_engine(state);
    if !engine.ready() || job.stop.load(Ordering::Relaxed) {
        return;
    }
    let mut text = String::new();
    let (tools, context) = crate::agent::opening(state);
    let messages = [ChatMsg::user(prompt)];
    let _ = engine.generate_stream(&messages, &tools, &context, &job.stop, &mut |chunk| {
        text.push_str(chunk);
        if chunk.contains('\n') || chunk.contains('?') {
            publish(job, &text, wake);
        }
        if reasoning::answer(&text).len() > MAX_OUTPUT
            || text.len() > MAX_OUTPUT * 8
            || job.questions.lock().len() >= WANTED
        {
            job.stop.store(true, Ordering::Relaxed);
        }
        true
    });
    publish(job, &text, wake);
}

fn prompt(state: &OrrynState) -> String {
    let now = chrono::Local::now();
    let part = match now.hour() {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    };
    let mut prompt = format!(
        "List {WANTED} requests a person could send to an AI assistant for help. \
         The person is asking the assistant, so never ask about the person's own day, plans or habits. \
         Good: How do I fall asleep faster? Can you plan a cheap dinner? \
         Bad: What did you read today? Did you finish your project?\n\
         Under 9 words each, each ending with a question mark. Different topics from the examples. \
         One per line and nothing else.\nIt is {} {part}.",
        now.weekday()
    );
    if state.settings.use_memory && !state.memories.is_empty() {
        let facts: Vec<&str> = state
            .memories
            .iter()
            .take(3)
            .map(|m| m.text.as_str())
            .collect();
        prompt.push_str(&format!("\nAbout me: {}", facts.join("; ")));
    }
    let recent: Vec<&str> = state
        .sessions
        .iter()
        .take(3)
        .map(|s| s.title.as_str())
        .collect();
    if !recent.is_empty() {
        prompt.push_str(&format!("\nI recently asked: {}", recent.join("; ")));
    }
    prompt
}

fn questions(text: &str) -> Vec<String> {
    let text = reasoning::answer(text);
    let mut found: Vec<String> = Vec::new();
    for line in text.split_inclusive(['\n', '?']) {
        let line = line
            .trim()
            .trim_start_matches(|c: char| c.is_ascii_digit() || "-*•.)(\"' ".contains(c))
            .replace("**", "");
        if line.ends_with('?')
            && (8..=90).contains(&line.chars().count())
            && !line.contains('<')
            && !about_the_user(&line)
            && !found.contains(&line)
        {
            found.push(line);
        }
    }
    found.truncate(WANTED);
    found
}

fn about_the_user(line: &str) -> bool {
    const SIGNS: [&str; 6] = [
        "did you", "have you", "are you", "was your", "were you", "your day",
    ];
    let line = line.to_ascii_lowercase();
    SIGNS.iter().any(|sign| line.contains(sign))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parking_lot::RwLock;

    use super::{FollowUps, Kind, Suggestions, WANTED, questions};
    use crate::cloud::{Account, Model, Service, model_id};
    use crate::state::OrrynState;

    #[test]
    fn there_are_always_ideas_and_your_own_come_first() {
        let mut suggest = Suggestions::default();
        let first = suggest.ideas(3);
        assert_eq!(first.len(), WANTED);
        assert!(first.iter().all(|(kind, _)| *kind != Kind::Yours));
        suggest.turn += 1;
        assert!(suggest.ideas(3).iter().zip(&first).all(|(new, old)| new.1 != old.1));
        suggest.shown = vec!["Can you plan my week?".into()];
        let mixed = suggest.ideas(3);
        assert_eq!((mixed.len(), &mixed[0]), (WANTED, &(Kind::Yours, "Can you plan my week?".to_string())));
    }

    #[test]
    fn nothing_is_thought_up_in_the_background_with_a_cloud_model() {
        let mut state = OrrynState::ephemeral();
        let model = Model { id: "large".into(), ..Model::default() };
        let account = Account { models: vec![model], ..Account::new(Service::Groq, "", "key") };
        state.use_model(model_id(&account.id, "large"));
        state.clouds.push(account);
        state.sync_engine_label();
        assert!(state.engine_ready);
        let state = Arc::new(RwLock::new(state));
        let (mut ideas, mut next) = (Suggestions::default(), FollowUps::default());
        ideas.want("chat", &state, Arc::new(|| {}));
        ideas.refresh(&state, Arc::new(|| {}));
        next.start(("chat", 1), "Why?", "Because.", &state, Arc::new(|| {}));
        assert!(ideas.job.is_none() && next.job.is_none());
        assert_eq!(ideas.ideas(3).len(), WANTED);
    }

    #[test]
    fn only_complete_questions_are_kept() {
        let text = "Here are four:\n1. What should I cook tonight?\n- \"How do I sleep better?\n**Can you plan my week?**\nWhat is";
        assert_eq!(
            questions(text),
            [
                "What should I cook tonight?",
                "How do I sleep better?",
                "Can you plan my week?"
            ]
        );
    }
}
