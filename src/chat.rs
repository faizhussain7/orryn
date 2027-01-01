use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use crate::agent::{self, AgentStep, Answer, Past, Progress, Recap, Request, Spoken, StepKind, StepStatus, Turn, Wake};
use crate::background;
use crate::genui::{Picture, UiBlock};
use crate::link::loan::Loan;
use crate::llm::ChatMsg;
use crate::page;
use crate::photo;
use crate::reader;
use crate::reasoning;
use crate::state::{Aside, ChatSession, OrrynState, Parted, Reach, SavedMessage, SharedState, read_picture};
use crate::surface::{Part, has_page, split};
use crate::tools;
use crate::web;

mod branch;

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
    pub thought_open: bool,
    pub opened: HashSet<usize>,
    pub blocks: Vec<UiBlock>,
    pub context: Option<(u32, u32)>,
    pub interrupted: bool,
    pub guarded: bool,
    pub ask: Option<tools::Approval>,
    pub resumes: u8,
    pub heard: Option<String>,
    pub screen: Option<(String, String)>,
    pub learned: bool,
    pub recap: Option<Recap>,
    pub since: Option<(String, Instant)>,
}

impl Message {
    fn mark_time(&mut self) {
        let name = agent::now(&self.steps).map(|step| step.label.clone()).unwrap_or_default();
        if self.since.as_ref().is_none_or(|(known, _)| *known != name) {
            self.since = Some((name, Instant::now()));
        }
    }

    pub fn worked(&self) -> bool {
        self.steps.iter().any(AgentStep::work)
    }

    pub fn answered(&self) -> bool {
        let empty = self.body.trim().is_empty() && self.blocks.is_empty();
        !(self.interrupted || empty || self.body == STOPPED || failed(&self.body))
    }

    fn saved(&self) -> SavedMessage {
        SavedMessage {
            id: self.id,
            user: self.user,
            body: self.body.clone(),
            time: self.time.clone(),
            model_tag: self.model_tag.clone(),
            speed_tag: self.speed_tag.clone(),
            blocks: self.blocks.clone(),
            steps: self.steps.clone(),
            context: self.context,
            guarded: self.guarded,
            heard: self.heard.clone(),
            learned: self.learned,
            recap: self.recap.clone(),
            unfinished: (self.streaming || self.interrupted).then_some(self.resumes),
        }
    }

    fn restored(saved: SavedMessage) -> Self {
        let unfinished = saved.unfinished.is_some();
        Self {
            id: saved.id,
            user: saved.user,
            interrupted: unfinished,
            resumes: saved.unfinished.unwrap_or(0),
            body: if unfinished && saved.body.is_empty() { INTERRUPTED.into() } else { saved.body },
            time: saved.time,
            model_tag: saved.model_tag,
            speed_tag: saved.speed_tag,
            blocks: restore_pictures(saved.blocks),
            steps: settled(saved.steps),
            context: saved.context,
            guarded: saved.guarded,
            heard: saved.heard,
            learned: saved.learned,
            recap: saved.recap,
            ..Self::default()
        }
    }
}

fn failed(body: &str) -> bool {
    trouble(body).is_some()
}

fn reworded(request: &mut Request, answer: &str, change: Change) {
    let asked = std::mem::take(&mut request.prompt);
    request.prompt = change.request(&asked, answer);
    if let Some(Past { message: ChatMsg::User { text, .. }, .. }) = request.history.last_mut() {
        *text = change.request(text, answer);
    }
    request.slash_tool = None;
    request.web = None;
    request.image = None;
    request.base = None;
    request.links.clear();
    request.device_tools = false;
    request.web_tools = false;
    request.added = false;
    request.skill = None;
    request.meeting = None;
    request.page = false;
    request.plan = false;
}

fn same_screen(before: &str, now: &str) -> bool {
    let old: HashSet<&str> = before.lines().collect();
    let new: HashSet<&str> = now.lines().collect();
    let shared = old.intersection(&new).count();
    shared * 10 >= old.len().max(new.len()) * 9
}

fn settled(mut steps: Vec<AgentStep>) -> Vec<AgentStep> {
    steps.iter_mut().filter(|step| step.kind == StepKind::Said).for_each(|step| step.status = StepStatus::Done);
    steps.retain(|step| step.status != StepStatus::Running);
    steps
}

pub const INTERRUPTED: &str =
    "The app closed before this reply finished. Tap retry to run it again.";
const STOPPED: &str = "Generation stopped.";
const LONG_ANSWER: usize = 120;
const TOO_SLOW: f32 = 3.0;
const MEMORY_ROOM: usize = 4_000;
const RECALLED: usize = 6;
const OLD_PHOTO: &str = "\n\n(A photo was attached here. It is no longer in view.)";
const ENGINE_ERROR: &str = "Local engine error:";
const CLOUD_ERROR: &str = "No answer from the cloud model.";
const DEVICE_ERROR: &str = "No answer from your other device.";

#[derive(Default)]
pub struct Chat {
    pub session_id: String,
    pub messages: Vec<Message>,
    aside: Vec<Aside>,
    pub attachment: Option<(String, String)>,
    pub photos: Vec<Picture>,
    pub changed: Vec<UiBlock>,
    pub guest: bool,
    lent: bool,
    order: Option<tools::ToolCall>,
    loan: Option<Arc<Loan>>,
    screen: Option<(String, String)>,
    create: bool,
    pub project: Option<String>,
    parted: Option<Parted>,
    backup: Option<(u64, String)>,
    changing: Option<(Change, String, Vec<UiBlock>)>,
    next_id: u64,
    turn: Option<(u64, Turn)>,
    asked: Option<Asked>,
    followed: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Shorter,
    Simpler,
    List,
}

impl Change {
    pub const ALL: [Self; 3] = [Self::Shorter, Self::Simpler, Self::List];

    pub fn name(self) -> &'static str {
        match self {
            Self::Shorter => "Shorter",
            Self::Simpler => "Simpler",
            Self::List => "As a list",
        }
    }

    fn wish(self) -> &'static str {
        match self {
            Self::Shorter => "in about a third of its length, with only what matters most",
            Self::Simpler => "in simple everyday words and short sentences, for someone who is new to this",
            Self::List => "as a short list with one point on each line",
        }
    }

    fn request(self, asked: &str, answer: &str) -> String {
        format!(
            "{asked}\n\nYou answered this:\n<<<\n{answer}\n>>>\n\nWrite the same answer again {}. Keep its facts, numbers, names and language. Add nothing new and do not mention this request.",
            self.wish()
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Device,
    Cloud,
    Lent,
}

pub fn trouble(body: &str) -> Option<(Host, &str)> {
    let starts = [(Host::Device, ENGINE_ERROR), (Host::Cloud, CLOUD_ERROR), (Host::Lent, DEVICE_ERROR)];
    starts.into_iter().find_map(|(host, start)| Some((host, body.strip_prefix(start)?.trim())))
}

struct Asked {
    wake: Wake,
    spoken: Option<Spoken>,
    attachment: Option<(String, String)>,
}

fn joined(prompt: &str, said: &[&str]) -> String {
    [&[prompt], said].concat().join("\n")
}

fn with_words(request: &mut Request, steps: &[AgentStep]) {
    let said = agent::said(steps);
    request.prompt = joined(&request.prompt, &said);
    if let Some(Past { message: ChatMsg::User { text, .. }, .. }) = request.history.last_mut() {
        *text = joined(text, &said);
    }
}

fn with_files(answer: &str, blocks: &[UiBlock]) -> String {
    let paths: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            UiBlock::Files { rows, .. } => Some(rows),
            _ => None,
        })
        .flatten()
        .map(|(path, _)| path.as_str())
        .take(5)
        .collect();
    let named = |path: &&str| {
        path.rsplit('/')
            .next()
            .is_some_and(|name| answer.contains(name))
    };
    if paths.is_empty() || paths.iter().any(named) {
        answer.to_string()
    } else {
        format!("{answer}\n\nFiles shown: {}", paths.join(", "))
    }
}

fn at_hand(state: &crate::state::OrrynState) -> usize {
    let mut room = MEMORY_ROOM;
    let fits = |one: &&crate::state::MemoryItem| {
        let size = one.text.len();
        let fits = size <= room;
        room = room.saturating_sub(size);
        fits
    };
    state.memories.iter().take_while(fits).count().max(1).min(state.memories.len())
}

pub fn remembered(state: &crate::state::OrrynState) -> (String, usize) {
    let settings = &state.settings;
    let about = if settings.use_personal { crate::personal::about::lines(&state.personal) } else { String::new() };
    let count = if settings.use_memory { at_hand(state) } else { 0 };
    let facts = state.memories[..count].iter().map(|m| m.text.as_str());
    let known: Vec<&str> = Some(about.as_str()).filter(|about| !about.is_empty()).into_iter().chain(facts).collect();
    (known.join("\n"), count)
}

pub fn recalled(state: &SharedState, question: &str) -> Vec<String> {
    let older: Vec<String> = {
        let state = state.read();
        if !state.settings.use_memory {
            return Vec::new();
        }
        state.memories[at_hand(&state)..].iter().map(|one| one.text.clone()).collect()
    };
    if older.is_empty() {
        return older;
    }
    let close = crate::meaning::shared().related(question, &older, crate::meaning::PATIENCE);
    let close = close.unwrap_or_else(|| crate::meaning::sharing_words(question, &older));
    close.into_iter().take(RECALLED).map(|at| older[at].clone()).collect()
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

    pub fn context(&self) -> Option<(u32, u32)> {
        let used = self
            .messages
            .iter()
            .rev()
            .find_map(|m| m.context)
            .map(|(used, _)| used)
            .unwrap_or(0);
        crate::llm::context()
            .map(|(_, size)| (used.min(size), size))
            .or_else(|| self.messages.iter().rev().find_map(|m| m.context))
    }

    pub fn answer(&self, id: u64, answer: Answer) {
        if let Some((_, turn)) = &self.turn {
            turn.answer(id, answer);
        }
    }

    pub fn pending(&self) -> bool {
        self.turn.is_some()
    }

    fn clear(&mut self) {
        self.attachment = None;
        self.project = None;
        self.parted = None;
        self.photos.clear();
        self.session_id = uuid::Uuid::new_v4().to_string();
        self.messages.clear();
        self.aside.clear();
        self.next_id = 1;
    }

    fn load(&mut self, session: ChatSession) {
        let newest = session.newest();
        self.attachment = None;
        self.project = None;
        self.photos.clear();
        self.session_id = session.id;
        self.parted = session.parted;
        self.aside = session.aside;
        self.messages = session.messages.into_iter().map(Message::restored).collect();
        if let Some(time) = self
            .messages
            .last()
            .filter(|m| m.user)
            .map(|m| m.time.clone())
        {
            self.messages.push(Message {
                id: newest + 1,
                body: INTERRUPTED.into(),
                time,
                ..Message::default()
            });
        }
        self.next_id = self.messages.iter().map(|m| m.id).max().unwrap_or(0).max(newest) + 1;
        self.reconnect();
    }

    fn reconnect(&mut self) {
        let Some((reply_id, turn)) = background::find(&self.session_id) else {
            return;
        };
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == reply_id) {
            message.streaming = true;
            message.interrupted = false;
            self.turn = Some((reply_id, turn));
        }
    }

    pub fn resumable(&self) -> bool {
        self.turn.is_none()
            && self
                .messages
                .last()
                .is_some_and(|m| m.interrupted && m.resumes == 0)
    }

    pub fn resume(&mut self, state: &SharedState, wake: Wake) -> bool {
        if self.pending() || !self.messages.last().is_some_and(|m| m.interrupted) {
            return false;
        }
        let Some(at) = self.messages.iter().rposition(|m| m.user) else {
            return false;
        };
        let prompt = self.messages[at].body.clone();
        if tools::parse_slash_tool(&prompt).is_some() {
            return false;
        }
        let Some(mut reply) = self.messages.pop() else {
            return false;
        };
        let history = self.history();
        if reply.body == INTERRUPTED {
            reply.body.clear();
        }
        let mut request = self.request(prompt, history, state);
        request.device_tools = false;
        request.web_tools = false;
        request.added = false;
        let cloud = reply.model_tag.as_deref().is_some_and(crate::cloud::was_cloud);
        if cloud == state.read().outside() {
            request.partial = reply.body.clone();
        }
        request.reply = reply.id;
        reply.streaming = true;
        reply.interrupted = false;
        reply.resumes = reply.resumes.saturating_add(1);
        reply.steps = settled(std::mem::take(&mut reply.steps));
        reply.steps.retain(|step| step.work() || step.kind == StepKind::Said);
        with_words(&mut request, &reply.steps);
        request.steps.clone_from(&reply.steps);
        reply.steps.push(AgentStep::running(
            StepKind::Model,
            "Continuing the reply…",
            reply.model_tag.clone(),
        ));
        self.messages.push(reply);
        self.persist(state);
        self.start(request, state, wake);
        true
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
            self.leave();
        }
    }

    pub fn leave(&mut self) {
        self.stop();
        self.clear();
    }

    pub fn add_page(&mut self, html: &str, state: &SharedState) {
        let time = chrono::Local::now().format("%H:%M").to_string();
        self.messages.push(Message {
            id: self.next_id,
            user: false,
            body: format!("```html\n{}\n```", html.trim()),
            time,
            ..Message::default()
        });
        self.next_id += 1;
        self.persist(state);
    }

    pub fn join(&mut self, state: &SharedState) {
        if self.pending() {
            return;
        }
        let latest = state.read().sessions.first().cloned();
        match latest {
            Some(session) if session.id != self.session_id => self.load(session),
            _ => {
                self.catch_up(state);
            }
        }
    }

    pub fn catch_up(&mut self, state: &SharedState) -> bool {
        if self.pending() {
            return false;
        }
        let brought = !state.read().brought.is_empty()
            && std::mem::take(&mut state.write().brought).contains(&self.session_id);
        let mine = {
            let state = state.read();
            let mine = state.sessions.iter().find(|session| session.id == self.session_id);
            mine.filter(|session| brought || session.newest() >= self.next_id).cloned()
        };
        let Some(session) = mine else {
            if brought {
                self.clear();
            }
            return brought;
        };
        let (attachment, photos) = (self.attachment.take(), std::mem::take(&mut self.photos));
        self.load(session);
        self.attachment = attachment;
        self.photos = photos;
        true
    }

    fn behind(&self, state: &SharedState) -> bool {
        let state = state.read();
        let mine = state.sessions.iter().find(|session| session.id == self.session_id);
        mine.is_some_and(|session| session.newest() >= self.next_id)
    }

    pub fn persist(&self, state: &SharedState) {
        if self.behind(state) {
            return;
        }
        let Some(first) = self.first_words(state) else {
            return;
        };
        let raw = first.replace('\n', " ");
        let title = if raw.chars().count() > 48 {
            format!("{}…", raw.chars().take(48).collect::<String>())
        } else {
            raw
        };
        let (model_id, model_name) = {
            let g = state.read();
            (g.settings.active_model.clone(), active_model_name(&g))
        };
        state.write().upsert_session(ChatSession {
            id: self.session_id.clone(),
            title,
            model_id,
            model_name,
            updated_at: chrono::Utc::now().timestamp(),
            messages: self.messages.iter().map(Message::saved).collect(),
            aside: self.aside.clone(),
            folder: self.project.clone(),
            parted: self.parted.clone(),
            ..ChatSession::default()
        });
    }

    pub fn settle_trial(&mut self, copy: &str, after: Vec<UiBlock>, state: &SharedState) {
        let same = |block: &UiBlock| matches!(block, UiBlock::Trial { name, .. } if name == copy);
        let holds = |message: &Message| message.blocks.iter().any(same);
        let at = self.messages.iter().rposition(holds).or_else(|| self.messages.iter().rposition(|message| !message.user));
        for (nth, message) in self.messages.iter_mut().enumerate() {
            let place = message.blocks.iter().position(same).unwrap_or(message.blocks.len());
            message.blocks.retain(|block| !same(block));
            if Some(nth) == at {
                message.blocks.splice(place..place, after.iter().cloned());
            }
        }
        self.persist(state);
    }

    pub fn settle_trials(&mut self, state: &SharedState) {
        self.end_trials();
        self.persist(state);
    }

    fn end_trials(&mut self) {
        for block in self.messages.iter_mut().flat_map(|message| &mut message.blocks) {
            if let UiBlock::Trial { files, over, .. } = block {
                files.clear();
                *over = true;
            }
        }
    }

    pub fn place(&self, state: &OrrynState) -> Option<String> {
        let saved = state.sessions.iter().find(|session| session.id == self.session_id);
        saved.map_or_else(|| self.project.clone(), |session| session.folder.clone())
    }

    pub fn errand(prompt: &str, paper: Option<(String, String)>, state: &SharedState, wake: Wake) -> bool {
        let mut chat = Self::default();
        chat.clear();
        chat.attachment = paper;
        chat.send(prompt, state, wake)
    }

    pub fn order(prompt: &str, call: tools::ToolCall, state: &SharedState, wake: Wake) -> bool {
        let mut chat = Self { order: Some(call), ..Self::default() };
        chat.clear();
        chat.send(prompt, state, wake)
    }

    pub fn about(prompt: &str, project: &str, state: &SharedState, wake: Wake) -> Option<String> {
        let mut chat = Self::default();
        chat.clear();
        chat.project = Some(project.to_string());
        chat.send(prompt, state, wake).then_some(chat.session_id)
    }

    pub fn lent(job: &str, loan: Option<Arc<Loan>>, state: &SharedState, wake: Wake) -> Option<Turn> {
        let mut chat = Self { lent: true, loan, ..Self::default() };
        chat.clear();
        chat.send(job, state, wake);
        chat.turn.take().map(|(_, turn)| turn)
    }

    pub fn send(&mut self, prompt: &str, state: &SharedState, wake: Wake) -> bool {
        self.ask(prompt, None, state, wake)
    }

    pub fn send_spoken(
        &mut self,
        prompt: &str,
        spoken: Spoken,
        state: &SharedState,
        wake: Wake,
    ) -> Option<u64> {
        self.ask(prompt, Some(spoken), state, wake)
            .then(|| self.turn.as_ref().map(|(id, _)| *id))
            .flatten()
    }

    pub fn note(&mut self, prompt: &str, reply: &str, state: &SharedState) {
        if self.pending() {
            return;
        }
        let time = chrono::Local::now().format("%H:%M").to_string();
        for (user, body) in [(true, prompt), (false, reply)] {
            self.messages.push(Message {
                id: self.next_id,
                user,
                body: body.to_string(),
                time: time.clone(),
                ..Message::default()
            });
            self.next_id += 1;
        }
        self.persist(state);
    }

    pub fn look(&mut self, name: String, text: String) {
        let last = self.messages.iter().rev().find_map(|message| message.screen.as_ref());
        if last.is_none_or(|(before, seen)| *before != name || !same_screen(seen, &text)) {
            self.screen = Some((name, text));
        }
    }

    pub fn look_away(&mut self) {
        self.screen = None;
        for message in &mut self.messages {
            message.screen = None;
        }
    }

    pub fn heard_only(&mut self, id: u64, heard: String, state: &SharedState) {
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == id) {
            message.heard = Some(heard);
        }
        self.persist(state);
    }

    fn ask(
        &mut self,
        prompt: &str,
        spoken: Option<Spoken>,
        state: &SharedState,
        wake: Wake,
    ) -> bool {
        let mut prompt = prompt.trim().to_string();
        if prompt.is_empty() && !self.photos.is_empty() {
            prompt = photo::question(self.photos.len()).into();
        }
        if prompt.is_empty() {
            return false;
        }
        if self.pending() {
            if self.tell(&prompt) {
                return true;
            }
            self.sync(state);
            if self.turn.as_ref().is_some_and(|(_, turn)| turn.cancelled()) {
                self.stop();
            }
            if self.pending() {
                return false;
            }
        }
        self.catch_up(state);
        if self.pending() {
            self.stop();
        }
        let time = chrono::Local::now().format("%H:%M").to_string();
        let screen = self.screen.take();
        let fresh = screen.is_some();
        if fresh {
            self.look_away();
        }
        self.messages.push(Message {
            id: self.next_id,
            user: true,
            body: prompt.clone(),
            time,
            screen,
            blocks: photo::block(std::mem::take(&mut self.photos)).into_iter().chain(std::mem::take(&mut self.changed)).collect(),
            ..Message::default()
        });
        self.next_id += 1;
        self.reply_to(prompt, spoken, fresh, Vec::new(), state, wake);
        true
    }

    fn tell(&self, words: &str) -> bool {
        let same = self.asked.as_ref().is_some_and(|asked| asked.attachment == self.attachment);
        let plain = same && self.photos.is_empty() && self.screen.is_none() && !words.starts_with('/');
        plain && self.turn.as_ref().is_some_and(|(_, turn)| turn.tell(words))
    }

    pub fn at_work(&self) -> bool {
        let Some((id, _)) = self.turn.as_ref().filter(|(_, turn)| !turn.cancelled()) else {
            return false;
        };
        let reply = self.messages.iter().find(|message| message.id == *id);
        reply.is_some_and(|reply| {
            reply.steps.iter().any(AgentStep::acts) || reasoning::answer(&reply.body).trim().is_empty()
        })
    }

    pub fn followed(&mut self) -> Option<(u64, u64)> {
        self.followed.take()
    }

    fn start(&mut self, request: Request, state: &SharedState, wake: Wake) {
        let spoken = request.spoken.clone().filter(|spoken| spoken.from.is_none());
        let spoken = spoken.map(|spoken| Spoken { facts: String::new(), ..spoken });
        self.asked = Some(Asked { wake: wake.clone(), spoken, attachment: self.attachment.clone() });
        self.turn = Some((request.reply, Turn::start(request, state.clone(), wake)));
    }

    fn reply_to(
        &mut self,
        prompt: String,
        spoken: Option<Spoken>,
        fresh: bool,
        said: Vec<AgentStep>,
        state: &SharedState,
        wake: Wake,
    ) {
        let time = chrono::Local::now().format("%H:%M").to_string();
        let history = self.history();
        let mut request = self.request(prompt, history, state);
        let changing = self.changing.take();
        if let Some((change, answer, _)) = &changing {
            reworded(&mut request, answer, *change);
        }
        with_words(&mut request, &said);
        request.steps.clone_from(&said);
        self.create = false;
        if spoken.as_ref().is_some_and(|spoken| spoken.from.is_some()) {
            request.history = request.history.pop().into_iter().collect();
            request.memory_context.clear();
            request.memory_count = 0;
            request.slash_tool = None;
            request.web = None;
            request.image = None;
            request.base = None;
            request.links.clear();
            request.device_tools = false;
            request.web_tools = false;
            request.added = false;
            request.skill = None;
            request.project = None;
            request.page = false;
        }
        request.spoken = spoken;
        if request.slash_tool.is_none() && changing.is_none() {
            request.attachment = self.attachment.clone();
        }
        request.photos = self.messages.last().map_or(0, |message| photo::shown(&message.blocks).count());
        if request.photos > 0 {
            request.web = None;
            request.image = None;
        }
        request.screen = self.messages.iter().rev().find_map(|message| message.screen.as_ref()).map(|(name, _)| (name.clone(), fresh));
        let (model_name, far) = match &self.loan {
            Some(loan) => (Some(loan.label()), true),
            None => {
                let state = state.read();
                (active_model_name(&state), state.in_cloud().is_some())
            }
        };

        let first_step = if let Some(tool) = &request.slash_tool {
            AgentStep::running(StepKind::Tool, tool.step_label(), None)
        } else if request.web.is_some() {
            AgentStep::running(StepKind::Web, "Searching the web…", request.web.clone())
        } else {
            AgentStep::running(
                StepKind::Model,
                if far { "Connecting…" } else { "Preparing local model…" },
                model_name.clone(),
            )
        };

        let reply_id = self.next_id;
        self.next_id += 1;
        self.messages.push(Message {
            id: reply_id,
            time,
            model_tag: model_name,
            streaming: true,
            resumes: u8::from(request.attachment.is_some() || request.screen.is_some()),
            steps: said.into_iter().chain([first_step]).collect(),
            blocks: changing.map(|(.., kept)| kept).unwrap_or_default(),
            ..Message::default()
        });
        self.persist(state);

        request.reply = reply_id;
        self.start(request, state, wake);
    }

    fn request(&self, prompt: String, history: Vec<Past>, state: &SharedState) -> Request {
        let (web_on, device_tools, memory_context, memory_count) = {
            let g = state.read();
            let web = g.settings.web_search && !g.shut(&self.session_id, Reach::Web);
            let (facts, count) = if self.guest || g.shut(&self.session_id, Reach::Memories) { (String::new(), 0) } else { remembered(&g) };
            (web, g.settings.use_tools && !self.guest, facts, count)
        };
        let ran = prompt.starts_with(tools::RAN);
        let web_on = web_on && !ran && !web::declined(&prompt);
        let local = tools::about_device(&prompt);
        let skill = {
            let state = state.read();
            crate::skills::called(&state.skills, &prompt)
                .filter(|(skill, _)| !self.guest && (skill.from.is_none() || state.skill_on(skill)))
                .map(|(skill, _)| skill.name.clone())
        };
        let slash_tool = tools::parse_slash_tool(&prompt).filter(|_| !(self.guest || self.lent) && skill.is_none()).or_else(|| self.order.clone());
        let wants_image = web_on && slash_tool.is_none() && !local && web::wants_image(&prompt);
        let image = wants_image.then(|| self.image_subject()).flatten();
        let links = if web_on && slash_tool.is_none() {
            reader::urls_in(&prompt)
        } else {
            Vec::new()
        };
        let do_web = (web_on
            && web::should_auto_search(&prompt)
            && !(device_tools && local)
            && slash_tool.is_none()
            && skill.is_none()
            && image.is_none()
            && links.is_empty())
            || prompt.to_ascii_lowercase().starts_with("/web ");
        let search_query = do_web.then(|| web::contextual_query(&prompt, self.previous_question()));
        let page = !ran
            && slash_tool.is_none()
            && image.is_none()
            && skill.is_none()
            && (self.create || page::wanted(&prompt) || self.shows_page() && page::edits(&prompt));
        let base = (page && !self.create && !page::wanted(&prompt))
            .then(|| self.page_shown())
            .flatten();
        let project = {
            let state = state.read();
            let place = self.place(&state).filter(|_| !self.guest);
            place.and_then(|place| state.project(&place).cloned()).filter(|project| !project.plain())
        };
        let meeting = project.as_ref().and_then(|project| project.meeting(&prompt));
        let free = meeting.is_none();
        let plan = {
            let last = self.messages.iter().rev().find(|message| !message.user && !message.steps.is_empty());
            state.read().settings.plan_first || crate::agent::first::asked(&prompt) || last.is_some_and(|last| crate::agent::first::unsettled(&last.steps))
        };
        Request {
            prompt,
            history,
            memory_context,
            memory_count,
            slash_tool,
            web: search_query.filter(|_| free),
            links,
            device_tools: device_tools && !page && free,
            web_tools: web_on && !page && free,
            page: page && free,
            base,
            ran,
            image,
            attachment: None,
            photos: 0,
            screen: None,
            session: self.session_id.clone(),
            reply: 0,
            partial: String::new(),
            steps: Vec::new(),
            spoken: None,
            added: !self.guest && !page && !ran && free,
            lent: self.lent,
            loan: self.loan.clone(),
            skill: skill.filter(|_| free),
            project,
            meeting,
            plan,
        }
    }

    fn page_shown(&self) -> Option<String> {
        const SHORT: usize = 40;
        let reply = self.messages.iter().rev().find(|m| !m.user)?;
        split(reasoning::answer(&reply.body))
            .into_iter()
            .rev()
            .find_map(|part| match part {
                Part::Page(html) => Some(html),
                _ => None,
            })
            .filter(|html| html.lines().count() > SHORT)
    }

    fn shows_page(&self) -> bool {
        self.messages
            .iter()
            .rev()
            .find(|m| !m.user)
            .is_some_and(|m| has_page(reasoning::answer(&m.body)))
    }

    pub fn repair(&mut self, error: &str, state: &SharedState, wake: Wake) -> bool {
        if self.pending() || self.messages.last().is_none_or(|m| m.user) || !self.shows_page() {
            return false;
        }
        let mut history = self.history();
        history.push(ChatMsg::user(format!("The page has this problem: {error}\nCorrect it.")).into());
        let prompt = self
            .messages
            .iter()
            .rev()
            .find(|m| m.user)
            .map(|m| m.body.clone())
            .unwrap_or_default();
        let mut request = self.request(prompt, history, state);
        request.slash_tool = None;
        request.web = None;
        request.image = None;
        request.links.clear();
        request.device_tools = false;
        request.web_tools = false;
        request.added = false;
        request.skill = None;
        request.page = true;
        request.base = self.page_shown();
        let Some(reply) = self.messages.last_mut() else {
            return false;
        };
        request.reply = reply.id;
        self.backup = Some((reply.id, std::mem::take(&mut reply.body)));
        reply.streaming = true;
        reply.steps = vec![AgentStep::running(
            StepKind::Model,
            "Fixing the page…",
            Some(error.to_string()),
        )];
        self.start(request, state, wake);
        true
    }

    fn keep_page(&mut self) {
        if let Some((id, body)) = self.backup.take()
            && let Some(message) = self.messages.iter_mut().find(|m| m.id == id)
            && !has_page(reasoning::answer(&message.body))
        {
            message.body = body;
        }
    }

    fn previous_question(&self) -> Option<&str> {
        self.messages
            .iter()
            .rev()
            .filter(|m| m.user)
            .skip(1)
            .take(4)
            .map(|m| m.body.as_str())
            .find(|body| !web::subject_terms(body).is_empty())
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
        let lines = self.messages.iter().flat_map(|m| {
            let said = agent::said(&m.steps).into_iter().map(|words| (true, words));
            said.chain([(m.user, m.body.as_str())])
        });
        transcript(lines)
    }

    fn history(&self) -> Vec<Past> {
        let newest: HashSet<&str> = self
            .messages
            .iter()
            .rev()
            .filter(|m| m.user)
            .flat_map(|m| photo::shown(&m.blocks))
            .map(|picture| picture.id.as_str())
            .take(photo::MOST)
            .collect();
        let answered_here = |at: usize| {
            let reply = self.messages[at..].iter().find(|m| !m.user);
            reply.is_some_and(|m| !m.model_tag.as_deref().is_some_and(crate::cloud::was_cloud))
        };
        let recap = self.messages.iter().rev().find_map(|m| m.recap.as_ref());
        let shortened = recap.and_then(|recap| {
            let from = self.messages.iter().position(|m| m.id == recap.until)?;
            Some((from, agent::recalled(recap)))
        });
        let (from, before) = shortened.map_or((0, None), |(from, past)| (from, Some(past)));
        let told = self.messages
            .iter()
            .enumerate()
            .skip(from)
            .filter(|(_, m)| {
                m.user
                    || !failed(&m.body)
                        && m.heard.as_ref().is_none_or(|heard| !heard.is_empty())
                        && !reasoning::answer(&m.body).trim().is_empty()
                        && ![INTERRUPTED, STOPPED].contains(&m.body.as_str())
            })
            .flat_map(|(at, m)| {
                let local = answered_here(at);
                if m.user {
                    let (kept, older): (Vec<&Picture>, Vec<&Picture>) =
                        photo::shown(&m.blocks).partition(|picture| newest.contains(picture.id.as_str()));
                    let next = self.messages.get(at + 1).filter(|next| agent::retold(next.id, &next.steps).is_empty());
                    let mut text = joined(&m.body, &next.map(|next| agent::said(&next.steps)).unwrap_or_default());
                    if !older.is_empty() {
                        text.push_str(OLD_PHOTO);
                    }
                    let photos = kept.into_iter().map(photo::for_model).collect();
                    return vec![Past { message: ChatMsg::User { text, photos }, local, screen: m.screen.clone(), id: m.id }];
                }
                let mut told = agent::retold(m.id, &m.steps);
                let said = agent::said(&m.steps);
                if !(told.is_empty() || said.is_empty()) {
                    told.push(ChatMsg::user(said.join("\n")));
                }
                told.push(ChatMsg::Assistant {
                    thought: String::new(),
                    content: match &m.heard {
                        Some(heard) => heard.clone(),
                        None => with_files(reasoning::answer(&m.body), &m.blocks),
                    },
                    tool_calls: Vec::new(),
                });
                told.into_iter().map(|message| Past { message, local, screen: None, id: m.id }).collect()
            });
        before.into_iter().chain(told).collect()
    }

    pub fn sync(&mut self, state: &SharedState) -> bool {
        let Some((reply_id, turn)) = &self.turn else {
            return false;
        };
        let progress = turn.snapshot();
        let reply_id = *reply_id;
        let stream = state.read().settings.stream_replies;
        let finished = progress.finished.is_some();
        let unheard = if turn.cancelled() { String::new() } else { progress.unheard.join("\n") };
        if let Some(message) = self.messages.iter_mut().find(|m| m.id == reply_id) {
            apply(message, progress, stream);
        }
        if finished {
            self.turn = None;
            self.keep_page();
            self.persist(state);
            if let Some(asked) = self.asked.take().filter(|_| !unheard.is_empty())
                && self.ask(&unheard, asked.spoken, state, asked.wake)
            {
                self.followed = self.turn.as_ref().map(|(next, _)| (reply_id, *next));
            }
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
            message.ask = None;
            for step in &mut message.steps {
                if step.status == StepStatus::Running {
                    step.status = StepStatus::Done;
                }
            }
            if message.body.is_empty() {
                message.body = if partial.is_empty() {
                    STOPPED.into()
                } else {
                    partial
                };
            }
        }
        self.keep_page();
    }

    pub fn regenerate(&mut self, state: &SharedState, wake: Wake) -> bool {
        self.catch_up(state);
        match self.messages.iter().rposition(|m| m.user) {
            Some(at) => self.answer_again(at, state, wake),
            None => false,
        }
    }

    pub fn change(&mut self, change: Change, state: &SharedState, wake: Wake) -> bool {
        self.catch_up(state);
        let Some(at) = self.messages.iter().rposition(|m| m.user) else {
            return false;
        };
        let Some(reply) = self.messages.get(at + 1).filter(|reply| reply.answered() && !self.pending()) else {
            return false;
        };
        let kept = reply.blocks.iter().filter(|block| matches!(block, UiBlock::Sources { .. } | UiBlock::Gallery { .. }));
        self.changing = Some((change, reasoning::answer(&reply.body).trim().to_string(), kept.cloned().collect()));
        self.answer_again(at, state, wake)
    }

    fn answer_again(&mut self, asked: usize, state: &SharedState, wake: Wake) -> bool {
        if self.pending() {
            return false;
        }
        self.create = self.shows_page();
        let before = self.messages.get(asked + 1).map(|reply| settled(reply.steps.clone())).unwrap_or_default();
        let said = before.into_iter().filter(|step| step.kind == StepKind::Said).collect();
        if self.messages[asked + 1..].iter().any(Message::answered) {
            self.put_aside(asked + 1);
        } else {
            self.messages.truncate(asked + 1);
        }
        let prompt = self.messages[asked].body.clone();
        self.reply_to(prompt, None, false, said, state, wake);
        true
    }

    pub fn edit(&mut self, id: u64, text: &str, state: &SharedState, wake: Wake) -> bool {
        let text = text.trim();
        let Some(at) = self.messages.iter().position(|m| m.user && m.id == id) else {
            return false;
        };
        if self.pending() || text.is_empty() {
            return false;
        }
        if self.messages[at].body == text {
            return self.answer_again(at, state, wake);
        }
        self.screen = self.messages[at].screen.clone();
        self.photos = photo::shown(&self.messages[at].blocks).cloned().collect();
        self.put_aside(at);
        self.send(text, state, wake)
    }

    fn before(&self, at: usize) -> u64 {
        at.checked_sub(1).map_or(0, |before| self.messages[before].id)
    }

    fn put_aside(&mut self, from: usize) {
        let mut after = self.before(from);
        for message in self.messages.drain(from..) {
            self.aside.push(Aside { after, message: message.saved() });
            after = message.id;
        }
    }

    fn versions(&self, at: usize) -> Vec<u64> {
        let (after, shown) = (self.before(at), &self.messages[at]);
        let others = self.aside.iter().filter(|aside| aside.after == after && aside.message.user == shown.user);
        let mut ids: Vec<u64> = others.map(|aside| aside.message.id).chain([shown.id]).collect();
        ids.sort_unstable();
        ids
    }

    pub fn busy_sample(&mut self) {
        self.turn = self.messages.last().map(|last| (last.id, Turn::still()));
    }

    pub fn edited_sample(&mut self) {
        let earlier = self.messages.first().map(Message::saved);
        self.aside.extend(earlier.map(|message| Aside { after: 0, message: SavedMessage { id: 0, ..message } }));
    }

    pub fn version(&self, id: u64) -> Option<(usize, usize)> {
        let at = self.messages.iter().position(|m| m.id == id)?;
        let ids = self.versions(at);
        let place = ids.iter().position(|other| *other == id)?;
        (ids.len() > 1).then_some((place + 1, ids.len()))
    }

    pub fn show_version(&mut self, id: u64, step: isize, state: &SharedState) -> bool {
        if self.pending() {
            return false;
        }
        let Some(at) = self.messages.iter().position(|m| m.id == id) else {
            return false;
        };
        let ids = self.versions(at);
        let place = ids.iter().position(|other| *other == id);
        let wanted = place.and_then(|place| place.checked_add_signed(step)).and_then(|place| ids.get(place));
        let Some(&wanted) = wanted else {
            return false;
        };
        self.put_aside(at);
        let mut next = Some(wanted);
        while let Some(id) = next
            && let Some(found) = self.aside.iter().position(|aside| aside.message.id == id)
        {
            self.messages.push(Message::restored(self.aside.remove(found).message));
            next = self.aside.iter().filter(|aside| aside.after == id).map(|aside| aside.message.id).max();
        }
        self.persist(state);
        true
    }
}

fn restore_pictures(mut blocks: Vec<UiBlock>) -> Vec<UiBlock> {
    blocks.retain_mut(|block| {
        let UiBlock::Gallery { items, .. } = block else {
            return true;
        };
        items.retain_mut(|picture| {
            read_picture(&picture.id)
                .map(|bytes| picture.bytes = bytes)
                .is_some()
        });
        !items.is_empty()
    });
    blocks
}

fn apply(message: &mut Message, progress: Progress, stream: bool) {
    if !progress.steps.is_empty() {
        message.steps = progress.steps;
    }
    if !progress.blocks.is_empty() {
        message.blocks = progress.blocks;
    }
    if progress.context.is_some() {
        message.context = progress.context;
    }
    if progress.recap.is_some() {
        message.recap = progress.recap;
    }
    message.ask = progress.ask;
    let Some(result) = progress.finished else {
        message.mark_time();
        if stream {
            message.body = progress.text;
        }
        return;
    };
    message.streaming = false;
    message.steps_open |= progress.bare && !message.worked();
    message.guarded |= progress.guarded;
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
                let cloud = message.model_tag.as_deref().is_some_and(crate::cloud::was_cloud);
                if !cloud && !progress.borrowed && stats.tokens >= LONG_ANSWER && stats.tok_per_sec < TOO_SLOW {
                    crate::nudges::cue(crate::nudges::Nudge::Cloud);
                }
            }
        }
        Some(Err(err)) => {
            let cloud = message.model_tag.as_deref().is_some_and(crate::cloud::was_cloud);
            let lead = if progress.borrowed { DEVICE_ERROR } else if cloud { CLOUD_ERROR } else { ENGINE_ERROR };
            message.body = format!("{lead} {err}");
        }
        None => {
            if !text.is_empty() {
                message.body = text;
            }
        }
    }
}

pub fn checkpoint(state: &SharedState, session: &str, id: u64, progress: Progress) {
    state.write().amend_reply(session, id, |saved| {
        let mut message = Message {
            body: saved.body.clone(),
            blocks: saved.blocks.clone(),
            steps: saved.steps.clone(),
            context: saved.context,
            recap: saved.recap.clone(),
            guarded: saved.guarded,
            model_tag: saved.model_tag.clone(),
            speed_tag: saved.speed_tag.clone(),
            ..Message::default()
        };
        let done = progress.finished.is_some();
        apply(&mut message, progress, true);
        if done {
            saved.unfinished = None;
            if message.body.is_empty() && message.blocks.is_empty() {
                message.body = STOPPED.into();
            }
        }
        saved.body = message.body;
        saved.blocks = message.blocks;
        saved.steps = message.steps;
        saved.context = message.context;
        saved.recap = message.recap;
        saved.guarded = message.guarded;
        saved.model_tag = message.model_tag;
        saved.speed_tag = message.speed_tag;
    });
}

pub fn short_model_name(label: &str) -> String {
    let name = label.split(" · ").next().unwrap_or(label);
    if crate::cloud::was_cloud(label) { crate::cloud::tagged(name) } else { name.to_string() }
}

pub fn active_model_name(state: &OrrynState) -> Option<String> {
    state
        .engine_ready
        .then(|| short_model_name(state.engine_label.trim_end_matches(" ready")))
}

pub fn transcript<'a>(messages: impl Iterator<Item = (bool, &'a str)>) -> String {
    messages
        .filter(|(_, body)| !body.trim().is_empty())
        .map(|(user, body)| {
            let (who, text) = if user {
                ("You", body)
            } else {
                ("Orryn", reasoning::answer(body))
            };
            format!("**{who}**\n\n{}", text.trim())
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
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
        assert!(chat.send("while busy", &state, Arc::new(|| {})));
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
    fn a_shortened_chat_goes_on_from_its_notes_and_keeps_them_after_a_restart() {
        let state = state();
        let mut chat = Chat::restore(&state);
        for prompt in ["first question", "second question", "third question"] {
            chat.send(prompt, &state, Arc::new(|| {}));
            finish(&mut chat, &state);
        }
        let until = chat.messages[4].id;
        chat.messages[5].recap = Some(agent::Recap { until, text: "The lease ends in May".into(), local: false });
        let told = |chat: &Chat| -> Vec<String> {
            let said = chat.history().into_iter().map(|past| past.message);
            said.filter_map(|message| if let ChatMsg::User { text, .. } = message { Some(text) } else { None }).collect()
        };
        let texts = told(&chat);
        assert!(texts[0].contains("The lease ends in May") && texts[1].starts_with("third question"), "{texts:?}");
        assert_eq!(texts.len(), 2);
        chat.persist(&state);
        assert_eq!(told(&Chat::restore(&state)), texts);
        chat.messages[4].id = 0;
        assert!(told(&chat)[0].starts_with("first question"));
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
    fn an_edited_message_keeps_every_version_and_what_followed_it() {
        let state = state();
        let mut chat = Chat::restore(&state);
        for question in ["first", "second"] {
            chat.send(question, &state, Arc::new(|| {}));
            finish(&mut chat, &state);
        }
        let bodies = |chat: &Chat| -> Vec<String> { chat.messages.iter().filter(|m| m.user).map(|m| m.body.clone()).collect() };
        let id = chat.messages[0].id;
        assert_eq!(chat.version(id), None);
        assert!(!chat.edit(id, "  ", &state, Arc::new(|| {})));
        assert!(chat.edit(id, "first, better", &state, Arc::new(|| {})));
        finish(&mut chat, &state);
        assert_eq!(bodies(&chat), ["first, better"]);

        let mut chat = Chat::restore(&state);
        let id = chat.messages[0].id;
        assert_eq!(chat.version(id), Some((2, 2)));
        assert!(!chat.show_version(id, 1, &state));
        assert!(chat.show_version(id, -1, &state));
        assert_eq!(bodies(&chat), ["first", "second"]);
        assert_eq!(chat.version(chat.messages[0].id), Some((1, 2)));

        chat.send("third", &state, Arc::new(|| {}));
        finish(&mut chat, &state);
        let mut ids: Vec<u64> = state.read().sessions[0].every_message().map(|m| m.id).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!((ids.len(), count), (8, 8));
    }

    #[test]
    fn a_new_reply_keeps_the_old_one_unless_it_failed() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.note("hi", "Hello.", &state);
        assert!(chat.regenerate(&state, Arc::new(|| {})));
        finish(&mut chat, &state);
        let reply = chat.messages[1].id;
        assert_eq!((chat.messages.len(), chat.version(reply)), (2, Some((2, 2))));
        chat.messages[1].body = format!("{ENGINE_ERROR} no memory");
        assert!(chat.regenerate(&state, Arc::new(|| {})));
        finish(&mut chat, &state);
        assert_eq!(chat.version(chat.messages[1].id), Some((2, 2)));
        assert!(chat.show_version(chat.messages[1].id, -1, &state));
        assert_eq!(chat.messages[1].body, "Hello.");
    }

    #[test]
    fn a_named_pinned_and_filed_chat_stays_so_while_it_grows() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.note("what is rust", "A language.", &state);
        let id = chat.session_id.clone();
        {
            let mut state = state.write();
            state.rename_session(&id, "  My   notes ");
            state.rename_session(&id, "   ");
            state.pin_session(&id, true);
            state.file_session(&id, Some("Work"));
        }
        chat.note("and c", "Also a language.", &state);
        for number in 0..250 {
            let mut other = Chat::default();
            other.clear();
            other.note(&format!("chat {number}"), "ok", &state);
        }
        let mut state = state.write();
        let mine = state.sessions.iter().find(|session| session.id == id).cloned().unwrap();
        assert_eq!((mine.title.as_str(), mine.pinned, mine.folder.as_deref()), ("My notes", true, Some("Work")));
        assert_eq!((mine.messages.len(), state.sessions.len()), (4, 201));
        let other = state.sessions[0].id.clone();
        state.file_session(&other, Some("work"));
        assert_eq!(state.folders(), ["Work"]);
        state.change_folder("Work", None);
        assert!(state.folders().is_empty());
    }

    #[test]
    fn after_an_interruption_the_model_remembers_only_what_was_heard() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.note("hi", "One two. Three four.", &state);
        let reply = chat.messages[1].id;
        chat.heard_only(reply, "One two.".into(), &state);
        let mut reopened = Chat::restore(&state);
        assert_eq!(reopened.messages[1].body, "One two. Three four.");
        let last = |chat: &Chat| match chat.history().pop().map(|past| past.message) {
            Some(ChatMsg::Assistant { content, .. }) => Some(content),
            _ => None,
        };
        assert_eq!(last(&reopened).as_deref(), Some("One two."));
        reopened.heard_only(reply, String::new(), &state);
        assert_eq!(last(&reopened), None);
    }

    #[test]
    fn a_reply_lost_when_the_app_closed_can_be_continued() {
        let state = state();
        let mut chat = Chat::restore(&state);
        chat.send("still waiting", &state, Arc::new(|| {}));
        finish(&mut chat, &state);
        let reply = chat.messages[1].id;
        state.write().amend_reply(&chat.session_id, reply, |saved| {
            saved.body = "half".into();
            saved.unfinished = Some(0);
        });

        let mut reopened = Chat::restore(&state);
        assert!(reopened.resumable());
        assert!(reopened.resume(&state, Arc::new(|| {})));
        finish(&mut reopened, &state);
        assert_eq!(reopened.messages.len(), 2);
        assert!(!reopened.resumable());
    }

    #[test]
    fn a_long_memory_list_keeps_the_newest_at_hand_and_brings_back_older_ones_that_fit_the_question() {
        let mut state = OrrynState::ephemeral();
        state.settings.use_memory = true;
        let fact = |text: String| crate::state::MemoryItem { id: text.clone(), text, created_at: 0 };
        state.memories = (0..60).map(|at| fact(format!("Note {at}: {}", "ordinary words ".repeat(8)))).collect();
        state.memories.push(fact("Allergic to peanuts and shellfish".into()));
        let (known, count) = remembered(&state);
        assert!(count < 60 && known.len() <= MEMORY_ROOM + count && known.starts_with("Note 0"));
        let state: SharedState = std::sync::Arc::new(parking_lot::RwLock::new(state));
        assert_eq!(recalled(&state, "Which snack is safe, are peanuts fine?")[0], "Allergic to peanuts and shellfish");
        state.write().settings.use_memory = false;
        assert!(recalled(&state, "peanuts").is_empty());
    }
}
