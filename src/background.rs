use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::agent::{Answer, Progress, StepKind, StepStatus, Turn};
use crate::reasoning;
use crate::tools::Approval;

const TAIL: usize = 180;
const BEAT: Duration = Duration::from_secs(1);

struct Live {
    session: String,
    reply: u64,
    turn: Turn,
    started: i64,
}

static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());
static WATCHED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub text: String,
    pub steps: String,
    pub done: usize,
    pub chip: &'static str,
    pub started: i64,
    pub ask: Option<Question>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub token: String,
    pub title: &'static str,
    pub text: String,
    pub accept: &'static str,
    pub whole: bool,
}

pub struct Held {
    session: String,
    reply: u64,
    turn: Turn,
}

pub fn hold(session: &str, reply: u64, turn: &Turn) -> Held {
    LIVE.lock().push(Live {
        session: session.to_string(),
        reply,
        turn: turn.clone(),
        started: chrono::Utc::now().timestamp_millis(),
    });
    #[cfg(target_os = "android")]
    crate::platform::replies::start();
    if !WATCHED.swap(true, Ordering::AcqRel) {
        let watching = std::thread::Builder::new()
            .name("orryn-live".into())
            .spawn(watch);
        if watching.is_err() {
            WATCHED.store(false, Ordering::Release);
        }
    }
    Held {
        session: session.to_string(),
        reply,
        turn: turn.clone(),
    }
}

pub fn find(session: &str) -> Option<(u64, Turn)> {
    LIVE.lock()
        .iter()
        .rev()
        .find(|live| live.session == session && !live.turn.cancelled())
        .map(|live| (live.reply, live.turn.clone()))
}

#[cfg(target_os = "android")]
pub fn stop_all() {
    for live in LIVE.lock().iter() {
        live.turn.cancel();
    }
}

fn token(session: &str, reply: u64, ask: u64) -> String {
    format!("{session}|{reply}|{ask}")
}

pub fn answer(given: &str, yes: bool) {
    let found = LIVE.lock().iter().find_map(|live| {
        let ask = live.turn.snapshot().ask?;
        (token(&live.session, live.reply, ask.id) == given).then(|| (live.turn.clone(), ask.id))
    });
    if let Some((turn, id)) = found {
        turn.answer(id, if yes { Answer::Yes } else { Answer::No });
    }
}

fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['*', '`', '#'], "")
}

fn tail(text: &str) -> String {
    let line = plain(text);
    let skip = line.chars().count().saturating_sub(TAIL);
    if skip == 0 {
        return line;
    }
    let end: String = line.chars().skip(skip).collect();
    format!(
        "…{}",
        end.split_once(' ').map_or(end.as_str(), |(_, rest)| rest)
    )
}

fn question(live: &Live, ask: &Approval) -> Question {
    const SHORT: usize = 300;
    let mut text = ask.text.trim().to_string();
    if let Some(note) = &ask.note {
        text.push_str("\n\n");
        text.push_str(note);
    }
    let whole = text.chars().count() <= SHORT;
    if !whole {
        text = text.chars().take(SHORT).collect();
        text.push_str("…\n\nOpen Orryn to read all of it.");
    }
    Question {
        token: token(&live.session, live.reply, ask.id),
        title: ask.title,
        text,
        accept: ask.accept,
        whole,
    }
}

fn view(live: &Live) -> View {
    let Progress {
        text, steps, ask, ..
    } = live.turn.snapshot();
    let finished: Vec<&str> = steps
        .iter()
        .filter(|step| {
            step.status == StepStatus::Done
                && !matches!(step.kind, StepKind::Generate | StepKind::Note)
        })
        .map(|step| step.label.as_str())
        .collect();
    let done = finished.len();
    let mut now = View {
        steps: finished[done.saturating_sub(5)..]
            .iter()
            .map(|label| format!("✓ {label}"))
            .collect::<Vec<_>>()
            .join("\n"),
        done,
        started: live.started,
        ..View::default()
    };
    let busy = steps
        .iter()
        .rev()
        .find(|step| step.status == StepStatus::Running && step.kind != StepKind::Generate);
    let answer = reasoning::answer(&text);
    if let Some(ask) = &ask {
        now.title = "Needs your OK".into();
        now.text = plain(ask.title);
        now.chip = "OK?";
        now.ask = Some(question(live, ask));
    } else if let Some(step) = busy {
        now.title = step.label.clone();
        now.text = tail(step.detail.as_deref().unwrap_or_default());
        now.chip = match step.kind {
            StepKind::Web => "Web",
            StepKind::File => "File",
            StepKind::Model => "Loading",
            _ => "Working",
        };
    } else if !answer.trim().is_empty() {
        now.title = "Writing the reply…".into();
        now.text = tail(answer);
        now.chip = "Writing";
    } else {
        now.title = "Thinking…".into();
        now.text = tail(&text.replace("<think>", ""));
        now.chip = "Thinking";
    }
    now
}

fn watch() {
    let mut last = View::default();
    let mut sent = Instant::now();
    loop {
        std::thread::sleep(BEAT);
        let live = LIVE.lock();
        let shown = live
            .iter()
            .rev()
            .find(|live| live.turn.snapshot().ask.is_some())
            .or_else(|| live.last());
        let Some(shown) = shown else {
            WATCHED.store(false, Ordering::Release);
            return;
        };
        let now = view(shown);
        if now != last || now.ask.is_some() && sent.elapsed() >= BEAT * 2 {
            sent = Instant::now();
            crate::notify::live(&now, &last);
            last = now;
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut live = LIVE.lock();
        live.retain(|live| live.session != self.session || live.reply != self.reply);
        if !live.is_empty() {
            return;
        }
        let (title, body) = if self.turn.cancelled() {
            (String::new(), String::new())
        } else {
            let end = self.turn.snapshot();
            match end.finished {
                Some(Some(Err(problem))) => ("The reply failed".into(), plain(&problem)),
                _ => {
                    let answer = plain(reasoning::answer(&end.text));
                    let mut start: String = answer.chars().take(400).collect();
                    if start.len() < answer.len() {
                        start.push('…');
                    }
                    if start.is_empty() {
                        start = "Tap to read it.".into();
                    }
                    ("Reply ready".into(), start)
                }
            }
        };
        crate::notify::finished(title, body);
    }
}
