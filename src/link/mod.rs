pub mod find;
pub mod guest;
pub mod host;
pub mod meet;
pub mod share;
#[cfg(test)]
mod tests;
pub mod things;
mod wire;

use std::borrow::Cow;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::{AgentStep, Wake};
use crate::llm::{ChatMsg, GenerationStats, Wish};

pub const PORT: u16 = 47_632;
pub const SERVES: bool = cfg!(not(any(target_os = "android", target_os = "ios")));
const LONGEST: usize = 40;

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
}

impl Device {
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
    tasks: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Offer {
    name: String,
    #[serde(default)]
    context: u32,
    #[serde(default)]
    sees: bool,
}

#[derive(Serialize, Deserialize)]
struct Thought<'a> {
    messages: Cow<'a, [ChatMsg]>,
    tools: Cow<'a, [Value]>,
    context: Cow<'a, str>,
    wish: Wish,
}

#[derive(Serialize, Deserialize)]
enum Asked<'a> {
    Look,
    Think(Thought<'a>),
    Work { job: Cow<'a, str> },
    Answer { id: u64, yes: bool },
    Stop,
    Index,
    Fetch(Vec<things::Key>),
    Picture(String),
    Keep(Vec<things::Change>),
    Given(Option<String>),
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
enum Told {
    Here(Here),
    Still,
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
        "android" => "Android phone",
        _ => "computer",
    }
}

fn near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => crate::reader::is_near(ip),
        IpAddr::V6(ip) => ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(crate::reader::is_near),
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
