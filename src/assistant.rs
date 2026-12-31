use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;

use crate::agent::{Answer, Spoken, StepKind, StepStatus, Wake};
use crate::chat::{Chat, Message};
use crate::reasoning;
use crate::screen::show::{self, Button};
use crate::state::SharedState;
use crate::tools::Approval;
use crate::routines;
use crate::voice::{
    ASIDE, Event, Glance, Heard, Media, Mode, Order, Quick, Setup, Stage, Voice, Volume, ends_pair, glance,
    look_up, name, pair, quick,
};

const MINUTE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(80);
const REST: Duration = Duration::from_secs(12);
const STALE: i64 = 30 * 60;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Summon,
    Asked,
    Say(String),
    After(Duration),
    Timer(String, Duration),
    TimersOff,
    Insert(String),
}

type Found = Arc<Mutex<Option<Result<(String, String), String>>>>;

pub struct Looking {
    text: String,
    spoken: Spoken,
    must: bool,
    found: Found,
}

struct Request {
    text: String,
    code: String,
    sure: bool,
    quick: Option<Quick>,
    facts: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Ask {
    pub id: u64,
    pub title: String,
    pub text: String,
    pub note: String,
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Look {
    pub stage: Stage,
    pub title: String,
    pub said: String,
    pub answer: String,
    pub doing: String,
    pub problem: String,
    pub silent: bool,
    pub muted: bool,
    pub ask: Option<Ask>,
    pub pair: String,
    pub fills: bool,
    pub screen: String,
    pub offer: String,
    pub offers: bool,
    pub aloud: bool,
    pub steps: Vec<Step>,
    pub ideas: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub label: String,
    pub done: bool,
    pub failed: bool,
}

const STEPS_SHOWN: usize = 4;

const IDEAS: &[&str] = if cfg!(target_os = "android") {
    &["Turn on the flashlight", "Set the volume to 30", "Set a timer for 10 minutes", "What is next in my calendar?"]
} else if cfg!(target_os = "windows") {
    &["Switch to dark mode", "Set the volume to 30", "Put this window on the left", "Set a timer for 10 minutes"]
} else {
    &["Switch to dark mode", "Set the volume to 30", "Put this window on the left", "What is next in my calendar?"]
};

impl Look {
    pub fn empty(&self) -> bool {
        self.said.is_empty()
            && self.answer.is_empty()
            && self.doing.is_empty()
            && self.problem.is_empty()
            && self.ask.is_none()
            && self.pair.is_empty()
    }
}

#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub voice: &'a Voice,
    pub chat: &'a Chat,
    pub aloud: bool,
}

impl<'a> Sight<'a> {
    fn message(self) -> Option<&'a Message> {
        let id = self.voice.reply?;
        self.chat.messages.iter().find(|message| message.id == id && !message.user)
    }

    fn replying(self) -> bool {
        self.chat.pending() && self.message().is_some_and(|message| message.streaming)
    }

    pub fn asking(self) -> Option<&'a Approval> {
        self.message().filter(|message| message.streaming)?.ask.as_ref()
    }

    fn steps(self) -> Vec<Step> {
        let Some(message) = self.message().filter(|message| message.streaming) else {
            return Vec::new();
        };
        let mut steps: Vec<Step> = message
            .steps
            .iter()
            .filter(|step| step.work() && !matches!(step.kind, StepKind::Thought | StepKind::Note))
            .map(|step| Step {
                label: step.label.trim_end_matches('…').to_string(),
                done: step.status != StepStatus::Running,
                failed: step.status == StepStatus::Failed,
            })
            .collect();
        steps.drain(..steps.len().saturating_sub(STEPS_SHOWN));
        steps
    }

    pub fn look(self) -> Look {
        let ask = self.asking();
        let mut stage = self.voice.shown.unwrap_or_else(|| self.voice.stage(ask.is_some()));
        let waiting = self.replying() || self.voice.looking.is_some();
        if waiting && !self.voice.speaking_now && matches!(stage, Stage::Idle | Stage::Listening) {
            stage = Stage::Thinking;
        }
        let title = match stage {
            _ if self.voice.problem.is_some() => "Not ready",
            Stage::Idle if self.voice.muted => "Muted",
            Stage::Idle => "Ready",
            Stage::Listening if self.voice.dictating => "Dictating",
            Stage::Listening if self.voice.speaking_now => "Go on",
            Stage::Listening => "Listening",
            Stage::Thinking => "Thinking",
            Stage::Speaking if self.voice.mute() => "Answer",
            Stage::Speaking => "Speaking",
            Stage::Waiting => "Your turn to decide",
        };
        let message = self.message();
        let answer = message.map_or_else(
            || self.voice.noted.clone(),
            |message| reasoning::answer(&message.body).trim().to_string(),
        );
        let doing = message
            .filter(|message| message.streaming)
            .and_then(|message| {
                let running = |step: &&crate::agent::AgentStep| {
                    step.status == StepStatus::Running && step.work()
                };
                message.steps.iter().rev().find(running)
            })
            .map(|step| step.label.clone())
            .or_else(|| self.voice.looking.as_ref().map(|_| "Reading the screen".into()))
            .unwrap_or_default();
        let finished = message.is_some_and(|message| !message.streaming);
        let (offer, offers) = self.voice.offer().unwrap_or_default();
        let named = |code: &str| name(code).unwrap_or("English").to_string();
        let mut look = Look {
            stage,
            title: title.into(),
            said: if self.voice.speaking_now { self.voice.part.clone() } else { self.voice.said.clone() },
            answer: if self.voice.speaking_now { String::new() } else { answer },
            doing,
            problem: self.voice.problem.clone().unwrap_or_default(),
            silent: self.voice.mute(),
            muted: self.voice.muted || !self.voice.listening() && self.voice.shown.is_none(),
            ask: ask.map(|ask| Ask {
                id: ask.id,
                title: ask.title.into(),
                text: ask.text.clone(),
                note: ask.note.clone().unwrap_or_default(),
                buttons: ask.buttons("Skip").into_iter().map(Button::from).collect(),
            }),
            pair: self.voice.pair.as_ref().map(|(a, b)| format!("{} and {}", named(a), named(b))).unwrap_or_default(),
            fills: self.voice.fills && finished,
            screen: self.voice.screen.clone().unwrap_or_default(),
            offer,
            offers,
            aloud: self.aloud,
            steps: self.steps(),
            ideas: Vec::new(),
        };
        if look.empty() && matches!(stage, Stage::Idle | Stage::Listening) && !self.voice.speaking_now {
            look.ideas = IDEAS.iter().map(|idea| idea.to_string()).collect();
        }
        look
    }
}

pub struct Desk<'a> {
    pub voice: &'a mut Voice,
    pub chat: &'a mut Chat,
    pub state: &'a SharedState,
    pub wake: Wake,
    pub out: Vec<Effect>,
}

impl Desk<'_> {
    pub fn sight(&self) -> Sight<'_> {
        Sight { voice: self.voice, chat: self.chat, aloud: self.aloud() }
    }

    fn in_use(&self) -> bool {
        self.voice.open || self.voice.floating && self.voice.call
    }

    pub fn page(&mut self) {
        if !self.voice.open && self.voice.following().is_none() {
            self.forget();
        }
        self.voice.open = true;
        self.voice.floating = false;
        self.start();
    }

    pub fn call(&mut self) {
        if self.voice.files.now() != Setup::Ready || !self.voice.panel || self.voice.open {
            self.out.push(Effect::Summon);
            return self.page();
        }
        self.float();
        self.voice.call = true;
        self.start();
    }

    pub fn pop(&mut self, locked: bool) {
        self.float();
        self.chat.guest = locked;
        if locked && !self.chat.pending() {
            self.chat.new_session(self.state);
        }
        let heard = crate::platform::permissions::check("microphone");
        if self.voice.files.now() == Setup::Ready && heard {
            self.voice.call = true;
            self.start();
        } else {
            self.voice.typing = true;
            self.voice.problem = Some(
                if heard { "Voice is not set up yet. You can type here, or open Orryn to get the voice files." }
                else { "Orryn may not use the microphone yet. You can type here, or open Orryn to allow it." }.into(),
            );
        }
    }

    fn start(&mut self) {
        self.voice.muted = false;
        if self.voice.files.now() == Setup::Ready {
            self.hear(Mode::Talk);
        }
    }

    fn hear(&mut self, mode: Mode) {
        self.voice.listen(mode, &self.wake);
        if !self.voice.dictating {
            crate::agent::prepare(self.state);
        }
    }

    fn float(&mut self) {
        if self.voice.floating {
            return;
        }
        self.voice.floating = true;
        self.voice.call = false;
        self.voice.rested = None;
        self.look_away();
        self.forget();
        self.freshen();
    }

    fn forget(&mut self) {
        self.voice.said.clear();
        self.voice.part.clear();
        self.voice.reply = None;
        self.voice.noted.clear();
        self.voice.problem = None;
        self.voice.looking = None;
        self.voice.fills = false;
        self.voice.trust();
    }

    fn freshen(&mut self) {
        if self.chat.pending() || self.chat.attachment.is_some() || self.chat.messages.is_empty() {
            return;
        }
        let last = {
            let state = self.state.read();
            let mine = state.sessions.iter().find(|session| session.id == self.chat.session_id);
            mine.map(|session| session.updated_at)
        };
        if last.is_some_and(|last| chrono::Utc::now().timestamp() - last > STALE) {
            self.chat.new_session(self.state);
        }
    }

    pub fn hold(&mut self, down: bool) {
        if self.voice.files.now() != Setup::Ready {
            if down {
                self.out.push(Effect::Summon);
                self.voice.open = true;
            }
        } else if down {
            self.hush();
            if self.voice.panel && !self.voice.open {
                self.float();
            }
            self.hear(Mode::Hold);
        } else {
            self.voice.finish();
        }
    }

    pub fn dictate(&mut self, down: bool) {
        if down && self.voice.files.now() == Setup::Ready {
            self.voice.dictating = true;
        }
        self.hold(down);
    }

    pub fn translate(&mut self, two: Option<(String, String)>) {
        self.voice.pair = two;
        self.voice.noted.clear();
        self.voice.reply = None;
        if self.voice.pair.is_some() && !self.in_use() {
            self.call();
        }
    }

    pub fn look_away(&mut self) {
        self.voice.screen = None;
        self.chat.look_away();
    }

    pub fn see(&mut self, text: &str) {
        self.quiet();
        self.forget();
        self.voice.said = text.to_string();
        let language = self.voice.language.clone();
        self.look_at(text, Spoken { language, ..Spoken::default() }, true);
    }

    fn looks(&self, text: &str) -> Option<(Glance, bool)> {
        let pointed = glance(text).map(|kind| (kind, true));
        pointed.or_else(|| self.voice.screen.is_some().then_some((Glance::Look, false)))
    }

    fn look_at(&mut self, text: &str, spoken: Spoken, must: bool) {
        if self.chat.guest {
            return self.tell("Unlock your phone first, then ask again.");
        }
        let found = Found::default();
        self.voice.reply = None;
        self.voice.noted.clear();
        self.voice.looking = Some(Looking { text: text.to_string(), spoken, must, found: found.clone() });
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let seen = crate::screen::glance();
            *found.lock() = Some(seen);
            wake();
        });
    }

    fn seen(&mut self) -> bool {
        let done = self.voice.looking.as_ref().and_then(|looking| looking.found.lock().take());
        let Some((done, looking)) = done.and_then(|done| Some((done, self.voice.looking.take()?))) else {
            return false;
        };
        match done {
            Ok((name, text)) => {
                self.voice.screen = Some(name.clone());
                self.chat.look(name, text);
            }
            Err(problem) if looking.must => {
                self.tell(&problem);
                return true;
            }
            Err(_) => {}
        }
        let fills = looking.spoken.reply;
        let reply = self.ask(&looking.text, looking.spoken);
        self.voice.fills = fills && reply.is_some();
        true
    }

    fn aloud(&self) -> bool {
        self.state.read().settings.speak_answers
    }

    pub fn speaker(&mut self, on: bool) {
        {
            let mut state = self.state.write();
            state.settings.speak_answers = on;
            state.save_settings();
        }
        if !on {
            self.voice.hush();
        }
    }

    fn tell(&mut self, text: &str) {
        self.voice.noted = text.to_string();
        if self.aloud() {
            self.voice.announce(text, &self.wake);
        }
    }

    fn steers(&self) -> bool {
        self.chat.at_work() && self.voice.pair.is_none() && !self.voice.dictating
    }

    fn hush(&mut self) {
        if self.steers() {
            self.voice.looking = None;
            self.voice.hush();
        } else {
            self.quiet();
        }
    }

    pub fn interject(&mut self) {
        if self.voice.files.now() != Setup::Ready || self.voice.listening() {
            return;
        }
        self.hush();
        self.voice.once = true;
        self.hear(Mode::Talk);
        show::hear(Some(""));
    }

    pub fn leave_it(&mut self) {
        if std::mem::take(&mut self.voice.once) {
            self.voice.listen(Mode::Off, &self.wake);
        }
        show::hear(None);
    }

    pub fn tell_work(&mut self, words: &str) {
        self.leave_it();
        if !self.told(words) {
            self.typed(words);
        }
    }

    fn told(&mut self, words: &str) -> bool {
        if crate::background::tell(words, &self.voice.language) {
            return true;
        }
        if self.voice.panel && !self.voice.open {
            self.float();
        }
        false
    }

    pub fn quiet(&mut self) {
        self.voice.looking = None;
        let following = self.voice.following();
        let heard = self.voice.hush();
        if following.is_some() && self.chat.pending() {
            self.chat.stop();
        }
        if let Some((id, words)) = heard {
            self.chat.heard_only(id, words, self.state);
        }
    }

    fn after_hold(&mut self) {
        if self.voice.mode == Mode::Hold {
            self.voice.mode = Mode::Off;
            if self.in_use() && !self.voice.muted {
                self.voice.listen(Mode::Talk, &self.wake);
            }
        }
    }

    pub fn close(&mut self) {
        self.quiet();
        self.leave();
    }

    pub fn leave(&mut self) {
        self.voice.open = false;
        self.voice.floating = false;
        self.voice.call = false;
        self.voice.typing = false;
        self.voice.muted = false;
        self.voice.dictating = false;
        self.voice.pair = None;
        self.voice.part.clear();
        self.voice.problem = None;
        self.look_away();
        self.voice.listen(Mode::Off, &self.wake);
    }

    pub fn write(&mut self, on: bool) {
        self.voice.typing = on;
        if on && matches!(self.voice.mode, Mode::Talk) {
            self.voice.listen(Mode::Off, &self.wake);
        }
    }

    pub fn mute(&mut self) {
        self.voice.problem = None;
        self.voice.muted = !self.voice.muted && self.voice.listening();
        let mode = if self.voice.muted { Mode::Off } else { Mode::Talk };
        self.voice.call |= !self.voice.muted && self.voice.floating;
        self.voice.listen(mode, &self.wake);
    }

    pub fn press(&mut self) {
        match self.sight().look().stage {
            Stage::Idle if self.voice.floating => {
                self.voice.call = true;
                self.voice.problem = None;
                self.start();
            }
            Stage::Idle => self.page(),
            Stage::Listening if self.voice.speaking_now => self.voice.finish(),
            Stage::Listening => self.voice.listen(Mode::Off, &self.wake),
            _ => self.halt(),
        }
    }

    fn halt(&mut self) {
        self.quiet();
        if self.sight().replying() {
            self.chat.stop();
        }
    }

    pub fn answer(&mut self, id: u64, answer: Answer) {
        self.chat.answer(id, answer);
    }

    pub fn typed(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.hush();
        self.forget();
        let code = self.voice.typed(text);
        let quick = quick(text, &code);
        self.take(Request { text: text.to_string(), code, sure: true, quick, facts: None });
    }

    fn routine(&self, said: &str) -> Option<String> {
        if self.chat.guest {
            return None;
        }
        routines::called(&self.state.read().settings.routines, said).map(|routine| routine.ask.clone())
    }

    fn commanded(&mut self, text: &str) -> bool {
        if self.voice.pair.is_some() && ends_pair(text) {
            self.voice.pair = None;
            self.tell("Translation is off.");
            return true;
        }
        let Some((one, two)) = pair(text, &self.voice.language) else {
            return false;
        };
        let named = |code: &str| name(code).unwrap_or("English");
        let ready = format!("Ready. Speak {} or {}.", named(&one), named(&two));
        self.voice.pair = Some((one, two));
        self.tell(&ready);
        true
    }

    fn interpret(&mut self, text: &str, code: &str) -> bool {
        let Some((one, two)) = self.voice.pair.clone() else {
            return false;
        };
        let (from, to) = if code == two { (two, one) } else { (one, two) };
        self.voice.language.clone_from(&to);
        let spoken = Spoken {
            language: to,
            from: Some(name(&from).unwrap_or("English").to_string()),
            ..Spoken::default()
        };
        self.ask(text, spoken);
        true
    }

    fn ask(&mut self, text: &str, spoken: Spoken) -> Option<u64> {
        if self.chat.pending() && !self.steers() {
            self.chat.stop();
        }
        self.out.push(Effect::Asked);
        let reply = self.chat.send_spoken(text, spoken, self.state, self.wake.clone())?;
        self.follow(reply);
        Some(reply)
    }

    fn follow(&mut self, reply: u64) {
        self.voice.reply = Some(reply);
        if self.aloud() {
            let written = self.sight().message().map(|message| reasoning::answer(&message.body).to_string());
            self.voice.follow_on(reply, written.unwrap_or_default(), &self.wake);
        }
    }

    fn heard(&mut self, heard: &Heard, quick: Option<Quick>) {
        let facts = self.voice.facts(&heard.text);
        let interjected = self.voice.once;
        self.hush();
        self.leave_it();
        if interjected && !self.steers() && self.told(&heard.text) {
            return;
        }
        self.voice.heard(heard);
        self.voice.reply = None;
        self.voice.noted.clear();
        self.voice.fills = false;
        if std::mem::take(&mut self.voice.dictating) {
            self.voice.mode = Mode::Off;
            self.out.push(Effect::Insert(heard.text.clone()));
            return self.leave();
        }
        self.after_hold();
        self.take(Request { text: heard.text.clone(), code: heard.code.into(), sure: heard.sure, quick, facts });
    }

    fn take(&mut self, request: Request) {
        let Request { text, code, sure, quick, facts } = request;
        let text = text.as_str();
        let steers = self.steers();
        if quick == Some(Quick::Stop) && steers {
            self.chat.stop();
        }
        if quick == Some(Quick::Stop) || self.commanded(text) || self.interpret(text, &code) {
            return;
        }
        if self.chat.guest && matches!(quick, Some(Quick::Day | Quick::Open(..))) {
            return self.tell("Unlock your phone first, then ask again.");
        }
        let reply = quick.as_ref().filter(|quick| self.obey(quick)).and_then(|quick| self.voice.answer(quick));
        if let Some(reply) = reply {
            self.voice.noted = reply.clone();
            if !matches!(quick, Some(Quick::Order(_, Order::Media(_) | Order::Volume(_) | Order::Screen(_)))) {
                if self.aloud() {
                    self.voice.announce(&reply, &self.wake);
                }
                self.chat.note(text, &reply, self.state);
            }
            return;
        }
        let facts = if quick == Some(Quick::Day) { look_up(text, true) } else { facts };
        let facts = facts.filter(|_| !self.chat.guest);
        let routine = self.routine(text);
        let text = routine.as_deref().unwrap_or(text);
        let spoken = Spoken {
            facts: facts.unwrap_or_default(),
            language: self.voice.language.clone(),
            unsure: !sure && routine.is_none(),
            ..Spoken::default()
        };
        if let Some((kind, must)) = self.looks(text).filter(|_| !steers) {
            let reply = kind == Glance::Reply;
            return self.look_at(text, Spoken { reply, ..spoken }, must);
        }
        self.ask(text, spoken);
    }

    fn obey(&mut self, quick: &Quick) -> bool {
        use crate::platform::intents;
        let Quick::Order(_, order) = quick else {
            return true;
        };
        match order {
            Order::Media(media) => intents::media(match media {
                Media::Play => "play",
                Media::Pause => "pause",
                Media::Next => "next",
                Media::Back => "previous",
            }),
            Order::Screen(step) => !self.chat.guest && self.state.read().settings.use_tools && crate::screen::order(step),
            Order::Volume(volume) => match volume {
                Volume::Up => intents::volume("up", 0),
                Volume::Down => intents::volume("down", 0),
                Volume::Mute => intents::volume("mute", 0),
                Volume::Unmute => intents::volume("unmute", 0),
                Volume::To(level) => intents::volume("to", *level),
            },
            #[cfg(target_os = "android")]
            Order::Timer { length, name, .. } => intents::timer(length.as_secs(), name),
            #[cfg(target_os = "android")]
            Order::TimerOff => intents::timer(0, ""),
            #[cfg(not(target_os = "android"))]
            Order::Timer { length, name, said } => {
                let name = if name.is_empty() { said } else { name };
                self.out.push(Effect::Timer(name.clone(), *length));
                true
            }
            #[cfg(not(target_os = "android"))]
            Order::TimerOff => {
                self.out.push(Effect::TimersOff);
                true
            }
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Began => {
                self.voice.speaking_now = true;
                self.voice.part.clear();
            }
            Event::Part(text) => {
                if (self.voice.once || self.steers()) && !text.trim().is_empty() {
                    show::hear(Some(&text));
                }
                self.voice.part = text;
            }
            Event::Pause(text) => {
                self.voice.part = text.clone();
                self.voice.read_ahead(text);
            }
            Event::Heard(heard, quick) => self.heard(&heard, quick),
            Event::Nothing => {
                self.voice.speaking_now = false;
                if !self.voice.once {
                    show::hear(None);
                }
                self.after_hold();
            }
            Event::Woke => self.call(),
            Event::Silence => {
                self.voice.mode = Mode::Off;
                self.voice.speaking_now = false;
                self.voice.call = false;
                self.leave_it();
            }
            Event::Failed(problem) => {
                self.leave_it();
                self.hush();
                self.voice.mode = Mode::Off;
                if !self.voice.open && !self.voice.floating && self.voice.tries == 0 {
                    self.out.push(Effect::Say(problem.clone()));
                }
                self.voice.problem = Some(problem);
            }
        }
    }

    fn read_aloud(&mut self) {
        let Some(id) = self.voice.following() else {
            return;
        };
        let found = self.chat.messages.iter().find(|m| m.id == id);
        let next = found.map(|message| {
            let answer = reasoning::answer(&message.body).to_string();
            let working = message.steps.iter().any(|step| step.status == StepStatus::Running && step.work());
            (answer, !message.streaming, working, message.ask.as_ref().map(|ask| (ask.id, ask.aloud())))
        });
        let Some((answer, finished, working, ask)) = next else {
            self.voice.hush();
            return;
        };
        let (asked, question) = ask.map_or((None, None), |(id, question)| (Some(id), question));
        self.voice.read(&answer, finished, working && asked.is_none());
        if asked.is_some() && asked != self.voice.asked {
            self.voice.ask_out_loud(question.as_deref());
            if self.voice.panel {
                self.voice.floating |= !self.voice.open;
            } else {
                self.voice.open = true;
                self.out.push(Effect::Summon);
            }
        }
        self.voice.asked = asked;
    }

    fn rest(&mut self) {
        let look = self.sight().look();
        let answered = self.voice.reply.is_some() || !look.problem.is_empty();
        let busy = look.stage != Stage::Idle || self.voice.typing || self.voice.muted || answered;
        if !self.voice.floating || busy {
            self.voice.rested = None;
            return;
        }
        let since = *self.voice.rested.get_or_insert_with(Instant::now);
        let reading = Duration::from_millis(45 * look.answer.chars().count() as u64);
        match (REST + reading).checked_sub(since.elapsed()) {
            Some(left) => self.out.push(Effect::After(left)),
            None => self.leave(),
        }
    }

    fn run_routines(&mut self) {
        let timed = self.state.read().settings.routines.iter().any(|routine| routine.on && routine.at.is_some());
        if !timed {
            return;
        }
        self.out.push(Effect::After(MINUTE));
        let asks = {
            let mut state = self.state.write();
            let asks = routines::due(&mut state.settings.routines, chrono::Local::now());
            if !asks.is_empty() {
                state.save_settings();
            }
            asks
        };
        for ask in asks {
            Chat::errand(&ask, self.state, self.wake.clone());
        }
    }

    pub fn drive(&mut self) -> bool {
        let (wanted, reminders, number, pace, languages) = {
            let settings = &self.state.read().settings;
            (
                settings.hey_orryn,
                settings.voice_reminders,
                settings.voice_number,
                settings.voice_pace,
                settings.languages.clone(),
            )
        };
        let setup = self.voice.files.now();
        let ready = setup == Setup::Ready;
        show::can_hear(ready && (cfg!(not(target_os = "android")) || crate::platform::permissions::check("microphone")));
        let mut changed = false;
        if matches!(setup, Setup::Getting(_)) || matches!(self.voice.pack.now(), Setup::Getting(_)) {
            self.out.push(Effect::After(Duration::from_millis(250)));
            changed = true;
        }
        self.voice.set_voice(number, pace);
        match &self.voice.pair {
            Some((one, two)) => self.voice.choose(&[one.clone(), two.clone()], true),
            None => self.voice.choose(&languages, false),
        }
        if self.voice.lost() {
            self.voice.let_go();
            self.leave();
            changed = true;
        }
        changed |= self.seen();
        self.run_routines();
        if let Some((_, next)) = self.chat.followed().filter(|(last, _)| self.voice.reply == Some(*last)) {
            self.follow(next);
        }

        for event in self.voice.events() {
            changed = true;
            self.event(event);
        }
        self.read_aloud();
        let thinking = self.sight().replying() || self.voice.looking.is_some();
        self.voice.wait_for(thinking);
        let shown = self.voice.floating;
        self.rest();
        changed |= shown != self.voice.floating;

        if self.voice.problem.is_some()
            && !self.voice.open
            && !self.voice.floating
            && let Some(left) = self.voice.recover()
        {
            self.out.push(Effect::After(left));
        }
        let noting = crate::notes::on();
        if noting && self.voice.listening() {
            self.voice.listen(Mode::Off, &self.wake);
        }
        let idle = !self.voice.active() && !self.voice.muted;
        let aside = ASIDE.load(Ordering::Acquire);
        let wanted = !noting && if self.voice.apart { aside } else { wanted && !aside };
        if idle && aside && !self.voice.apart {
            self.voice.let_go();
        }
        let resting = ready && self.voice.problem.is_none() && idle && self.voice.free();
        if self.voice.mode == Mode::Off && wanted && resting {
            self.voice.listen(Mode::Wake, &self.wake);
        } else if self.voice.mode == Mode::Wake && !wanted {
            self.voice.listen(Mode::Off, &self.wake);
        }
        if ready && reminders {
            if !self.voice.active()
                && let Some(text) = self.voice.upcoming(&self.wake)
            {
                self.voice.announce(&text, &self.wake);
            }
            self.out.push(Effect::After(MINUTE));
        }
        if self.voice.active() {
            self.out.push(Effect::After(TICK));
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use parking_lot::RwLock;

    use super::*;
    use crate::state::OrrynState;

    fn at_desk<R>(mode: Mode, act: impl FnOnce(&mut Desk) -> R) -> (R, Voice) {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let mut chat = Chat::restore(&state);
        let mut voice = Voice::default();
        voice.floating = true;
        voice.mode = mode;
        let mut desk = Desk {
            voice: &mut voice,
            chat: &mut chat,
            state: &state,
            wake: Arc::new(|| {}),
            out: Vec::new(),
        };
        let done = act(&mut desk);
        (done, voice)
    }

    #[test]
    fn silence_turns_the_microphone_off_and_leaves_the_panel_open() {
        let (_, voice) = at_desk(Mode::Talk, |desk| {
            desk.voice.reply = Some(7);
            desk.event(Event::Silence);
            desk.rest();
        });
        assert!(voice.floating);
        assert!(matches!(voice.mode, Mode::Off));
        assert!(voice.rested.is_none(), "a panel with an answer does not count down to closing");
    }

    #[test]
    fn a_problem_stays_on_the_panel_until_it_is_read() {
        let (_, voice) = at_desk(Mode::Talk, |desk| {
            desk.event(Event::Failed("No microphone".into()));
            desk.rest();
        });
        assert!(voice.floating && voice.rested.is_none());
        assert_eq!(voice.problem.as_deref(), Some("No microphone"));
    }

    #[test]
    fn the_button_stops_listening_when_nobody_speaks() {
        let (_, voice) = at_desk(Mode::Talk, |desk| desk.press());
        assert!(matches!(voice.mode, Mode::Off));
        assert!(voice.floating);
    }

    #[test]
    fn typing_turns_the_microphone_off() {
        let (_, voice) = at_desk(Mode::Talk, |desk| desk.write(true));
        assert!(voice.typing && matches!(voice.mode, Mode::Off));
    }

    #[test]
    fn a_typed_question_is_answered_aloud_unless_the_speaker_is_off() {
        for on in [true, false] {
            let (followed, voice) = at_desk(Mode::Off, |desk| {
                desk.state.write().settings.speak_answers = on;
                desk.typed("Tell me a story about a lighthouse");
                desk.voice.following().is_some()
            });
            assert_eq!(followed, on, "speaker on: {on}");
            assert!(matches!(voice.mode, Mode::Off), "typing never opens the microphone");
        }
    }

    #[test]
    fn typed_orders_run_at_once_like_spoken_ones() {
        let (out, voice) = at_desk(Mode::Off, |desk| {
            desk.state.write().settings.speak_answers = false;
            desk.typed("what time is it");
            std::mem::take(&mut desk.out)
        });
        assert!(!voice.noted.is_empty(), "the time is shown");
        assert!(voice.reply.is_none() && !out.contains(&Effect::Asked), "no model was needed");
    }

    #[test]
    fn follow_ups_about_a_screen_work_in_any_language() {
        let (_, _) = at_desk(Mode::Off, |desk| {
            assert!(matches!(desk.looks("What is on this screen?"), Some((Glance::Look, true))));
            for follow in ["And the second one?", "और नीचे क्या लिखा है؟", "¿Y cuánto cuesta?", "وماذا عن الثاني؟"] {
                desk.voice.screen = None;
                assert!(desk.looks(follow).is_none(), "{follow}");
                desk.voice.screen = Some("Safari".into());
                assert!(matches!(desk.looks(follow), Some((Glance::Look, false))), "{follow}");
            }
        });
    }
}
