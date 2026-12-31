use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::{ChatMsg, GenerationStats, InferenceEngine, Shape};
use crate::state::SharedState;

static SCRIPTS: Mutex<Option<HashMap<usize, Arc<Script>>>> = Mutex::new(None);

#[derive(Default)]
pub struct Script {
    replies: Mutex<VecDeque<String>>,
    verdicts: Mutex<VecDeque<bool>>,
    pub seen: Mutex<Vec<Seen>>,
    pub checks: Mutex<usize>,
    held: Mutex<Option<(usize, usize)>>,
    waits: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub shape: Shape,
    pub model: String,
    pub users: Vec<String>,
    pub photos: usize,
    pub tools: Vec<String>,
    pub results: Vec<String>,
    pub context: String,
}

impl Seen {
    pub fn last_user(&self) -> &str {
        self.users.last().map_or("", String::as_str)
    }
}

impl Script {
    pub fn calls(&self) -> usize {
        self.seen.lock().unwrap().len()
    }

    pub fn seen(&self, at: usize) -> Seen {
        self.seen.lock().unwrap()[at].clone()
    }

    pub fn say(&self, replies: &[&str]) {
        self.replies.lock().unwrap().extend(replies.iter().map(|reply| reply.to_string()));
    }

    pub fn judge(&self, verdicts: &[bool]) {
        self.verdicts.lock().unwrap().extend(verdicts);
    }

    pub fn hold(&self, call: usize, pieces: usize) {
        *self.held.lock().unwrap() = Some((call, pieces));
    }

    pub fn waits(&self) -> bool {
        self.waits.load(Ordering::SeqCst)
    }

    pub fn go_on(&self) {
        *self.held.lock().unwrap() = None;
    }

    fn rest(&self, call: usize, pieces: usize, cancel: &AtomicBool) {
        while !cancel.load(Ordering::SeqCst) && *self.held.lock().unwrap() == Some((call, pieces)) {
            self.waits.store(true, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.waits.store(false, Ordering::SeqCst);
    }

    pub fn left(&self) -> usize {
        self.replies.lock().unwrap().len()
    }
}

pub struct Install {
    state: SharedState,
    pub script: Arc<Script>,
}

impl Drop for Install {
    fn drop(&mut self) {
        if let Some(all) = SCRIPTS.lock().unwrap().as_mut() {
            all.remove(&key(&self.state));
        }
    }
}

fn key(state: &SharedState) -> usize {
    Arc::as_ptr(state) as *const () as usize
}

pub fn install(state: &SharedState, replies: &[&str]) -> Install {
    let script = Arc::new(Script {
        replies: Mutex::new(replies.iter().map(|reply| reply.to_string()).collect()),
        ..Script::default()
    });
    SCRIPTS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(key(state), script.clone());
    Install { state: state.clone(), script }
}

pub fn engine(state: &SharedState, shape: Shape, model: &str) -> Option<Box<dyn InferenceEngine>> {
    let script = SCRIPTS.lock().unwrap().as_ref()?.get(&key(state))?.clone();
    let cloud = state.read().in_cloud().is_some();
    Some(Box::new(Scripted { script, shape, model: model.to_string(), cloud }))
}

struct Scripted {
    script: Arc<Script>,
    shape: Shape,
    model: String,
    cloud: bool,
}

impl InferenceEngine for Scripted {
    fn label(&self) -> &str {
        "Scripted model"
    }

    fn ready(&self) -> bool {
        true
    }

    fn supports_tools(&self) -> bool {
        true
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        if self.shape == Shape::Verdict {
            *self.script.checks.lock().unwrap() += 1;
            let covered = matches!(messages.last(), Some(ChatMsg::User { text, .. }) if text == crate::agent::COVERED);
            let yes = self.script.verdicts.lock().unwrap().pop_front().unwrap_or(covered);
            on_chunk(if yes { "yes" } else { "no" });
            return Ok(GenerationStats::default());
        }
        self.script.seen.lock().unwrap().push(Seen {
            shape: self.shape,
            model: self.model.clone(),
            users: messages
                .iter()
                .filter_map(|message| match message {
                    ChatMsg::User { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect(),
            photos: messages
                .iter()
                .map(|message| match message {
                    ChatMsg::User { photos, .. } => photos.len(),
                    _ => 0,
                })
                .sum(),
            results: messages
                .iter()
                .filter_map(|message| match message {
                    ChatMsg::Tool { content, .. } => Some(content.clone()),
                    _ => None,
                })
                .collect(),
            tools: tools
                .iter()
                .filter_map(|tool| tool["function"]["name"].as_str().map(String::from))
                .collect(),
            context: memory_context.to_string(),
        });
        let reply = self
            .script
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| "The script ran out of replies.".into());
        let call = self.script.calls() - 1;
        let chars: Vec<char> = reply.chars().collect();
        for (at, piece) in chars.chunks(24).enumerate() {
            self.script.rest(call, at, cancel);
            if cancel.load(Ordering::Relaxed) || !on_chunk(&piece.iter().collect::<String>()) {
                break;
            }
        }
        Ok(GenerationStats {
            model_name: if self.cloud { crate::cloud::tagged("Scripted model") } else { "Scripted model".into() },
            tokens: chars.len(),
            tok_per_sec: 0.0,
            truncated: false,
            looped: false,
            notice: None,
        })
    }
}
