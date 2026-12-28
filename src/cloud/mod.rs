mod chat;
mod claude;
mod engine;
mod limits;
mod list;
mod responses;
mod signin;
mod stream;
#[cfg(test)]
mod tests;
mod turns;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::agent::Wake;
use crate::mcp::{Rule, plain};
use crate::models::{ModelId, ModelInfo};
use crate::reader::is_public;
use crate::state::{OrrynState, SharedState};

pub(crate) use engine::go_local;
pub use engine::{CloudEngine, Local};
pub use limits::{Limits, keep, left};
pub use signin::Plan;

const PREFIX: &str = "cloud:";
const TAG: &str = " · cloud";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    OpenRouter,
    ChatGpt,
    OpenAi,
    Claude,
    Gemini,
    Groq,
    Other,
    Computer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wire {
    Chat,
    Claude,
    Responses,
}

pub struct Facts {
    pub name: &'static str,
    pub about: &'static str,
    pub base: &'static str,
    pub keys: &'static str,
    pub free: &'static str,
    pub data: &'static str,
    wire: Wire,
}

impl Service {
    pub const ALL: [Self; 7] =
        [Self::OpenRouter, Self::ChatGpt, Self::OpenAi, Self::Claude, Self::Gemini, Self::Groq, Self::Other];

    pub fn facts(self) -> &'static Facts {
        match self {
            Self::OpenRouter => &Facts {
                name: "OpenRouter",
                about: "Models from many companies with one account, some of them free",
                base: "https://openrouter.ai/api/v1",
                keys: "https://openrouter.ai/settings/keys",
                free: "Models marked Free cost nothing, up to a number of messages a day",
                data: "The company behind each model has its own rules, and some may keep your messages or train on them",
                wire: Wire::Chat,
            },
            Self::ChatGpt => &Facts {
                name: "ChatGPT",
                about: "Use the ChatGPT plan you already have, without a key",
                base: "https://api.openai.com/v1",
                keys: "https://chatgpt.com/#settings/Usage",
                free: "",
                data: "The data settings of your ChatGPT account apply",
                wire: Wire::Responses,
            },
            Self::OpenAi => &Facts {
                name: "OpenAI",
                about: "Pay for what you use, with a key",
                base: "https://api.openai.com/v1",
                keys: "https://platform.openai.com/api-keys",
                free: "",
                data: "OpenAI says it does not train on messages sent with a key unless you agree, and may keep them for up to 30 days",
                wire: Wire::Responses,
            },
            Self::Claude => &Facts {
                name: "Claude",
                about: "Pay for what you use, with a key from Anthropic",
                base: "https://api.anthropic.com/v1",
                keys: "https://platform.claude.com/settings/keys",
                free: "",
                data: "Anthropic's terms for keys apply",
                wire: Wire::Claude,
            },
            Self::Gemini => &Facts {
                name: "Gemini",
                about: "Google's models, with a key from Google AI Studio",
                base: "https://generativelanguage.googleapis.com/v1beta/openai",
                keys: "https://aistudio.google.com/apikey",
                free: "Some models are free, up to a number of messages a day",
                data: "Without billing, Google uses your messages to improve its products and people may read them, except in the EEA, Switzerland and the UK",
                wire: Wire::Chat,
            },
            Self::Groq => &Facts {
                name: "Groq",
                about: "Open models with very fast answers",
                base: "https://api.groq.com/openai/v1",
                keys: "https://console.groq.com/keys",
                free: "The free plan has a daily limit for each model",
                data: "Groq says it does not keep messages, except for up to 30 days to look into errors or misuse",
                wire: Wire::Chat,
            },
            Self::Other => &Facts {
                name: "Another address",
                about: "Ollama, LM Studio or any server that speaks the OpenAI format",
                base: "",
                keys: "",
                free: "",
                data: "Whoever runs that address can read what you send",
                wire: Wire::Chat,
            },
            Self::Computer => &Facts {
                name: "Your computer",
                about: "The model on a computer of yours that runs Orryn",
                base: "",
                keys: "",
                free: "",
                data: "What you send goes straight to your own computer, encrypted",
                wire: Wire::Chat,
            },
        }
    }

    pub fn signs_in(self) -> bool {
        matches!(self, Self::OpenRouter | Self::ChatGpt)
    }

    pub fn takes_key(self) -> bool {
        !matches!(self, Self::ChatGpt | Self::Computer)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub context: u32,
    #[serde(default)]
    pub most: u32,
    #[serde(default)]
    pub sees: bool,
    #[serde(default)]
    pub tools: bool,
    #[serde(default)]
    pub free: bool,
    #[serde(default)]
    pub thinks: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub service: Service,
    pub name: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    #[serde(default)]
    pub models: Vec<Model>,
    #[serde(default)]
    pub picked: Vec<String>,
    #[serde(default)]
    pub any_rules: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tasks: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sync: bool,
}

impl Account {
    pub fn new(service: Service, base: &str, key: &str) -> Self {
        let name = match service {
            Service::Other => crate::browse::host_of(base).to_string(),
            _ => service.facts().name.to_string(),
        };
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            service,
            name,
            base: base.trim_end_matches('/').to_string(),
            key: key.to_string(),
            plan: None,
            models: Vec::new(),
            picked: Vec::new(),
            any_rules: false,
            tasks: false,
            sync: false,
        }
    }

    fn base(&self) -> &str {
        if self.base.is_empty() { self.service.facts().base } else { &self.base }
    }

    fn wire(&self) -> Wire {
        self.service.facts().wire
    }

    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.id == id)
    }

    pub fn mine(&self) -> bool {
        self.service == Service::Computer
    }

    pub fn here(&self) -> bool {
        self.mine() || self.service == Service::Other && !is_public(&self.base)
    }

    pub fn tag(&self, model: &Model) -> String {
        if self.mine() { format!("{} on {}", model.name, self.name) } else { tagged(&model.name) }
    }

    pub fn open(&self) -> bool {
        match self.service {
            Service::ChatGpt => self.plan.is_some(),
            Service::Other => true,
            _ => !self.key.is_empty(),
        }
    }
}

pub fn address(text: &str) -> Result<String, String> {
    let text = text.trim().trim_end_matches('/');
    let whole = match text {
        "" => return Err("Type the address of the server".into()),
        _ if text.contains("://") => text.to_string(),
        _ if is_public(&format!("https://{text}")) => format!("https://{text}"),
        _ => format!("http://{text}"),
    };
    let link = url::Url::parse(&whole).map_err(|_| "That is not an address".to_string())?;
    match link.scheme() {
        "https" => {}
        "http" if !is_public(&whole) => {}
        "http" => return Err("Use an https address, so nobody on the way can read your messages".into()),
        _ => return Err("The address has to start with https".into()),
    }
    if !link.username().is_empty() || link.password().is_some() || link.query().is_some() {
        return Err("Leave names, passwords and anything after a ? out of the address".into());
    }
    let whole = whole.trim_end_matches("/chat/completions").trim_end_matches('/').to_string();
    Ok(if link.path().trim_matches('/').is_empty() { format!("{whole}/v1") } else { whole })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Memories,
    Files,
    Photos,
    Device,
    Chats,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Memories, Self::Files, Self::Photos, Self::Device, Self::Chats];

    pub fn title(self) -> &'static str {
        match self {
            Self::Memories => "Memories",
            Self::Files => "Files and commands",
            Self::Photos => "Photos and screen pictures",
            Self::Device => "Apps and personal data",
            Self::Chats => "Earlier messages",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Memories => "What you saved in the memory vault",
            Self::Files => "Attached files, files it reads and what commands print",
            Self::Photos => "Pictures you attach and pictures of your screen",
            Self::Device => "Screen text, contacts, calendar, clipboard, location and MCP services",
            Self::Chats => "Parts of a chat that were answered by a model on this device",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules(BTreeMap<Kind, Rule>);

impl Rules {
    pub fn get(&self, kind: Kind) -> Rule {
        self.0.get(&kind).copied().unwrap_or_default()
    }

    pub fn set(&mut self, kind: Kind, rule: Rule) {
        self.0.insert(kind, rule);
    }
}

pub fn model_id(account: &str, model: &str) -> ModelId {
    format!("{PREFIX}{account}:{model}")
}

pub fn is_cloud(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn tagged(name: &str) -> String {
    format!("{name}{TAG}")
}

pub fn was_cloud(tag: &str) -> bool {
    tag.ends_with(TAG)
}

fn info(account: &Account, model: &Model) -> ModelInfo {
    ModelInfo {
        id: model_id(&account.id, &model.id),
        repo: String::new(),
        name: model.name.clone(),
        filename: String::new(),
        url: String::new(),
        size_bytes: None,
        size_label: account.name.clone(),
        quant: String::new(),
        params_b: None,
        downloads: 0,
        likes: 0,
        compatible: true,
        recommended: false,
        description: String::new(),
        series: String::new(),
        category: String::new(),
        author: account.name.clone(),
        tags_label: String::new(),
        sees: model.sees,
    }
}

impl OrrynState {
    pub fn cloud(&self, id: &str) -> Option<(&Account, &Model)> {
        let (account, model) = id.strip_prefix(PREFIX)?.split_once(':')?;
        let account = self.clouds.iter().find(|one| one.id == account)?;
        Some((account, account.model(model)?))
    }

    pub fn in_cloud(&self) -> Option<(&Account, &Model)> {
        self.cloud(self.settings.active_model.as_ref()?)
    }

    pub fn outside(&self) -> bool {
        self.in_cloud().is_some_and(|(account, _)| !account.mine())
    }

    pub fn computers(&self) -> impl Iterator<Item = &Account> {
        self.clouds.iter().filter(|account| account.mine())
    }

    pub fn accounts(&self) -> impl Iterator<Item = &Account> {
        self.clouds.iter().filter(|account| !account.mine())
    }

    pub fn cloud_info(&self, id: &str) -> Option<ModelInfo> {
        self.cloud(id).map(|(account, model)| info(account, model))
    }

    pub fn cloud_picks(&self) -> Vec<ModelInfo> {
        let picks = |account: &Account| {
            let models = account.picked.iter().filter_map(|id| account.model(id));
            models.map(|model| info(account, model)).collect::<Vec<_>>()
        };
        self.clouds.iter().filter(|account| account.open()).flat_map(picks).collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Busy,
    Browser(String),
    Failed(String),
}

type Phases = HashMap<String, (Phase, Arc<AtomicBool>)>;

static PHASES: LazyLock<Mutex<Phases>> = LazyLock::new(Mutex::default);
static CHANGED: AtomicBool = AtomicBool::new(false);
static WAKE: OnceLock<Wake> = OnceLock::new();

pub fn listen(wake: Wake) {
    let _ = WAKE.set(wake);
}

pub fn changed() -> bool {
    CHANGED.swap(false, Ordering::AcqRel)
}

fn told() {
    CHANGED.store(true, Ordering::Release);
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

pub fn door(service: Service) -> String {
    format!("new-{service:?}")
}

pub fn phase(id: &str) -> Phase {
    PHASES.lock().get(id).map(|(phase, _)| phase.clone()).unwrap_or_default()
}

pub fn set(id: &str, phase: Phase) {
    PHASES.lock().insert(id.to_string(), (phase, Arc::default()));
    told();
}

pub fn cancel(id: &str) {
    if let Some((_, stop)) = PHASES.lock().remove(id) {
        stop.store(true, Ordering::Relaxed);
    }
    told();
}

fn begin(id: &str) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    if let Some((_, before)) = PHASES.lock().insert(id.to_string(), (Phase::Busy, stop.clone())) {
        before.store(true, Ordering::Relaxed);
    }
    told();
    stop
}

fn turn(id: &str, stop: &Arc<AtomicBool>, phase: Phase) {
    match PHASES.lock().get_mut(id) {
        Some((now, mine)) if Arc::ptr_eq(mine, stop) => *now = phase,
        _ => return,
    }
    told();
}

fn learn(id: &str, state: &SharedState) -> Result<(), String> {
    let gone = || "This account was removed".to_string();
    let mut account = state.read().clouds.iter().find(|one| one.id == id).cloned().ok_or_else(gone)?;
    if account.mine() {
        return crate::link::guest::learn(&account, state);
    }
    signin::refresh(&mut account, state)?;
    let models = list::models(&account)?;
    if models.is_empty() {
        return Err(format!("{} offers no chat models for this account", account.name));
    }
    limits::ask(&account);
    let mut state = state.write();
    state.change_cloud(id, |account| {
        account.picked.retain(|picked| models.iter().any(|model| model.id == *picked));
        account.models = models;
    });
    state.sync_engine_label();
    Ok(())
}

fn work(id: String, job: impl FnOnce(&Arc<AtomicBool>) -> Result<(), String> + Send + 'static) {
    let stop = begin(&id);
    let _ = std::thread::Builder::new().name("orryn-cloud".into()).spawn(move || {
        let phase = job(&stop).map_or_else(Phase::Failed, |()| Phase::Idle);
        turn(&id, &stop, phase);
    });
}

pub fn refresh(id: &str, state: &SharedState) {
    let (account, shared) = (id.to_string(), state.clone());
    work(id.to_string(), move |_| learn(&account, &shared));
}

pub fn join(service: Service, base: &str, key: &str, state: &SharedState) {
    let mut account = Account::new(service, base, key);
    let shared = state.clone();
    work(door(service), move |stop| {
        account.models = list::models(&account)?;
        if account.models.is_empty() {
            return Err(format!("{} offers no chat models for this account", account.name));
        }
        limits::ask(&account);
        if !stop.load(Ordering::Relaxed) {
            shared.write().add_cloud(account);
        }
        Ok(())
    });
}

pub fn sign_in(service: Service, state: &SharedState) {
    let (id, shared) = (door(service), state.clone());
    work(id.clone(), move |stop| {
        let _awake = crate::background::stay(&format!("Signing in to {}", service.facts().name), stop);
        let show = |page: &str| {
            crate::support::visit(page);
            turn(&id, stop, Phase::Browser(page.to_string()));
        };
        let mut account = Account::new(service, "", "");
        let entered = match service {
            Service::ChatGpt => signin::chatgpt(stop, &show).map(|plan| account.plan = Some(plan)),
            _ => signin::openrouter(stop, &show).map(|key| account.key = key),
        };
        match entered {
            Err(None) => return Ok(()),
            Err(Some(problem)) => return Err(problem),
            Ok(()) => {}
        }
        if let Some(summon) = crate::ui::SUMMON.get() {
            summon();
        }
        turn(&id, stop, Phase::Busy);
        account.models = list::models(&account)?;
        limits::ask(&account);
        shared.write().add_cloud(account);
        Ok(())
    });
}

pub fn forget(id: &str, state: &SharedState) {
    cancel(id);
    let account = state.read().clouds.iter().find(|one| one.id == id).cloned();
    {
        let mut state = state.write();
        state.drop_cloud(id);
        state.sync_engine_label();
        state.save_settings();
    }
    if let Some(plan) = account.and_then(|account| account.plan) {
        let _ = std::thread::Builder::new().name("orryn-cloud".into()).spawn(move || signin::revoke(&plan));
    }
}

fn said(text: &str) -> String {
    plain(text, 240).trim_end_matches('.').to_string()
}
