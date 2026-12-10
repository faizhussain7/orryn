use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Datelike, Timelike};
use parking_lot::Mutex;

use crate::agent::Wake;
use crate::llm::{self, ChatMsg};
use crate::state::{OrrynState, SharedState};

const WANTED: usize = 4;
const MAX_OUTPUT: usize = 600;

#[derive(Default)]
struct Job {
    questions: Mutex<Vec<String>>,
    stop: AtomicBool,
    done: AtomicBool,
    changed: AtomicBool,
}

#[derive(Default)]
pub struct Suggestions {
    key: String,
    job: Arc<Job>,
}

impl Suggestions {
    pub fn want(&mut self, session: &str, state: &SharedState, wake: Wake) {
        let key = {
            let state = state.read();
            match &state.settings.active_model {
                Some(model) if state.engine_ready => format!("{session}|{model}"),
                _ => String::new(),
            }
        };
        if key == self.key {
            return;
        }
        self.stop();
        self.job = Arc::default();
        self.key = key;
        if self.key.is_empty() {
            return;
        }
        let prompt = prompt(&state.read());
        let (job, state) = (self.job.clone(), state.clone());
        let _ = std::thread::Builder::new()
            .name("orryn-suggest".into())
            .spawn(move || {
                generate(&job, &state, prompt, &wake);
                job.done.store(true, Ordering::Release);
                job.changed.store(true, Ordering::Release);
                wake();
            });
    }

    pub fn stop(&self) {
        self.job.stop.store(true, Ordering::Relaxed);
    }

    pub fn questions(&self) -> Vec<String> {
        self.job.questions.lock().clone()
    }

    pub fn thinking(&self) -> bool {
        !self.key.is_empty() && !self.job.done.load(Ordering::Acquire)
    }

    pub fn changed(&self) -> bool {
        self.job.changed.swap(false, Ordering::AcqRel)
    }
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
    let engine = llm::build_engine(state);
    if !engine.ready() || job.stop.load(Ordering::Relaxed) {
        return;
    }
    let mut text = String::new();
    let _ = engine.generate_stream(&[ChatMsg::User(prompt)], &[], "", &job.stop, &mut |chunk| {
        text.push_str(chunk);
        if chunk.contains('\n') || chunk.contains('?') {
            publish(job, &text, wake);
        }
        if text.len() > MAX_OUTPUT || job.questions.lock().len() >= WANTED {
            job.stop.store(true, Ordering::Relaxed);
        }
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
        "Write {WANTED} short, different questions that I, the user, might type to you now. \
         Under 9 words each, each ending with a question mark. One per line and nothing else.\n\
         It is {} {part}.",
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
    let text = text.rsplit("</think>").next().unwrap_or(text);
    let mut found: Vec<String> = Vec::new();
    for line in text.split_inclusive(['\n', '?']) {
        let line = line
            .trim()
            .trim_start_matches(|c: char| c.is_ascii_digit() || "-*•.)(\"' ".contains(c))
            .replace("**", "");
        if line.ends_with('?')
            && (8..=90).contains(&line.chars().count())
            && !line.contains('<')
            && !found.contains(&line)
        {
            found.push(line);
        }
    }
    found.truncate(WANTED);
    found
}

#[cfg(test)]
mod tests {
    use super::questions;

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
