#[cfg(all(target_os = "android", not(test)))]
mod android;
mod audio;
mod call;
mod ears;
mod echo;
mod listen;
#[cfg(all(target_os = "macos", not(test)))]
mod mac;
mod models;
mod net;
pub mod notes;
#[cfg(not(any(test, target_os = "android", target_os = "macos", target_os = "windows")))]
mod none;
mod orders;
mod powers;
#[cfg(test)]
mod room;
mod router;
mod speak;
mod tongue;
#[cfg_attr(not(feature = "llm"), path = "deaf.rs")]
mod whisper;
#[cfg(all(target_os = "windows", not(test)))]
mod windows;
mod words;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use parking_lot::Mutex;

#[cfg(all(target_os = "android", not(test)))]
use android::Sound;
pub use audio::Levels;
pub use ears::{Heard, in_pack};
pub use ears::Home;
use listen::Listener;
pub use listen::{Hears, Input, Mode, hearing};
pub type Hearing = fn() -> Option<Box<dyn Hears>>;
#[cfg(all(target_os = "macos", not(test)))]
use mac::Sound;
pub use crate::models::parts::{Files, Setup};
pub use orders::{Media, Order, Volume};
pub use powers::{Glance, ends_pair, glance, pair};
pub use router::{Quick, alike, look_up, quick};
pub use speak::{VOICES, aloud, language};
use speak::{Mouth, Say};
pub use words::{LANGUAGES, Language, name};

#[cfg(not(any(test, target_os = "android", target_os = "macos", target_os = "windows")))]
use none::Sound;
#[cfg(all(target_os = "windows", not(test)))]
use windows::Sound;
#[cfg(test)]
pub use room::Sound;

use crate::agent::Wake;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Idle,
    Listening,
    Thinking,
    Speaking,
    Waiting,
}

static OWNER: AtomicU64 = AtomicU64::new(0);
pub static ASIDE: AtomicBool = AtomicBool::new(false);
pub static AWAY: AtomicBool = AtomicBool::new(false);

pub enum Event {
    Began,
    Part(String),
    Pause(String),
    Heard(Heard, Option<Quick>),
    Nothing,
    Woke,
    Silence,
    Failed(String),
}

#[derive(Default)]
struct Reading {
    message: Option<u64>,
    said: Vec<String>,
    done: bool,
    since: Option<Instant>,
    filled: bool,
    passed: String,
}

pub struct Voice {
    pub files: Files,
    pub pack: Files,
    pub levels: Levels,
    pub open: bool,
    pub panel: bool,
    pub apart: bool,
    pub floating: bool,
    pub call: bool,
    pub typing: bool,
    pub rested: Option<Instant>,
    pub reply: Option<u64>,
    pub noted: String,
    pub part: String,
    pub muted: bool,
    pub mode: Mode,
    pub said: String,
    pub speaking_now: bool,
    pub problem: Option<String>,
    pub language: String,
    pub rough: Option<&'static str>,
    pub asked: Option<u64>,
    pub shown: Option<Stage>,
    pub dictating: bool,
    pub once: bool,
    pub pair: Option<(String, String)>,
    pub looking: Option<crate::assistant::Looking>,
    pub screen: Option<String>,
    pub fills: bool,
    trying: Option<u8>,
    aloud: Option<u64>,
    early: Arc<Mutex<Option<(String, Option<String>)>>>,
    mouth: Mouth,
    lines: Option<(Sender<Input>, Sender<Say>, Receiver<Event>)>,
    reading: Reading,
    soon: Arc<Mutex<(Option<(String, DateTime<Local>)>, Vec<(String, i64)>)>>,
    looked: Option<Instant>,
    failed: Option<Instant>,
    pub tries: u32,
    home: Arc<Mutex<Home>>,
    hearing: Hearing,
    token: u64,
}

impl Default for Voice {
    fn default() -> Self {
        let device = crate::platform::voice::languages();
        let language = device.first().cloned().unwrap_or_else(|| "en".into());
        let home = Home { now: language.clone(), device, ..Home::default() };
        Self {
            files: models::basic(),
            pack: models::languages(),
            levels: Levels::default(),
            open: false,
            panel: false,
            apart: false,
            floating: false,
            call: false,
            typing: false,
            rested: None,
            reply: None,
            noted: String::new(),
            part: String::new(),
            muted: false,
            mode: Mode::Off,
            said: String::new(),
            speaking_now: false,
            problem: None,
            language,
            rough: None,
            asked: None,
            shown: None,
            dictating: false,
            once: false,
            pair: None,
            looking: None,
            screen: None,
            fills: false,
            trying: None,
            aloud: None,
            early: Arc::default(),
            mouth: fresh_mouth(),
            lines: None,
            reading: Reading::default(),
            soon: Arc::default(),
            looked: None,
            failed: None,
            tries: 0,
            home: Arc::new(Mutex::new(home)),
            hearing: listen::hearing,
            token: 0,
        }
    }
}

fn fresh_mouth() -> Mouth {
    Mouth {
        queue: Arc::default(),
        rate: Arc::new(AtomicI32::new(0)),
        turn: Arc::new(AtomicU64::new(1)),
        waiting: Arc::new(AtomicUsize::new(0)),
        busy: Arc::new(AtomicBool::new(false)),
        thinking: Arc::new(AtomicBool::new(false)),
        voice: Arc::new(AtomicI32::new(0)),
        pace: Arc::default(),
        mute: Arc::default(),
    }
}

fn give_up(token: u64) {
    let _ = OWNER.compare_exchange(token, 0, Ordering::AcqRel, Ordering::Acquire);
}

fn owned(token: u64) -> bool {
    OWNER.load(Ordering::Acquire) == token
}

impl Voice {
    fn speaks_pack(&self) -> bool {
        let home = self.home.lock();
        home.device.iter().chain(&home.only).any(|code| in_pack(code))
    }

    pub fn needs(&self) -> u64 {
        let pack = if self.speaks_pack() { self.pack.left() } else { 0 };
        self.files.left() + pack
    }

    pub fn get_files(&self, wake: &Wake) {
        self.files.get(wake.clone());
        if self.speaks_pack() {
            self.pack.get(wake.clone());
        }
    }

    fn start(&mut self, wake: &Wake) {
        if self.lines.is_some() && owned(self.token) {
            return;
        }
        static TOKENS: AtomicU64 = AtomicU64::new(1);
        if self.token > 0 {
            self.lines = None;
            self.mouth = fresh_mouth();
        }
        self.token = TOKENS.fetch_add(1, Ordering::AcqRel);
        OWNER.store(self.token, Ordering::Release);
        let token = self.token;
        let (input, inputs) = channel();
        let (say, says) = channel();
        let (tell, events) = channel();
        let listener = Listener {
            input: inputs,
            back: input.clone(),
            tell,
            wake: wake.clone(),
            mouth: self.mouth.clone(),
            levels: self.levels.clone(),
            home: self.home.clone(),
            hearing: self.hearing,
            apart: self.apart,
            token,
        };
        let (mouth, wake) = (self.mouth.clone(), wake.clone());
        let threads = [
            std::thread::Builder::new()
                .name("orryn-listen".into())
                .spawn(move || listener.run()),
            std::thread::Builder::new()
                .name("orryn-speak".into())
                .spawn(move || speak::run(says, mouth, wake, token)),
        ];
        if threads.iter().all(Result::is_ok) {
            self.lines = Some((input, say, events));
        }
    }

    pub fn lost(&self) -> bool {
        self.lines.is_some() && !owned(self.token)
    }

    pub fn free(&self) -> bool {
        !crate::notes::on() && (owned(0) || owned(self.token))
    }

    pub fn let_go(&mut self) {
        if self.lines.is_none() {
            return;
        }
        self.hush();
        self.lines = None;
        self.mode = Mode::Off;
        self.speaking_now = false;
        self.levels.rest();
        give_up(self.token);
    }

    fn tell(&self, input: Input) {
        if let Some((lines, _, _)) = &self.lines {
            let _ = lines.send(input);
        }
    }

    pub fn listen(&mut self, mode: Mode, wake: &Wake) {
        let asked = matches!(mode, Mode::Hold | Mode::Talk);
        let mode = if crate::notes::on() { Mode::Off } else { mode };
        self.mode = mode;
        self.speaking_now = false;
        if asked && mode == Mode::Off {
            self.problem = Some(crate::notes::BUSY.into());
        }
        if mode == Mode::Off && self.lines.is_none() {
            return;
        }
        self.start(wake);
        if matches!(mode, Mode::Hold | Mode::Talk) {
            self.problem = None;
        }
        self.tell(Input::Mode(mode));
    }

    pub fn recover(&mut self) -> Option<Duration> {
        const FIRST: Duration = Duration::from_secs(5);
        const DOUBLED: u32 = 6;
        let wait = FIRST * 2u32.pow(self.tries.min(DOUBLED));
        let since = self.failed.get_or_insert_with(Instant::now).elapsed();
        if since < wait {
            return Some(wait - since);
        }
        self.problem = None;
        self.failed = None;
        self.tries += 1;
        None
    }

    pub fn trust(&mut self) {
        self.failed = None;
        self.tries = 0;
    }

    pub fn finish(&mut self) {
        if self.listening() {
            self.tell(Input::Finish);
        }
    }

    pub fn set_voice(&self, number: u8, pace: u8) {
        self.mouth.voice.store(i32::from(number), Ordering::Relaxed);
        self.mouth.pace.store(usize::from(pace), Ordering::Relaxed);
    }

    pub fn events(&self) -> Vec<Event> {
        self.lines
            .as_ref()
            .map(|(_, _, events)| events.try_iter().collect())
            .unwrap_or_default()
    }

    pub fn listening(&self) -> bool {
        matches!(self.mode, Mode::Hold | Mode::Talk)
    }

    pub fn active(&self) -> bool {
        self.lines.is_some() && (self.listening() || self.busy() || !self.quiet())
    }

    fn quiet(&self) -> bool {
        self.mouth.queue.lock().is_empty() && self.mouth.waiting.load(Ordering::Acquire) == 0
    }

    pub fn busy(&self) -> bool {
        self.mouth.busy.load(Ordering::Acquire)
    }

    pub fn wait_for(&self, answer: bool) {
        self.mouth.thinking.store(answer, Ordering::Release);
    }

    pub fn stage(&self, asking: bool) -> Stage {
        let (held, speaking) = {
            let queue = self.mouth.queue.lock();
            (queue.held(), queue.speaking())
        };
        if asking {
            Stage::Waiting
        } else if held {
            Stage::Listening
        } else if speaking {
            Stage::Speaking
        } else if self.busy() || !self.quiet() {
            Stage::Thinking
        } else if self.listening() && !self.muted {
            Stage::Listening
        } else {
            Stage::Idle
        }
    }

    pub fn saying(&self) -> Option<String> {
        self.mouth.queue.lock().saying().map(str::to_string)
    }

    pub fn mute(&self) -> bool {
        self.mouth.mute.load(Ordering::Acquire)
    }

    pub fn pretend(&self, text: &str) {
        self.mouth.queue.lock().push(1, text.into(), vec![0.0], audio::RATE);
    }

    pub fn hush(&mut self) -> Option<(u64, String)> {
        self.aloud = None;
        let turn = self.mouth.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let last = {
            let mut queue = self.mouth.queue.lock();
            let last = queue.cut();
            queue.fresh(turn);
            last
        };
        self.mouth.busy.store(false, Ordering::Release);
        let reading = std::mem::take(&mut self.reading);
        let message = reading.message.filter(|_| !reading.done)?;
        let mine = |one: &String| reading.said.iter().any(|said| said.starts_with(one.as_str()));
        Some((message, last.into_iter().filter(mine).collect::<Vec<_>>().join(" ")))
    }

    fn say(&mut self, text: &str) {
        self.trying = None;
        let Some((input, say, _)) = &self.lines else {
            return;
        };
        self.mouth.waiting.fetch_add(1, Ordering::AcqRel);
        let _ = input.send(Input::Speaker);
        let _ = say.send(Say {
            turn: self.mouth.turn.load(Ordering::Acquire),
            text: text.to_string(),
            usual: self.language.clone(),
            voice: None,
        });
    }

    pub fn preview(&mut self, number: u8, wake: &Wake) {
        self.hush();
        self.start(wake);
        let Some((input, say, _)) = &self.lines else {
            return;
        };
        let usual = if speak::own(&self.language) { self.language.as_str() } else { "en" };
        self.mouth.waiting.fetch_add(1, Ordering::AcqRel);
        let _ = input.send(Input::Speaker);
        let _ = say.send(Say {
            turn: self.mouth.turn.load(Ordering::Acquire),
            text: router::hello(usual).to_string(),
            usual: usual.to_string(),
            voice: Some(number),
        });
        self.trying = Some(number);
    }

    pub fn trying(&self) -> Option<u8> {
        self.trying.filter(|_| self.lines.is_some() && (self.busy() || !self.quiet()))
    }

    pub fn aloud(&mut self, message: u64, text: &str, wake: &Wake) {
        self.hush();
        self.start(wake);
        for sentence in speak::sentences(text, true) {
            self.say(&sentence);
        }
        self.aloud = Some(message);
    }

    pub fn reading_aloud(&self) -> Option<u64> {
        self.aloud.filter(|_| self.lines.is_some() && !self.quiet())
    }

    pub fn announce(&mut self, text: &str, wake: &Wake) {
        self.aloud = None;
        self.start(wake);
        self.say(text);
    }

    pub fn choose(&self, only: &[String], taking_turns: bool) {
        let mut home = self.home.lock();
        home.taking_turns = taking_turns;
        if home.only != only {
            home.only = only.to_vec();
        }
    }

    pub fn heard(&mut self, heard: &Heard) {
        self.said = heard.text.clone();
        self.language = speak::aloud(heard.code).to_string();
        if heard.sure {
            self.home.lock().now = heard.code.to_string();
        }
        self.rough = (in_pack(heard.code) && !self.pack.ready()).then_some(heard.code);
        self.speaking_now = false;
    }

    pub fn typed(&mut self, text: &str) -> String {
        let code = speak::language(text, &self.language);
        self.said = text.to_string();
        self.language = speak::aloud(&code).to_string();
        self.speaking_now = false;
        code
    }

    pub fn offer(&self) -> Option<(String, bool)> {
        let language = name(self.rough?)?;
        let size = crate::device::human_bytes(self.pack.left());
        match self.pack.now() {
            Setup::Ready => None,
            Setup::Getting(part) => {
                Some((format!("Getting better {language}, {}% of {size}", (part * 100.0) as u32), false))
            }
            Setup::Missing => Some((format!("Orryn understands {language} much better with its language pack, {size}"), true)),
            Setup::Failed(problem) => Some((problem, true)),
        }
    }

    pub fn facts(&self, text: &str) -> Option<String> {
        self.early
            .lock()
            .take()
            .filter(|(from, _)| from == text)
            .and_then(|(_, facts)| facts)
    }

    pub fn read_ahead(&self, text: String) {
        let early = self.early.clone();
        std::thread::spawn(move || {
            let facts = router::look_up(&text, false);
            *early.lock() = Some((text, facts));
        });
    }

    pub fn follow(&mut self, message: u64, wake: &Wake) {
        self.aloud = None;
        self.start(wake);
        self.reading = Reading {
            message: Some(message),
            ..Reading::default()
        };
        self.mouth.busy.store(true, Ordering::Release);
        self.tell(Input::Speaker);
    }

    pub fn follow_on(&mut self, message: u64, passed: String, wake: &Wake) {
        self.follow(message, wake);
        self.reading.passed = passed;
    }

    pub fn following(&self) -> Option<u64> {
        self.reading.message.filter(|_| !self.reading.done)
    }

    pub fn read(&mut self, answer: &str, finished: bool, working: bool) {
        const PATIENCE: Duration = Duration::from_millis(1500);
        if self.reading.done {
            return;
        }
        if !self.reading.passed.is_empty() {
            if answer.starts_with(&self.reading.passed) && !finished {
                return;
            }
            let passed = std::mem::take(&mut self.reading.passed);
            if answer.starts_with(&passed) {
                self.reading.said = speak::sentences(&passed, true);
            }
        }
        let since = *self.reading.since.get_or_insert_with(Instant::now);
        let nothing = self.reading.said.is_empty() && answer.trim().is_empty();
        if working && nothing && !self.reading.filled && since.elapsed() > PATIENCE {
            self.reading.filled = true;
            self.say(orders::moment(&self.language));
        }
        let all = speak::sentences(answer, finished);
        for sentence in all.iter().skip(self.reading.said.len()) {
            self.say(sentence);
            self.reading.said.push(sentence.clone());
        }
        if finished {
            if self.reading.said.is_empty() {
                self.say(router::shown(&self.language));
                self.reading.said.push(String::new());
            }
            self.mouth.busy.store(false, Ordering::Release);
            self.reading.done = self.quiet();
        }
    }

    pub fn ask_out_loud(&mut self, question: Option<&str>) {
        let tap = router::tap(&self.language);
        self.say(question.unwrap_or(tap));
    }

    pub fn answer(&self, quick: &Quick) -> Option<String> {
        let now = Local::now();
        let own = speak::aloud;
        Some(match quick {
            Quick::Time(code) => router::time(own(code), now),
            Quick::Date(code) => router::date(own(code), now),
            Quick::Battery(code) => {
                router::battery(own(code), crate::platform::status::battery()?.level)
            }
            Quick::Online(code) => {
                router::online(own(code), crate::platform::status::connectivity() != "Offline").into()
            }
            Quick::Open(code, app) => {
                if !crate::platform::intents::open_app(app) {
                    return None;
                }
                router::opening(own(code), app)
            }
            Quick::Order(code, Order::Timer { said, .. }) => orders::timer_set(own(code), said),
            Quick::Order(code, _) => orders::done(own(code)).into(),
            Quick::Stop | Quick::Day => return None,
        })
    }

    pub fn upcoming(&mut self, wake: &Wake) -> Option<String> {
        const EVERY: Duration = Duration::from_secs(60);
        if self.looked.is_none_or(|at| at.elapsed() >= EVERY) {
            self.looked = Some(Instant::now());
            let (soon, wake) = (self.soon.clone(), wake.clone());
            std::thread::spawn(move || {
                let mut told = soon.lock().1.clone();
                let next = router::soon(Local::now(), &mut told);
                let some = next.is_some();
                *soon.lock() = (next, told);
                if some {
                    wake();
                }
            });
        }
        let (title, start) = self.soon.try_lock()?.0.take()?;
        Some(format!("{title}. {}.", router::clock(start, &self.language)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(said: &[&str]) -> Voice {
        Voice {
            reading: Reading {
                message: Some(7),
                said: said.iter().map(|s| s.to_string()).collect(),
                ..Reading::default()
            },
            ..Voice::default()
        }
    }

    #[test]
    fn only_what_was_heard_of_an_answer_is_kept() {
        let mut voice = reading(&["One two.", "Three four."]);
        {
            let mut queue = voice.mouth.queue.lock();
            for text in ["One two.", "One moment.", "Three four."] {
                queue.push(1, text.into(), vec![0.5; 1000], audio::RATE);
            }
            queue.fill(&mut [0.0; 2600], Instant::now());
            queue.hold(true);
        }
        assert_eq!(voice.stage(false), Stage::Listening, "it waits for the person");
        assert_eq!(voice.hush(), Some((7, "One two. Three".into())));
        assert_eq!(voice.hush(), None);
        assert_eq!(voice.stage(false), Stage::Idle);
    }
}
