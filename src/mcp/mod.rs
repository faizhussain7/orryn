pub mod add;
mod http;
pub mod shares;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod local;
pub mod signin;
#[cfg(test)]
mod tests;
pub mod view;
mod wire;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, mpsc};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::Wake;
use crate::skills::served::Served;
use crate::state::SharedState;
use shares::Share;
use signin::{Client, Pass};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use local::{find as find_program, folders as program_folders};
pub use wire::plain;

pub const LOCAL: bool = cfg!(any(target_os = "macos", target_os = "windows", target_os = "linux"));
pub const TYPED_PORT: u16 = 47_821;

const MOST_SKILLS: usize = 64;
const MOST_TOOLS: usize = 250;
const MOST_PAGES: usize = 25;
const IDLE: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    Allow,
    #[default]
    Ask,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    Link {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    Local {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub reads: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_for_model: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_for_pages: bool,
}

impl Tool {
    pub fn shown(&self) -> String {
        if self.title.is_empty() { add::capital(&self.name.replace(['_', '-', '.', '/'], " ")) } else { self.title.clone() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub way: Way,
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub rules: BTreeMap<String, Rule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<Served>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<Share>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trusted: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<Client>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<Pass>,
}

impl Server {
    pub fn new(name: &str, way: Way) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: plain(name, 40),
            way,
            on: true,
            tools: Vec::new(),
            rules: BTreeMap::new(),
            skills: Vec::new(),
            shares: Vec::new(),
            trusted: BTreeMap::new(),
            client: None,
            pass: None,
        }
    }

    pub fn remake(&mut self, given: Server) {
        let same = match (&self.way, &given.way) {
            (Way::Link { url, headers }, Way::Link { url: new, headers: given }) => {
                if headers.get(add::KEY) != given.get(add::KEY) {
                    self.pass = None;
                }
                url == new
            }
            (one, other) => one == other,
        };
        if same {
            self.name = given.name;
            self.way = given.way;
        } else {
            *self = Self { id: std::mem::take(&mut self.id), ..given };
        }
    }

    pub fn place(&self) -> String {
        match &self.way {
            Way::Link { url, .. } => crate::browse::host_of(url).to_string(),
            Way::Local { command, args, .. } => {
                std::iter::once(command).chain(args).cloned().collect::<Vec<_>>().join(" ")
            }
        }
    }

    pub fn rule(&self, tool: &str) -> Rule {
        self.rules.get(tool).copied().unwrap_or_default()
    }

    pub fn set_rule(&mut self, tool: &str, rule: Rule) {
        self.rules.insert(tool.to_string(), rule);
    }

    pub fn learn(&mut self, tools: Vec<Tool>) {
        for tool in tools.iter().filter(|tool| !self.tools.contains(tool)) {
            if self.rules.get(&tool.name) == Some(&Rule::Allow) {
                self.rules.remove(&tool.name);
            }
        }
        self.tools = tools;
    }

    pub fn trusts(&self, skill: &Served) -> bool {
        self.trusted.get(&skill.uri).is_some_and(|mark| *mark == skill.mark())
    }

    pub fn trust(&mut self, skill: &Served, on: bool) {
        if on {
            self.trusted.insert(skill.uri.clone(), skill.mark());
        } else {
            self.trusted.remove(&skill.uri);
        }
    }

    pub fn without_secrets(&self) -> Self {
        let mut bare = self.clone();
        bare.client = None;
        bare.pass = None;
        bare.on &= matches!(bare.way, Way::Link { .. });
        match &mut bare.way {
            Way::Link { headers, .. } => headers.clear(),
            Way::Local { env, .. } => {
                env.values_mut().for_each(String::clear);
                bare.tools.clear();
                bare.skills.clear();
                bare.shares.clear();
            }
        }
        bare
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Challenge {
    pub metadata: Option<String>,
    pub scope: Option<String>,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    SignIn(Challenge),
    Client(String),
    Key,
    Rpc { code: i64, message: String, data: Value },
    Http(u16),
    Said(String),
    Offline(String),
    Gone,
    Stopped,
}

impl Fault {
    fn words(&self) -> String {
        match self {
            Self::SignIn(_) => "Sign in first".into(),
            Self::Client(_) => "This service needs a client ID".into(),
            Self::Key => "This service needs a key".into(),
            Self::Rpc { message, .. } => message.clone(),
            Self::Http(code) => format!("The service refused the request (HTTP {code})"),
            Self::Said(words) | Self::Offline(words) => words.clone(),
            Self::Gone => "The connection to the service was lost".into(),
            Self::Stopped => "Stopped".into(),
        }
    }

    fn phase(self) -> Phase {
        match self {
            Self::SignIn(_) => Phase::SignIn,
            Self::Client(issuer) => Phase::Client(issuer),
            Self::Key => Phase::Key,
            Self::Stopped => Phase::Idle,
            fault => Phase::Failed(fault.words()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Busy,
    Browser(String),
    SignIn,
    Client(String),
    Key,
    Failed(String),
    Ready,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    pub ok: bool,
    pub text: String,
    pub pictures: Vec<Vec<u8>>,
}

trait Link: Send + Sync {
    fn ask(&self, method: &str, params: Value, extra: &[(String, String)], stop: &AtomicBool) -> Result<Value, Fault>;
    fn mirrors(&self) -> bool;
    fn can(&self) -> wire::Can;
}

struct Line {
    link: Arc<dyn Link>,
    used: Instant,
}

type Phases = HashMap<String, (Phase, Arc<AtomicBool>)>;

static LINES: LazyLock<Mutex<HashMap<String, Line>>> = LazyLock::new(Mutex::default);
static PHASES: LazyLock<Mutex<Phases>> = LazyLock::new(Mutex::default);
static CHANGED: AtomicBool = AtomicBool::new(false);
static WAKE: OnceLock<Wake> = OnceLock::new();
static RENEWING: Mutex<()> = Mutex::new(());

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

pub fn phase(id: &str) -> Phase {
    PHASES.lock().get(id).map(|(phase, _)| phase.clone()).unwrap_or_default()
}

pub fn set(id: &str, phase: Phase) {
    PHASES.lock().insert(id.to_string(), (phase, Arc::default()));
    told();
}

fn set_phase(id: &str, stop: &Arc<AtomicBool>, phase: Phase) {
    {
        let mut phases = PHASES.lock();
        match phases.get_mut(id) {
            Some((now, mine)) if Arc::ptr_eq(mine, stop) => *now = phase,
            _ => return,
        }
    }
    told();
}

pub fn cancel(id: &str) {
    if let Some((phase, stop)) = PHASES.lock().get_mut(id) {
        stop.store(true, Ordering::Relaxed);
        *phase = Phase::Idle;
    }
    told();
}

pub fn close(id: &str) {
    cancel(id);
    view::forget(id);
    LINES.lock().remove(id);
}

fn open(server: &Server, stop: &AtomicBool) -> Result<Arc<dyn Link>, Fault> {
    match &server.way {
        Way::Link { url, headers } => {
            let pass = server.pass.as_ref().map(|pass| pass.access.clone());
            Ok(Arc::new(http::Http::open(url, headers, pass, stop)?))
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Way::Local { command, args, env } => Ok(Arc::new(local::Local::open(command, args, env, stop)?)),
        #[cfg(any(target_os = "android", target_os = "ios"))]
        Way::Local { .. } => Err(Fault::Said("This service is a program, so it runs only on a computer".into())),
    }
}

fn linked(server: &Server, stop: &AtomicBool) -> Result<Arc<dyn Link>, Fault> {
    if let Some(line) = LINES.lock().get_mut(&server.id) {
        line.used = Instant::now();
        return Ok(line.link.clone());
    }
    let link = open(server, stop)?;
    LINES.lock().insert(server.id.clone(), Line { link: link.clone(), used: Instant::now() });
    if matches!(server.way, Way::Local { .. }) {
        rest_when_idle(server.id.clone());
    }
    Ok(link)
}

fn rest_when_idle(id: String) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(IDLE / 10);
            let mut lines = LINES.lock();
            match lines.get(&id) {
                Some(line) if line.used.elapsed() < IDLE || Arc::strong_count(&line.link) > 1 => {}
                Some(_) => {
                    let line = lines.remove(&id);
                    drop(lines);
                    drop(line);
                    return;
                }
                None => return,
            }
        }
    });
}

fn renew(server: &Server, state: &SharedState) -> Result<(), Fault> {
    let _one = RENEWING.lock();
    let now = state.read().server(&server.id).cloned();
    let (Some(client), Some(pass)) = (now.as_ref().and_then(|now| now.client.as_ref()), now.as_ref().and_then(|now| now.pass.as_ref())) else {
        return Err(Fault::SignIn(Challenge::default()));
    };
    if server.pass.as_ref().is_some_and(|used| used.access != pass.access) {
        return Ok(());
    }
    let fresh = signin::renewed(client, pass)?;
    state.write().change_server(&server.id, |server| server.pass = Some(fresh));
    Ok(())
}

fn through<T>(
    id: &str,
    state: &SharedState,
    stop: &AtomicBool,
    work: impl Fn(&dyn Link, &Server) -> Result<T, Fault>,
) -> Result<T, Fault> {
    let find = || state.read().server(id).cloned().ok_or(Fault::Said("This service was removed".into()));
    let mut server = find()?;
    if server.pass.as_ref().is_some_and(Pass::old) {
        LINES.lock().remove(id);
        let _ = renew(&server, state);
        server = find()?;
    }
    let (mut reopened, mut renewed) = (false, false);
    loop {
        let outcome = linked(&server, stop).and_then(|link| work(&*link, &server));
        match outcome {
            Err(Fault::Gone) if !reopened => {
                reopened = true;
                LINES.lock().remove(id);
            }
            Err(Fault::SignIn(challenge)) => {
                LINES.lock().remove(id);
                if renewed || !challenge.error.is_empty() && challenge.error != "invalid_token" {
                    return Err(Fault::SignIn(challenge));
                }
                renewed = true;
                match renew(&server, state) {
                    Ok(()) => server = find()?,
                    Err(Fault::Offline(words)) => return Err(Fault::Offline(words)),
                    Err(_) => return Err(Fault::SignIn(challenge)),
                }
            }
            outcome => return outcome,
        }
    }
}

fn pages(link: &dyn Link, method: &str, stop: &AtomicBool, mut more: impl FnMut(&Value) -> bool) -> Result<(), Fault> {
    let mut params = json!({});
    for _ in 0..MOST_PAGES {
        let page = link.ask(method, params, &[], stop)?;
        let wanted = more(&page);
        match page["nextCursor"].as_str().filter(|_| wanted) {
            Some(cursor) => params = json!({ "cursor": cursor }),
            None => break,
        }
    }
    Ok(())
}

fn listed(link: &dyn Link, stop: &AtomicBool) -> Result<Vec<Tool>, Fault> {
    let mut tools: Vec<Tool> = Vec::new();
    let outcome = pages(link, "tools/list", stop, |page| {
        for tool in wire::tools(page, link.mirrors()) {
            if tools.len() < MOST_TOOLS && !tools.iter().any(|known| known.name == tool.name) {
                tools.push(tool);
            }
        }
        tools.len() < MOST_TOOLS
    });
    match outcome {
        Err(Fault::Rpc { code: wire::NO_METHOD, .. }) if link.can().prompts || link.can().files => {}
        outcome => outcome?,
    }
    Ok(tools)
}

fn taught(link: &dyn Link, stop: &AtomicBool) -> Option<Vec<Served>> {
    let mut skills: Vec<Served> = Vec::new();
    if !link.can().skills {
        return Some(skills);
    }
    let outcome = pages(link, "skills/list", stop, |page| {
        for skill in page["skills"].as_array().into_iter().flatten().filter_map(Served::of) {
            if skills.len() < MOST_SKILLS && !skills.iter().any(|known| known.uri == skill.uri) {
                skills.push(skill);
            }
        }
        skills.len() < MOST_SKILLS
    });
    outcome.ok().map(|()| skills)
}

pub fn ask(id: &str, method: &str, params: Value, state: &SharedState) -> Result<Value, String> {
    let stop = AtomicBool::new(false);
    through(id, state, &stop, |link, _| link.ask(method, params.clone(), &[], &stop)).map_err(|fault| fault.words())
}

pub fn connect(id: &str, state: &SharedState, asked: bool) {
    let stop = Arc::new(AtomicBool::new(false));
    if let Some((_, before)) = PHASES.lock().insert(id.to_string(), (Phase::Busy, stop.clone())) {
        before.store(true, Ordering::Relaxed);
    }
    LINES.lock().remove(id);
    told();
    let (id, state) = (id.to_string(), state.clone());
    let _ = std::thread::Builder::new().name("orryn-mcp".into()).spawn(move || {
        let phase = join(&id, &state, &stop, asked);
        set_phase(&id, &stop, phase);
    });
}

fn join(id: &str, state: &SharedState, stop: &Arc<AtomicBool>, asked: bool) -> Phase {
    let mut entered = false;
    loop {
        match through(id, state, stop, |link, _| Ok((listed(link, stop)?, taught(link, stop), shares::listed(link, stop)))) {
            Ok((tools, skills, shares)) => {
                state.write().change_server(id, |server| {
                    server.learn(tools);
                    if let Some(skills) = skills {
                        server.skills = skills;
                    }
                    if let Some(shares) = shares {
                        server.shares = shares;
                    }
                });
                return Phase::Ready;
            }
            Err(Fault::SignIn(challenge)) if asked && !entered => {
                entered = true;
                if let Err(fault) = enter(id, &challenge, state, stop) {
                    return fault.phase();
                }
                set_phase(id, stop, Phase::Busy);
            }
            Err(fault) => return fault.phase(),
        }
    }
}

fn enter(id: &str, challenge: &Challenge, state: &SharedState, stop: &Arc<AtomicBool>) -> Result<(), Fault> {
    let server = state.read().server(id).cloned().ok_or(Fault::Stopped)?;
    let link = signin::link_of(&server).ok_or(Fault::Key)?;
    let door = signin::door(link, challenge).ok_or(Fault::Key)?;
    let _awake = crate::background::stay(&format!("Signing in to {}", server.name), "Finish in your browser", "Sign in", stop);
    let (client, pass) = door.enter(&server, stop, &|page| {
        crate::support::visit(page);
        set_phase(id, stop, Phase::Browser(page.to_string()));
    })?;
    state.write().change_server(id, |server| {
        server.client = Some(client);
        server.pass = Some(pass);
    });
    if let Some(summon) = crate::ui::SUMMON.get() {
        summon();
    }
    Ok(())
}

pub fn greet(state: &SharedState) {
    let unknown = |server: &&Server| {
        server.on && server.pass.is_none() && matches!(server.way, Way::Link { .. }) && phase(&server.id) == Phase::Idle
    };
    let ids: Vec<String> = state.read().servers.iter().filter(unknown).map(|server| server.id.clone()).collect();
    ids.iter().for_each(|id| connect(id, state, false));
}

pub fn sign_out(id: &str, state: &SharedState) {
    close(id);
    state.write().change_server(id, |server| {
        server.pass = None;
        if server.client.as_ref().is_some_and(|client| !client.typed) {
            server.client = None;
        }
    });
    set(id, Phase::SignIn);
}

pub fn forget(id: &str, state: &SharedState) {
    close(id);
    PHASES.lock().remove(id);
    state.write().drop_server(id);
}

pub fn answer(result: &Value) -> Result<Answer, String> {
    wire::answer(result).map_err(|fault| fault.words())
}

pub fn call(id: &str, tool: &str, args: &Value, state: &SharedState, stop: &AtomicBool) -> Result<Value, String> {
    let gone = Arc::new(AtomicBool::new(false));
    let (send, read) = mpsc::channel();
    {
        let (id, tool, args, state, gone) = (id.to_string(), tool.to_string(), args.clone(), state.clone(), gone.clone());
        std::thread::spawn(move || {
            let outcome = through(&id, &state, &gone, |link, server| {
                let known = server.tools.iter().find(|known| known.name == tool);
                let extra = known.map(|known| wire::mirrored(&known.input, &args)).unwrap_or_default();
                link.ask("tools/call", json!({ "name": tool, "arguments": args }), &extra, &gone)
            });
            let _ = send.send(outcome);
        });
    }
    let outcome = loop {
        match read.recv_timeout(Duration::from_millis(150)) {
            Ok(outcome) => break outcome,
            Err(mpsc::RecvTimeoutError::Timeout) if !stop.load(Ordering::Relaxed) => {}
            Err(_) => {
                gone.store(true, Ordering::Relaxed);
                break Err(Fault::Stopped);
            }
        }
    };
    outcome.map_err(|fault| {
        let name = state.read().server(id).map(|server| server.name.clone()).unwrap_or_default();
        match &fault {
            Fault::SignIn(_) => {
                set(id, Phase::SignIn);
                format!("{name} needs you to sign in again. Open Settings, then MCP")
            }
            fault => fault.words(),
        }
    })
}
