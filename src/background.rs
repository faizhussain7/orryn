use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::agent::{Answer, Progress, StepKind, StepStatus, Turn};
use crate::genui::UiBlock;
use crate::reasoning;
use crate::screen::{PHONE, show};
use crate::tools::Approval;

const TITLE: usize = 60;
const LABEL: usize = 70;
const ANSWER: usize = 320;
const SHOWN_STEPS: usize = 4;
const BEAT: Duration = Duration::from_secs(1);

struct Live {
    session: String,
    reply: u64,
    title: String,
    turn: Turn,
    started: i64,
}

struct Wait {
    title: String,
    status: &'static str,
    chip: &'static str,
    stop: Arc<AtomicBool>,
    started: i64,
}

static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());
static WAITS: Mutex<Vec<Wait>> = Mutex::new(Vec::new());
static WATCHED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub status: String,
    pub steps: Vec<String>,
    pub done: usize,
    pub chip: String,
    pub part: Option<(usize, usize)>,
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
    title: String,
    turn: Turn,
}

pub fn hold(session: &str, reply: u64, prompt: &str, turn: &Turn) -> Held {
    let title = heading(prompt);
    LIVE.lock().push(Live {
        session: session.to_string(),
        reply,
        title: title.clone(),
        turn: turn.clone(),
        started: chrono::Utc::now().timestamp_millis(),
    });
    follow();
    Held {
        session: session.to_string(),
        reply,
        title,
        turn: turn.clone(),
    }
}

fn follow() {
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
}

pub struct Stay(Arc<AtomicBool>);

pub fn stay(title: &str, status: &'static str, chip: &'static str, stop: &Arc<AtomicBool>) -> Stay {
    if cfg!(target_os = "android") {
        let started = chrono::Utc::now().timestamp_millis();
        WAITS.lock().push(Wait { title: title.to_string(), status, chip, stop: stop.clone(), started });
        follow();
    }
    Stay(stop.clone())
}

impl Drop for Stay {
    fn drop(&mut self) {
        let mut waits = WAITS.lock();
        let before = waits.len();
        waits.retain(|wait| !Arc::ptr_eq(&wait.stop, &self.0));
        if waits.len() < before && waits.is_empty() && LIVE.lock().is_empty() {
            crate::notify::finished("", "", "");
        }
    }
}

pub fn stand_by(names: &[&str]) {
    #[cfg(target_os = "android")]
    crate::platform::replies::wait(&match names {
        [] => String::new(),
        [one] => format!("Ready for {one}"),
        [first, rest @ ..] => format!("Ready for {first} and {} more", rest.len()),
    });
    #[cfg(not(target_os = "android"))]
    let _ = names;
}

pub fn working() -> Vec<String> {
    LIVE.lock().iter().filter(|live| !live.turn.cancelled()).map(|live| live.session.clone()).collect()
}

pub fn find(session: &str) -> Option<(u64, Turn)> {
    LIVE.lock()
        .iter()
        .rev()
        .find(|live| live.session == session && !live.turn.cancelled())
        .map(|live| (live.reply, live.turn.clone()))
}

#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
pub fn stop_all() {
    for live in LIVE.lock().iter() {
        live.turn.cancel();
    }
    for wait in WAITS.lock().iter() {
        wait.stop.store(true, Ordering::Relaxed);
    }
}

pub fn tell(words: &str, language: &str) -> bool {
    if matches!(crate::voice::quick(words, language), Some(crate::voice::Quick::Stop)) {
        show::stop();
        return true;
    }
    let shown = LIVE.lock().iter().rev().find(|live| live.turn.shown()).map(|live| live.turn.clone());
    shown.is_some_and(|turn| turn.tell(words))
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

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_string();
    }
    let start: String = text.chars().take(most).collect();
    let whole = match start.rfind(char::is_whitespace) {
        Some(at) if at > start.len() / 2 => &start[..at],
        _ => start.as_str(),
    };
    format!(
        "{}…",
        whole.trim_end_matches(|c: char| !c.is_alphanumeric() && !")]\"'”’%".contains(c))
    )
}

pub fn readable(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut lines = vec![String::new()];
    let mut hidden = 0usize;
    let mut cells = 0usize;
    let mut marker = false;
    let mut lists: Vec<Option<u64>> = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Start(
                Tag::CodeBlock(_) | Tag::Image { .. } | Tag::HtmlBlock | Tag::TableHead,
            ) => {
                hidden += 1;
            }
            Event::End(
                TagEnd::CodeBlock | TagEnd::Image | TagEnd::HtmlBlock | TagEnd::TableHead,
            ) => hidden = hidden.saturating_sub(1),
            _ if hidden > 0 => {}
            Event::Start(Tag::List(first)) => lists.push(first),
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                lines.push(match lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}. ", *number - 1)
                    }
                    _ => "• ".into(),
                });
                marker = true;
            }
            Event::Start(Tag::Paragraph | Tag::Heading { .. }) if marker => marker = false,
            Event::Start(Tag::Paragraph | Tag::Heading { .. } | Tag::TableRow)
            | Event::HardBreak
            | Event::SoftBreak => {
                lines.push(String::new());
                cells = 0;
            }
            Event::Start(Tag::TableCell) => {
                if cells > 0
                    && let Some(line) = lines.last_mut()
                {
                    line.push_str(", ");
                }
                cells += 1;
            }
            Event::Text(text) | Event::Code(text) => {
                marker = false;
                if let Some(line) = lines.last_mut() {
                    line.push_str(&text);
                }
            }
            _ => {}
        }
    }
    lines
        .iter()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty() && line != "•")
        .collect::<Vec<_>>()
        .join("\n")
}

fn heading(prompt: &str) -> String {
    if prompt.starts_with(crate::tools::RAN) {
        return "Reading the command's result".into();
    }
    let line = cut(&readable(prompt).replace('\n', " "), TITLE);
    let mut letters = line.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Working on your reply".into(),
    }
}

fn label(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(line.trim_end_matches(['…', '.']), LABEL)
}

fn question(live: &Live, ask: &Approval) -> Question {
    const SHORT: usize = 300;
    let mut text = ask.text.trim().to_string();
    if let Some(note) = &ask.note {
        text.push_str("\n\n");
        text.push_str(note);
    }
    let whole = text.chars().count() <= SHORT && ask.choices.is_empty();
    if !ask.choices.is_empty() {
        text = format!("{}\n\n{}\n\nOpen Orryn to answer.", ask.text.trim(), ask.choices.join("\n"));
    } else if !whole {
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

fn part(blocks: &[UiBlock]) -> Option<(usize, usize)> {
    blocks.iter().find_map(|block| match block {
        UiBlock::Plan { steps, done } if steps.len() > 1 => Some(((done + 1).min(steps.len()), steps.len())),
        _ => None,
    })
}

fn view(live: &Live) -> View {
    let Progress {
        text, steps, ask, blocks, ..
    } = live.turn.snapshot();
    let part = part(&blocks);
    let finished: Vec<String> = steps
        .iter()
        .filter(|step| {
            step.status == StepStatus::Done
                && matches!(step.kind, StepKind::Tool | StepKind::Web | StepKind::File)
        })
        .map(|step| label(&step.label))
        .collect();
    let done = finished.len();
    let busy = steps
        .iter()
        .rev()
        .find(|step| step.status == StepStatus::Running && !matches!(step.kind, StepKind::Generate | StepKind::Said));
    let (status, chip) = if ask.is_some() {
        ("Waiting for your OK".to_string(), "Your OK")
    } else if let Some(step) = busy {
        match step.kind {
            StepKind::Web => (label(&step.label), "Web"),
            StepKind::File => (label(&step.label), "File"),
            StepKind::Model => ("Getting the model ready".into(), "Loading"),
            StepKind::Thought => ("Thinking it through".into(), "Thinking"),
            _ => (label(&step.label), "Working"),
        }
    } else if !reasoning::answer(&text).trim().is_empty() {
        ("Writing the reply".into(), "Writing")
    } else {
        ("Thinking it through".into(), "Thinking")
    };
    View {
        title: live.title.clone(),
        status,
        steps: finished[done.saturating_sub(SHOWN_STEPS)..].to_vec(),
        done,
        chip: part.filter(|_| ask.is_none()).map_or_else(|| chip.into(), |(at, all)| format!("{at} of {all}")),
        part,
        started: live.started,
        ask: ask.as_ref().map(|ask| question(live, ask)),
    }
}

fn waiting(wait: &Wait) -> View {
    View {
        title: wait.title.clone(),
        status: wait.status.into(),
        chip: wait.chip.into(),
        started: wait.started,
        ..View::default()
    }
}

fn watch() {
    let mut last = View::default();
    let mut sent = Instant::now();
    loop {
        std::thread::sleep(BEAT);
        let now = {
            let waits = WAITS.lock();
            let live = LIVE.lock();
            let shown = live
                .iter()
                .rev()
                .find(|live| live.turn.snapshot().ask.is_some())
                .or_else(|| live.last())
                .map(view)
                .or_else(|| waits.last().map(waiting));
            if shown.is_none() {
                WATCHED.store(false, Ordering::Release);
            }
            shown
        };
        let apart = !PHONE && !rune_notify::app_focused();
        show::small(now.as_ref().filter(|now| apart && now.part.is_some()).map_or("", |now| &now.chip));
        let Some(now) = now else {
            crate::notify::settled();
            return;
        };
        if (now != last || now.ask.is_some() && sent.elapsed() >= BEAT * 2)
            && crate::notify::live(&now)
        {
            sent = Instant::now();
            last = now;
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let waits = WAITS.lock();
        let mut live = LIVE.lock();
        live.retain(|live| live.session != self.session || live.reply != self.reply);
        if !live.is_empty() || !waits.is_empty() {
            return;
        }
        drop((waits, live));
        if self.turn.cancelled() {
            return crate::notify::finished("", "", "");
        }
        let end = self.turn.snapshot();
        let (note, body) = match end.finished {
            Some(Some(Err(problem))) => ("Could not finish", cut(&readable(&problem), ANSWER)),
            _ => (
                "Reply ready",
                cut(&readable(reasoning::answer(&end.text)), ANSWER),
            ),
        };
        let body = if body.is_empty() {
            "Open Orryn to see it.".into()
        } else {
            body
        };
        crate::notify::finished(&self.title, note, &body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_never_reaches_a_notification() {
        let reply = "## Top apps\n\nHere are **three** `apps` using [memory](https://a.b):\n\n| App | Use |\n|---|---|\n| **Cursor** | 3.3% |\n\n- one\n- *two*\n\n3. third\n4. fourth\n\n```ui\ncard \"x\"\n```\n\n![p](u)\n\n<b>Done</b>";
        assert_eq!(
            readable(reply),
            "Top apps\nHere are three apps using memory:\nCursor, 3.3%\n• one\n• two\n3. third\n4. fourth\nDone"
        );
    }

    #[test]
    fn a_plan_says_which_step_it_is_at() {
        let plan = |all: usize, done| [UiBlock::Plan { steps: vec!["Read".into(); all], done }];
        assert_eq!(part(&plan(5, 0)), Some((1, 5)));
        assert_eq!(part(&plan(5, 2)), Some((3, 5)));
        assert_eq!(part(&plan(5, 5)), Some((5, 5)));
        assert_eq!(part(&plan(1, 0)), None);
        assert_eq!(part(&[]), None);
    }

    #[test]
    fn a_request_becomes_a_short_heading() {
        assert_eq!(heading("open *music* and play"), "Open music and play");
        assert_eq!(heading("   "), "Working on your reply");
        let long = heading(&"plan a quiet week in Kyoto, ".repeat(6));
        assert!(long.chars().count() <= TITLE + 1 && long.ends_with('…') && !long.contains(",…"));
    }
}
