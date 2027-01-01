mod bench;
mod choices;
mod cloud;
mod files;
mod helpers;
mod house;
mod limits;
mod live;
mod longwork;
mod onweb;
mod pages;
mod personal;
mod phone;
mod programs;
mod projects;
mod prompts;
mod reading;
mod routines;
mod screens;
mod services;
pub mod stage;
mod steering;
mod surfaces;
mod turns;

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;

use crate::agent::Answer;
use crate::chat::Chat;
use crate::llm::scripted::{self, Install};
use crate::state::{OrrynState, SharedState};
use crate::tools::Approval;

pub struct Run {
    pub state: SharedState,
    pub chat: Chat,
    pub model: Install,
    pub answers: Vec<Answer>,
    pub asked: Vec<Approval>,
}

impl Run {
    pub fn with(replies: &[&str]) -> Self {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let model = scripted::install(&state, replies);
        let chat = Chat::restore(&state);
        Self { state, chat, model, answers: Vec::new(), asked: Vec::new() }
    }

    pub fn ask(&mut self, prompt: &str) -> &str {
        assert!(self.chat.send(prompt, &self.state, Arc::new(|| {})));
        self.finish()
    }

    pub fn change(&mut self, change: crate::chat::Change) -> &str {
        assert!(self.chat.change(change, &self.state, Arc::new(|| {})));
        self.finish()
    }

    pub fn hear(&mut self, prompt: &str, facts: Option<&str>) -> &str {
        self.hear_in(prompt, facts, "en", false)
    }

    pub fn hear_in(&mut self, prompt: &str, facts: Option<&str>, language: &str, unsure: bool) -> &str {
        let spoken = crate::agent::Spoken {
            facts: facts.unwrap_or_default().to_string(),
            language: language.to_string(),
            unsure,
            ..Default::default()
        };
        assert!(self.chat.send_spoken(prompt, spoken, &self.state, Arc::new(|| {})).is_some());
        self.finish()
    }

    fn finish(&mut self) -> &str {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.chat.pending() {
            assert!(Instant::now() < deadline, "the turn did not finish");
            self.chat.sync(&self.state);
            if let Some(ask) = self.chat.messages.last().and_then(|message| message.ask.clone())
                && self.asked.last().is_none_or(|before| before.id != ask.id || before.text != ask.text)
                && !self.answers.is_empty()
            {
                let answer = self.answers.remove(0);
                if let (Some(always), Answer::Yes) = (&ask.always, answer) {
                    always.set(&self.state);
                }
                self.chat.answer(ask.id, answer);
                self.asked.push(ask);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.chat.sync(&self.state);
        &self.chat.messages.last().unwrap().body
    }
}
