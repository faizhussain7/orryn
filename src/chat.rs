use crate::agent::{AgentStep, Progress, Request, StepKind, StepStatus, Turn, Wake};
use crate::genui::UiBlock;
use crate::llm::ChatMsg;
use crate::reader;
use crate::state::{ChatSession, OrrynState, SavedMessage, SharedState};
use crate::tools;
use crate::web;

#[derive(Debug, Clone, Default)]
pub struct Message {
    pub id: u64,
    pub user: bool,
    pub body: String,
    pub time: String,
    pub model_tag: Option<String>,
    pub speed_tag: Option<String>,
    pub streaming: bool,
    pub steps: Vec<AgentStep>,
    pub steps_open: bool,
    pub blocks: Vec<UiBlock>,
}

pub const INTERRUPTED: &str =
    "The app closed before this reply finished. Tap retry to run it again.";

#[derive(Default)]
pub struct Chat {
    pub session_id: String,
    pub messages: Vec<Message>,
    pub attachment: Option<(String, String)>,
    next_id: u64,
    turn: Option<(u64, Turn)>,
}

impl Chat {
    pub fn restore(state: &SharedState) -> Self {
        let mut chat = Chat::default();
        chat.clear();
        let latest = state.read().sessions.first().cloned();
        if let Some(session) = latest {
            chat.load(session);
        }
        chat
    }

    pub fn pending(&self) -> bool {
        self.turn.is_some()
    }

    fn clear(&mut self) {
        self.session_id = uuid::Uuid::new_v4().to_string();
        self.messages.clear();
        self.next_id = 1;
    }

    fn load(&mut self, session: ChatSession) {
        self.session_id = session.id;
        self.messages = session
            .messages
            .into_iter()
            .zip(1..)
            .map(|(m, id)| Message {
                id,
                user: m.user,
                body: m.body,
                time: m.time,
                model_tag: m.model_tag,
                speed_tag: m.speed_tag,
                ..Message::default()
            })
            .collect();
        if let Some(time) = self
            .messages
            .last()
            .filter(|m| m.user)
            .map(|m| m.time.clone())
        {
            self.messages.push(Message {
                id: self.messages.len() as u64 + 1,
                body: INTERRUPTED.into(),
                time,
                ..Message::default()
            });
        }
        self.next_id = self.messages.len() as u64 + 1;
    }

    pub fn new_session(&mut self, state: &SharedState) {
        self.stop();
        self.persist(state);
        self.clear();
    }

    pub fn open_session(&mut self, id: &str, state: &SharedState) {
        self.stop();
        self.persist(state);
        let found = state.read().sessions.iter().find(|s| s.id == id).cloned();
        if let Some(session) = found {
            self.load(session);
        }
    }

    pub fn delete_session(&mut self, id: &str, state: &SharedState) {
        state.write().delete_session(id);
        if self.session_id == id {
            self.stop();
            self.clear();
        }
    }

    pub fn persist(&self, state: &SharedState) {
        let Some(first) = self
            .messages
            .iter()
            .find(|m| m.user && !m.body.trim().is_empty())
        else {
            return;
        };
        let raw = first.body.trim().replace('\n', " ");
        let title = if raw.chars().count() > 48 {
            format!("{}…", raw.chars().take(48).collect::<String>())
        } else {
            raw
        };
        let (model_id, model_name) = {
            let g = state.read();
            (g.settings.active_model.clone(), active_model_name(&g))
        };
        let messages = self
            .messages
            .iter()
            .filter(|m| !m.streaming || !m.body.is_empty())
            .map(|m| SavedMessage {
                id: m.id,
                user: m.user,
                body: m.body.clone(),
                time: m.time.clone(),
                model_tag: m.model_tag.clone(),
                speed_tag: m.speed_tag.clone(),
            })
            .collect();
        state.write().upsert_session(ChatSession {
            id: self.session_id.clone(),
            title,
            model_id,
            model_name,
            updated_at: chrono::Utc::now().timestamp(),
            messages,
        });
    }

    pub fn send(&mut self, prompt: &str, state: &SharedState, wake: Wake) -> bool {
        let prompt = prompt.trim().to_string();
        if prompt.is_empty() || self.pending() {
            return false;
        }
        let time = chrono::Local::now().format("%H:%M").to_string();
        self.messages.push(Message {
            id: self.next_id,
            user: true,
            body: prompt.clone(),
            time: time.clone(),
            ..Message::default()
        });
        let history = self.history();

        let (model_name, web_on, device_tools, cards, memory_context, memory_count) = {
            let g = state.read();
            let facts: Vec<&str> = if g.settings.use_memory {
                g.memories.iter().map(|m| m.text.as_str()).collect()
            } else {
                Vec::new()
            };
            (
                active_model_name(&g),
                g.settings.web_search,
                g.settings.use_tools,
                g.settings.show_cards,
                facts.join("\n"),
                facts.len(),
            )
        };
        let slash_tool = tools::parse_slash_tool(&prompt);
        let wants_image = web_on && slash_tool.is_none() && web::wants_image(&prompt);
        let image = wants_image.then(|| self.image_subject()).flatten();
        let links = if web_on && slash_tool.is_none() {
            reader::urls_in(&prompt)
        } else {
            Vec::new()
        };
        let do_web = (web_on
            && web::should_auto_search(&prompt)
            && slash_tool.is_none()
            && image.is_none()
            && links.is_empty())
            || prompt.to_ascii_lowercase().starts_with("/web ");
        let search_query = do_web.then(|| web::contextual_query(&prompt, self.previous_question()));
        let attachment = if slash_tool.is_none() {
            self.attachment.take()
        } else {
            None
        };

        let first_step = if let Some(tool) = &slash_tool {
            AgentStep::running(StepKind::Tool, tool.step_label(), None)
        } else if do_web {
            AgentStep::running(StepKind::Web, "Searching web…", search_query.clone())
        } else {
            AgentStep::running(
                StepKind::Model,
                "Preparing local model…",
                model_name.clone(),
            )
        };

        let reply_id = self.next_id + 1;
        self.next_id += 2;
        self.messages.push(Message {
            id: reply_id,
            time,
            model_tag: model_name,
            streaming: true,
            steps: vec![first_step],
            ..Message::default()
        });
        self.persist(state);

        let request = Request {
            prompt,
            history,
            memory_context,
            memory_count,
            slash_tool,
            web: search_query,
            web_enabled: web_on,
            links,
            device_tools,
            cards,
            image,
            attachment,
        };
        self.turn = Some((reply_id, Turn::start(request, state.clone(), wake)));
        true
    }

    fn previous_question(&self) -> Option<&str> {
        self.messages
            .iter()
            .rev()
            .filter(|m| m.user)
            .nth(1)
            .map(|m| m.body.as_str())
    }

    fn image_subject(&self) -> Option<String> {
        self.messages
            .iter()
            .rev()
            .filter(|m| m.user)
            .take(4)
            .find_map(|m| web::image_subject(&m.body))
    }

    pub fn to_markdown(&self) -> String {
        self.messages
            .iter()
            .filter(|m| !m.body.trim().is_empty())
            .map(|m| {
                format!(
                    "**{}**\n\n{}",
                    if m.user { "You" } else { "Orryn" },
                    m.body.trim()
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    }

    fn history(&self) -> Vec<ChatMsg> {
        self.messages
            .iter()
            .filter(|m| m.user || (!m.body.trim().is_empty() && m.body != INTERRUPTED))
            .map(|m| {
                if m.user {
                    ChatMsg::User(m.body.clone())
                } else {
                    ChatMsg::Assistant {
                        content: m.body.clone(),
                        tool_calls: Vec::new(),
                    }
                }
            })
            .collect()
    }

    pub fn sync(&mut self, state: &SharedState) -> bool {
        let Some((reply_id, turn)) = &self.turn else {
            return false;
        };
        let progress = turn.snapshot();
        let reply_id = *reply_id;
        let stream = state.read().settings.stream_replies;
        let finished = progress.finished.is_some();
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == reply_id) {
            apply(message, progress, stream);
        }
        if finished {
            self.turn = None;
            self.persist(state);
        }
        true
    }

    pub fn stop(&mut self) {
        let Some((reply_id, turn)) = self.turn.take() else {
            return;
        };
        turn.cancel();
        let partial = turn.snapshot().text;
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == reply_id) {
            message.streaming = false;
            for step in &mut message.steps {
                if step.status == StepStatus::Running {
                    step.status = StepStatus::Done;
                }
            }
            if message.body.is_empty() {
                message.body = if partial.is_empty() {
                    "Generation stopped.".into()
                } else {
                    partial
                };
            }
        }
    }

    pub fn regenerate(&mut self, state: &SharedState, wake: Wake) -> bool {
        if self.pending() {
            return false;
        }
        let Some(at) = self.messages.iter().rposition(|m| m.user) else {
            return false;
        };
        let prompt = self.messages[at].body.clone();
        self.messages.truncate(at);
        self.send(&prompt, state, wake)
    }
}

fn apply(message: &mut Message, progress: Progress, stream: bool) {
    if !progress.steps.is_empty() {
        message.steps = progress.steps;
    }
    if !progress.blocks.is_empty() {
        message.blocks = progress.blocks;
    }
    let Some(result) = progress.finished else {
        if stream {
            message.body = progress.text;
        }
        return;
    };
    message.streaming = false;
    let text = progress.text;
    match result {
        Some(Ok(stats)) => {
            if !text.is_empty() {
                message.body = text;
            } else if message.body.is_empty() && message.blocks.is_empty() {
                message.body =
                    "I could not produce an answer. Try rephrasing, or turn on Web to look it up."
                        .into();
            }
            if !stats.model_name.is_empty() {
                message.model_tag = Some(short_model_name(&stats.model_name));
            }
            if stats.tokens > 0 && stats.tok_per_sec > 0.1 {
                message.speed_tag = Some(format!("{:.1} tok/s", stats.tok_per_sec));
            }
        }
        Some(Err(err)) => message.body = format!("Local engine error: {err}"),
        None => {
            if !text.is_empty() {
                message.body = text;
            }
        }
    }
}

fn short_model_name(label: &str) -> String {
    label.split(" · ").next().unwrap_or(label).to_string()
}

pub fn active_model_name(state: &OrrynState) -> Option<String> {
    state
        .engine_ready
        .then(|| short_model_name(state.engine_label.trim_end_matches(" ready")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use parking_lot::RwLock;

    use super::*;

    fn state() -> SharedState {
        Arc::new(RwLock::new(OrrynState::ephemeral()))
    }

    fn finish(chat: &mut Chat, state: &SharedState) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while chat.pending() {
            assert!(Instant::now() < deadline, "turn did not finish");
            chat.sync(state);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_turn_without_a_model_answers_and_is_saved() {
        let state = state();
        let mut chat = Chat::restore(&state);
        assert!(chat.send("hello there", &state, Arc::new(|| {})));
        assert!(!chat.send("while busy", &state, Arc::new(|| {})));
        finish(&mut chat, &state);

        assert_eq!(chat.messages.len(), 2);
        assert!(!chat.messages[1].streaming);
        assert!(!chat.messages[1].body.is_empty());
        let saved = state.read();
        assert_eq!(saved.sessions.len(), 1);
        assert_eq!(saved.sessions[0].title, "hello there");
        assert_eq!(saved.sessions[0].messages.len(), 2);
    }

    #[test]
    fn regenerate_replaces_the_last_exchange_and_sessions_can_be_reopened() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.send("first question", &state, Arc::new(|| {}));
        finish(&mut chat, &state);
        assert!(chat.regenerate(&state, Arc::new(|| {})));
        finish(&mut chat, &state);
        assert_eq!(chat.messages.len(), 2);

        let first = chat.session_id.clone();
        chat.new_session(&state);
        assert!(chat.messages.is_empty());
        chat.open_session(&first, &state);
        assert_eq!(chat.messages[0].body, "first question");

        chat.delete_session(&first, &state);
        assert!(chat.messages.is_empty() && state.read().sessions.is_empty());
    }

    #[test]
    fn a_reply_lost_when_the_app_closed_can_be_retried() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.send("still waiting", &state, Arc::new(|| {}));

        let mut reopened = Chat::restore(&state);
        assert_eq!(reopened.messages.len(), 2);
        assert_eq!(reopened.messages[1].body, INTERRUPTED);
        assert!(reopened.regenerate(&state, Arc::new(|| {})));
        finish(&mut reopened, &state);
        assert_eq!(reopened.messages.len(), 2);
        assert_ne!(reopened.messages[1].body, INTERRUPTED);
    }
}
