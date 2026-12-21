mod pages;
mod prompts;
mod reading;
mod surfaces;
mod turns;

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;

use crate::chat::Chat;
use crate::llm::scripted::{self, Install};
use crate::state::{OrrynState, SharedState};

pub struct Run {
    pub state: SharedState,
    pub chat: Chat,
    pub model: Install,
}

impl Run {
    pub fn with(replies: &[&str]) -> Self {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let model = scripted::install(&state, replies);
        let chat = Chat::restore(&state);
        Self { state, chat, model }
    }

    pub fn ask(&mut self, prompt: &str) -> &str {
        assert!(self.chat.send(prompt, &self.state, Arc::new(|| {})));
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.chat.pending() {
            assert!(Instant::now() < deadline, "the turn did not finish");
            self.chat.sync(&self.state);
            std::thread::sleep(Duration::from_millis(5));
        }
        self.chat.sync(&self.state);
        &self.chat.messages.last().unwrap().body
    }
}
