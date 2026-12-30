pub mod find;
pub mod guest;
pub mod host;
pub mod loan;
pub mod meet;
mod parked;
pub mod share;
pub mod standby;
#[cfg(test)]
mod tests;
pub mod things;
mod wire;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::{AgentStep, Wake};
use crate::cloud::{Account, Model, Service};
use crate::llm::{ChatMsg, GenerationStats, Wish};
use crate::models::ModelInfo;
use crate::state::{OrrynState, SharedState};
use things::{Kind, Own};

pub const PORT: u16 = 47_632;
pub const SERVES: bool = cfg!(not(any(target_os = "android", target_os = "ios")));
const LONGEST: usize = 40;
const NOW: &str = "now";
const PHONE: &str = "Android phone";

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub key: String,
    pub name: String,
    pub system: String,
    pub since: i64,
    #[serde(default)]
    pub seen: i64,
    #[serde(default)]
    pub tasks: bool,
    #[serde(default)]
    pub sync: bool,
    #[serde(default = "yes")]
    pub clouds: bool,
    #[serde(default, skip_serializing_if = "Own::none")]
    pub own: Own,
}

impl Device {
    fn new(partner: &meet::Partner) -> Self {
        Self {
            id: partner.id.to_string(),
            key: coded(&partner.key),
            name: partner.name.clone(),
            system: partner.system.clone(),
            since: chrono::Utc::now().timestamp(),
            seen: 0,
            tasks: true,
            sync: false,
            clouds: true,
            own: Own::default(),
        }
    }

    pub fn shares(&self) -> BTreeSet<Kind> {
        things::shared(self.sync, self.own)
    }

    fn account(&self, base: &str) -> Account {
        let mut account = Account::new(Service::Computer, base, &self.key);
        account.id.clone_from(&self.id);
        account.name.clone_from(&self.name);
        account.system.clone_from(&self.system);
        account
    }

    fn tag(&self) -> String {
        key(&self.key).map(|key| hex(&wire::tag(&key))).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Here {
    name: String,
    system: String,
    #[serde(default)]
    model: Option<Offer>,
    #[serde(default)]
    models: Vec<Offer>,
    #[serde(default)]
    tasks: bool,
    #[serde(default)]
    personal: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Offer {
    #[serde(default)]
    id: String,
    name: String,
    #[serde(default)]
    context: u32,
    #[serde(default)]
    sees: bool,
    #[serde(default = "yes")]
    tools: bool,
    #[serde(default)]
    thinks: bool,
    #[serde(default)]
    free: bool,
    #[serde(default)]
    via: String,
}

impl Offer {
    fn own(model: &ModelInfo, context: u32) -> Self {
        Self {
            id: model.id.clone(),
            name: crate::chat::short_model_name(&model.name),
            context,
            sees: crate::models::sight::here(&model.repo).is_some(),
            tools: true,
            thinks: false,
            free: false,
            via: String::new(),
        }
    }

    fn relayed(account: &Account, model: &Model) -> Self {
        Self {
            id: crate::cloud::model_id(&account.id, &model.id),
            name: model.name.clone(),
            context: model.context,
            sees: model.sees,
            tools: model.tools,
            thinks: model.thinks,
            free: model.free,
            via: match account.here(model) {
                true => String::new(),
                false if account.mine() => model.via.clone(),
                false => account.name.clone(),
            },
        }
    }
}

impl From<Offer> for Model {
    fn from(offer: Offer) -> Self {
        Self {
            id: if offer.id.is_empty() { NOW.into() } else { offer.id },
            name: tidy(&offer.name),
            context: offer.context,
            sees: offer.sees,
            tools: offer.tools,
            thinks: offer.thinks,
            free: offer.free,
            via: tidy(&offer.via),
            ..Self::default()
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Thought<'a> {
    messages: Cow<'a, [ChatMsg]>,
    tools: Cow<'a, [Value]>,
    context: Cow<'a, str>,
    wish: Wish,
    #[serde(default)]
    model: Cow<'a, str>,
}

#[derive(Serialize, Deserialize)]
enum Asked<'a> {
    Look,
    Wait(Here),
    Think(Thought<'a>),
    Work {
        job: Cow<'a, str>,
        #[serde(default)]
        loaned: Option<Loaned>,
    },
    Told(u64, Told<'a>),
    Answer { id: u64, yes: bool },
    Stop,
    Index,
    Own,
    Fetch(Vec<things::Key>),
    Picture(String),
    Keep(Vec<things::Change>),
    Given(Option<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Loaned {
    chat: String,
    model: Offer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub id: u64,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize)]
enum Told<'a> {
    Here(Here),
    Still,
    Think(u64, Thought<'a>),
    Enough(u64),
    Piece(String),
    Thought { stats: GenerationStats, used: u32, size: u32 },
    Steps(Vec<AgentStep>),
    Ask(Question),
    Settled,
    Done(String),
    Refused(String),
    Index(things::Index),
    Things(Vec<Option<things::Found>>),
    Picture(Option<String>),
    Want(String),
    Kept(Vec<Option<String>>),
}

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

fn coded(key: &wire::Key) -> String {
    STANDARD.encode(key)
}

fn key(text: &str) -> Option<wire::Key> {
    STANDARD.decode(text).ok()?.try_into().ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn tidy(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).take(LONGEST).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn name() -> String {
    let own = tidy(&crate::device::own_name());
    if own.is_empty() { format!("My {}", system()) } else { own }
}

pub fn system() -> &'static str {
    match std::env::consts::OS {
        "macos" => "Mac",
        "windows" => "Windows computer",
        "android" => PHONE,
        _ => "computer",
    }
}

pub fn is_phone(system: &str) -> bool {
    system == PHONE
}

fn near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => crate::reader::is_near(ip),
        IpAddr::V6(ip) => ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(crate::reader::is_near),
    }
}

pub fn sync(state: &SharedState) -> Result<(), String> {
    if state.read().settings.share {
        state.write().welcome_back();
    } else {
        parked::clear();
    }
    let served = host::sync(state);
    standby::sync(state);
    served
}

pub fn near_now(account: &Account) -> bool {
    if account.base.is_empty() { parked::has(&account.key) } else { standby::heard(&account.id) }
}

pub fn part(id: &str, state: &SharedState) {
    let secrets: Vec<String> = {
        let state = state.read();
        let devices = state.devices.iter().filter(|device| device.id == id).map(|device| device.key.clone());
        devices.chain(state.computers().filter(|account| account.id == id).map(|account| account.key.clone())).collect()
    };
    crate::cloud::forget(id, state);
    state.write().drop_device(id);
    secrets.iter().for_each(|key| parked::drop_all(key));
    standby::sync(state);
}

fn learnt(id: &str, here: Here, state: &SharedState) {
    let Here { name, system, model, models, tasks, personal } = here;
    let offers = if models.is_empty() { model.into_iter().collect() } else { models };
    let models: Vec<Model> = offers.into_iter().map(Model::from).collect();
    standby::note(id);
    let mut state = state.write();
    state.change_cloud(id, |account| {
        account.name = tidy(&name);
        account.system = tidy(&system);
        account.tasks = tasks;
        account.personal = personal;
        account.models = models;
    });
    state.follow_offer(id);
    state.sync_engine_label();
    drop(state);
    told();
}

pub struct Friend {
    pub id: String,
    pub name: String,
    pub system: String,
    pub device: Option<Device>,
    pub account: Option<Account>,
}

impl Friend {
    pub fn phone(&self) -> bool {
        is_phone(&self.system)
    }

    pub fn near(&self) -> bool {
        self.account.as_ref().is_some_and(near_now)
    }

    pub fn old(&self) -> bool {
        self.account.is_none() || standby::standing(&self.id) == Some(standby::Standing::Old)
    }
}

impl OrrynState {
    pub fn friends(&self) -> Vec<Friend> {
        let accounts = self.computers().map(|account| Friend {
            id: account.id.clone(),
            name: account.name.clone(),
            system: account.system.clone(),
            device: self.devices.iter().find(|device| device.id == account.id).cloned(),
            account: Some(account.clone()),
        });
        let lone = self.devices.iter().filter(|device| !self.computers().any(|account| account.id == device.id));
        let lone = lone.map(|device| Friend {
            id: device.id.clone(),
            name: device.name.clone(),
            system: device.system.clone(),
            device: Some(device.clone()),
            account: None,
        });
        accounts.chain(lone).collect()
    }

    fn befriend(&mut self, partner: &meet::Partner, base: &str) -> String {
        let device = Device::new(partner);
        let account = device.account(base);
        self.add_device(device);
        if !self.settings.share {
            self.settings.share = true;
            self.save_settings();
        }
        self.add_cloud(account)
    }

    fn welcome_back(&mut self) {
        let new = |account: &&Account| !self.devices.iter().any(|device| device.id == account.id);
        let new: Vec<Device> = self
            .computers()
            .filter(|account| !account.base.is_empty())
            .filter(new)
            .map(|account| Device {
                id: account.id.clone(),
                key: account.key.clone(),
                name: account.name.clone(),
                system: account.system.clone(),
                since: chrono::Utc::now().timestamp(),
                seen: 0,
                tasks: true,
                sync: false,
                clouds: true,
                own: Own::default(),
            })
            .collect();
        new.into_iter().for_each(|device| self.add_device(device));
    }

    fn know(&mut self, device: &Device) {
        if self.computers().any(|account| account.id == device.id && (account.key == device.key || !account.base.is_empty())) {
            return;
        }
        self.add_cloud(device.account(""));
    }

    fn follow_offer(&mut self, id: &str) {
        let old = crate::cloud::model_id(id, NOW);
        if self.settings.active_model.as_ref() != Some(&old) || self.cloud(&old).is_some() {
            return;
        }
        let first = self.computers().find(|account| account.id == id).and_then(|account| account.models.first());
        if let Some(model) = first.map(|model| crate::cloud::model_id(id, &model.id)) {
            self.settings.active_model = Some(model);
            self.save_settings();
        }
    }
}

pub fn own_address() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}
