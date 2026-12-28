use std::net::SocketAddr;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroize;

use super::find::{self, Found};
use super::wire::{Key, Line, Trouble, digest, random};
use super::{Device, coded, name, system, tidy, told};
use crate::state::SharedState;

const OPEN: Duration = Duration::from_secs(300);
const LOOK: Duration = Duration::from_secs(20);
const DECIDE: Duration = Duration::from_secs(120);
const WAIT: Duration = Duration::from_secs(10);
const TRIES: u32 = 5;
const LOST: &str = "The connection broke. Try again";
const NOT_SAME: &str = "Not connected, because the numbers were not confirmed on both devices";

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Open,
    Looking {
        found: Vec<Found>,
        over: bool,
    },
    Calling(String),
    Compare {
        name: String,
        code: String,
        sure: bool,
    },
    Failed(String),
    Met(String),
}

#[derive(Default)]
struct Meeting {
    stage: Stage,
    until: Option<Instant>,
    tries: u32,
    sure: Option<bool>,
}

#[derive(Default)]
pub(super) struct Table {
    now: Mutex<Meeting>,
    said: Condvar,
    turn: AtomicU64,
}

static HERE: LazyLock<Table> = LazyLock::new(Table::default);
static BUSY: AtomicBool = AtomicBool::new(false);

struct Talking;

impl Talking {
    fn start() -> Option<Self> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self)
    }
}

impl Drop for Talking {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Serialize, Deserialize)]
struct Hello {
    id: Uuid,
    name: String,
    system: String,
    seal: [u8; 32],
}

#[derive(Serialize, Deserialize)]
struct Open {
    id: Uuid,
    name: String,
    system: String,
    mine: [u8; 32],
}

#[derive(Serialize, Deserialize)]
enum Word {
    Shown([u8; 32]),
    Yes,
    No,
    Key(String),
    Kept,
}

pub(super) struct Partner {
    pub id: Uuid,
    pub name: String,
    pub system: String,
    pub key: Key,
}

impl Drop for Partner {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

pub fn look() {
    let turn = HERE.next_turn();
    HERE.turn_to(Stage::Looking { found: Vec::new(), over: false });
    let _ = std::thread::Builder::new().name("orryn-find".into()).spawn(move || {
        let current = || HERE.turn() == turn;
        let change = |change: &dyn Fn(&mut Vec<Found>, &mut bool)| {
            if let Stage::Looking { found, over } = &mut HERE.now.lock().stage
                && current()
            {
                change(found, over);
            }
            told();
        };
        find::open(LOOK, |one| {
            change(&|found, _| {
                if !found.iter().any(|known| known.at == one.at) {
                    found.push(one.clone());
                }
            });
            current()
        });
        change(&|_, over| *over = true);
    });
}

fn code(hash: &[u8; 32], guest: &[u8; 32], host: &[u8; 32]) -> String {
    let all = digest(&[b"orryn code", hash, guest, host]);
    let number = u64::from_be_bytes(std::array::from_fn(|at| all[at])) % 1_000_000;
    format!("{:03} {:03}", number / 1_000, number % 1_000)
}

fn seal(hash: &[u8; 32], mine: &[u8; 32]) -> [u8; 32] {
    digest(&[b"orryn seal", mine, hash])
}

fn next<T: serde::de::DeserializeOwned>(line: &Line) -> Result<T, String> {
    line.hear::<T>(WAIT).ok().flatten().ok_or_else(|| LOST.to_string())
}

fn send(line: &Line, words: &impl Serialize) -> Result<(), String> {
    line.say(words).map_err(|_| LOST.to_string())
}

impl Table {
    pub fn turn(&self) -> u64 {
        self.turn.load(Ordering::Acquire)
    }

    fn next_turn(&self) -> u64 {
        self.turn.fetch_add(1, Ordering::AcqRel) + 1
    }

    fn turn_to(&self, stage: Stage) {
        self.now.lock().stage = stage;
        told();
    }

    fn turn_if(&self, turn: u64, stage: Stage) -> bool {
        let current = self.turn() == turn;
        if current {
            self.turn_to(stage);
        }
        current
    }

    pub fn stage(&self) -> Stage {
        let mut now = self.now.lock();
        if now.stage == Stage::Open && now.until.is_none_or(|until| until <= Instant::now()) {
            *now = Meeting::default();
        }
        now.stage.clone()
    }

    pub fn left(&self) -> Option<Duration> {
        let until = self.now.lock().until?;
        until.checked_duration_since(Instant::now())
    }

    pub fn open(&self) {
        self.next_turn();
        *self.now.lock() = Meeting { stage: Stage::Open, until: Some(Instant::now() + OPEN), ..Meeting::default() };
        told();
    }

    pub fn is_open(&self) -> bool {
        let now = self.now.lock();
        now.stage == Stage::Open && now.tries < TRIES && now.until.is_some_and(|until| until > Instant::now())
    }

    pub fn close(&self) {
        self.next_turn();
        *self.now.lock() = Meeting { sure: Some(false), ..Meeting::default() };
        self.said.notify_all();
        told();
    }

    pub fn say(&self, yes: bool) {
        {
            let mut now = self.now.lock();
            now.sure = Some(yes);
            if let Stage::Compare { sure, .. } = &mut now.stage {
                *sure = yes;
            }
        }
        self.said.notify_all();
        told();
    }

    fn compare(&self, name: &str, code: String, turn: u64) -> Result<(), String> {
        self.now.lock().sure = None;
        let shown = self.turn_if(turn, Stage::Compare { name: name.to_string(), code, sure: false });
        if shown { Ok(()) } else { Err(String::new()) }
    }

    fn both_agree(&self, line: &Line, turn: u64) -> Result<(), String> {
        let start = Instant::now();
        let (mut mine, mut theirs) = (false, false);
        while !(mine && theirs) {
            if start.elapsed() > DECIDE {
                let _ = line.say(&Word::No);
                return Err("Nobody confirmed the numbers in time. Try again".into());
            }
            if !mine {
                let mut now = self.now.lock();
                if now.sure.is_none() && self.turn() == turn {
                    self.said.wait_for(&mut now, Duration::from_millis(120));
                }
                let said = now.sure.filter(|_| self.turn() == turn);
                let gone = self.turn() != turn;
                drop(now);
                match said {
                    _ if gone => {
                        let _ = line.say(&Word::No);
                        return Err(String::new());
                    }
                    Some(true) => {
                        mine = true;
                        send(line, &Word::Yes)?;
                    }
                    Some(false) => {
                        let _ = line.say(&Word::No);
                        return Err(NOT_SAME.into());
                    }
                    None => {}
                }
            }
            let wait = if mine { Duration::from_millis(300) } else { Duration::from_millis(20) };
            match line.hear::<Word>(wait) {
                Ok(None) => {}
                Ok(Some(Word::Yes)) => theirs = true,
                Ok(Some(_)) => return Err(NOT_SAME.into()),
                Err(_) => return Err(LOST.into()),
            }
        }
        Ok(())
    }

    pub fn as_guest(&self, line: &Line, own: Uuid, turn: u64) -> Result<Partner, String> {
        let mine = random::<32>()?;
        send(line, &Hello { id: own, name: name(), system: system().into(), seal: seal(&line.hash, &mine) })?;
        let open: Open = next(line)?;
        send(line, &Word::Shown(mine))?;
        let (name, system) = (tidy(&open.name), tidy(&open.system));
        self.compare(&name, code(&line.hash, &mine, &open.mine), turn)?;
        self.both_agree(line, turn)?;
        let Word::Key(text) = next(line)? else {
            return Err(LOST.into());
        };
        let key = super::key(&text).ok_or(LOST)?;
        send(line, &Word::Kept)?;
        Ok(Partner { id: open.id, name, system, key })
    }

    pub fn as_host(&self, line: &Line, own: Uuid, turn: u64) -> Result<Partner, String> {
        let hello: Hello = next(line)?;
        let mine = random::<32>()?;
        send(line, &Open { id: own, name: name(), system: system().into(), mine })?;
        let Word::Shown(theirs) = next(line)? else {
            return Err(LOST.into());
        };
        if seal(&line.hash, &theirs) != hello.seal {
            return Err(NOT_SAME.into());
        }
        let name = tidy(&hello.name);
        self.compare(&name, code(&line.hash, &theirs, &mine), turn)?;
        self.both_agree(line, turn)?;
        let key = random::<32>()?;
        send(line, &Word::Key(coded(&key)))?;
        match next(line)? {
            Word::Kept => Ok(Partner { id: hello.id, name, system: tidy(&hello.system), key }),
            _ => Err(LOST.into()),
        }
    }
}

pub fn stage() -> Stage {
    HERE.stage()
}

pub fn left() -> Option<Duration> {
    HERE.left()
}

pub fn open() {
    HERE.open();
}

pub(super) fn is_open() -> bool {
    HERE.is_open()
}

pub fn close() {
    HERE.close();
}

pub fn say(yes: bool) {
    HERE.say(yes);
}

fn own(state: &SharedState) -> Result<Uuid, String> {
    Uuid::parse_str(&state.write().own_id()).map_err(|problem| problem.to_string())
}

pub(super) fn greet(line: &Line, state: &SharedState) {
    let Some(_talking) = Talking::start().filter(|_| is_open()) else {
        return;
    };
    let turn = HERE.turn();
    match own(state).and_then(|own| HERE.as_host(line, own, turn)) {
        Ok(partner) => {
            let device = Device {
                id: partner.id.to_string(),
                key: coded(&partner.key),
                name: partner.name.clone(),
                system: partner.system.clone(),
                since: chrono::Utc::now().timestamp(),
                seen: 0,
                tasks: true,
                sync: false,
            };
            state.write().add_device(device);
            HERE.turn_if(turn, Stage::Met(partner.name.clone()));
        }
        Err(problem) if HERE.turn() == turn => {
            let mut now = HERE.now.lock();
            let asked = matches!(now.stage, Stage::Compare { .. });
            now.tries += 1;
            now.sure = None;
            now.stage = if asked || now.tries >= TRIES { Stage::Failed(problem) } else { Stage::Open };
            drop(now);
            told();
        }
        Err(_) => {}
    }
}

pub fn call(to: SocketAddr, title: String, state: &SharedState) {
    let turn = HERE.next_turn();
    HERE.turn_to(Stage::Calling(title));
    let state = state.clone();
    let _ = std::thread::Builder::new().name("orryn-link".into()).spawn(move || {
        let met = Line::call(to, None).map_err(|trouble| match trouble {
            Trouble::Away => "That computer did not answer. Check that both devices are on the same network, and that the computer's firewall lets Orryn in".to_string(),
            _ => "That computer is not waiting for a new device. Press Add a device on it, then try again".to_string(),
        });
        let met = met.and_then(|line| HERE.as_guest(&line, own(&state)?, turn));
        match met {
            Ok(partner) => {
                super::guest::keep(&partner, to, &state);
                HERE.turn_if(turn, Stage::Met(partner.name.clone()));
            }
            Err(problem) if !problem.is_empty() => {
                HERE.turn_if(turn, Stage::Failed(problem));
            }
            Err(_) => {}
        }
    });
}
