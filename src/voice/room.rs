use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use sherpa_onnx::{GenerationConfig, OfflineTts};

use super::audio::{Kind, Levels, Queue, RATE, play, resampled};
use super::listen::Input;
use super::{Mode, Stage, Voice, speak};
use crate::assistant::Desk;
use crate::chat::Chat;
use crate::llm::scripted;
use crate::state::{OrrynState, SharedState};

pub const BEAT: usize = 320;

pub struct Hum {
    level: f32,
    seed: u32,
    low: f32,
}

impl Hum {
    pub fn new(level: f32) -> Self {
        Self { level, seed: 7, low: 0.0 }
    }

    pub fn next(&mut self) -> f32 {
        const SOFTER: f32 = 0.9;
        const EVEN: f32 = 0.0662;
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.low = self.low * SOFTER + (self.seed as f32 / u32::MAX as f32 - 0.5) * (1.0 - SOFTER);
        self.low * self.level / EVEN
    }
}

pub struct Air {
    pub leak: f32,
    pub hum: Hum,
    late: VecDeque<f32>,
}

impl Air {
    pub fn new(leak: f32, delay_ms: usize) -> Self {
        Self { leak, hum: Hum::new(0.0006), late: vec![0.0; RATE as usize * delay_ms / 1000].into() }
    }

    pub fn carry(&mut self, played: &[f32], person: &mut VecDeque<f32>) -> Vec<f32> {
        self.late.extend(played);
        (0..played.len())
            .map(|_| {
                let echo = self.late.pop_front().unwrap_or(0.0) * self.leak;
                person.pop_front().unwrap_or(0.0) + echo + self.hum.next()
            })
            .collect()
    }
}

struct Room {
    person: VecDeque<f32>,
    air: Air,
}

static ROOM: Mutex<Option<Room>> = Mutex::new(None);

pub struct Sound {
    kind: Kind,
    over: Arc<AtomicBool>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Release);
    }
}

impl Sound {
    pub fn still() -> Self {
        Self { kind: Kind::Microphone, over: Arc::default() }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn rate(&self) -> i32 {
        if self.kind.speaks() { RATE } else { 0 }
    }

    pub fn stale(&self) -> bool {
        false
    }

    pub fn open(kind: Kind, heard: Sender<Input>, queue: Arc<Mutex<Queue>>, levels: Levels) -> Result<Self, String> {
        if ROOM.lock().is_none() {
            return Err("There is no room to listen in".into());
        }
        let over = Arc::new(AtomicBool::new(false));
        let done = over.clone();
        std::thread::spawn(move || {
            let began = Instant::now();
            let mut beats = 0;
            while !done.load(Ordering::Acquire) {
                let mut out = [0.0; BEAT];
                if kind.speaks() {
                    play(&queue, &levels, &mut out, RATE);
                }
                if kind.hears() {
                    let mut room = ROOM.lock();
                    let Some(Room { person, air }) = room.as_mut() else { return };
                    if heard.send(Input::Sound(air.carry(&out, person), Instant::now())).is_err() {
                        return;
                    }
                }
                beats += 1;
                let due = Duration::from_millis(beats * 20);
                std::thread::sleep(due.saturating_sub(began.elapsed()));
            }
        });
        Ok(Self { kind, over })
    }
}

pub fn spoken(tts: &OfflineTts, text: &str, voice: i32) -> Vec<f32> {
    let config = GenerationConfig {
        sid: voice,
        speed: 1.0,
        num_steps: 5,
        extra: Some([("lang".to_string(), serde_json::json!("en"))].into()),
        ..Default::default()
    };
    let made = tts.generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>).expect("speech");
    resampled(made.samples(), made.sample_rate(), RATE)
}

struct Talk {
    state: SharedState,
    chat: Chat,
    voice: Voice,
}

impl Talk {
    fn step(&mut self) -> Stage {
        self.chat.sync(&self.state);
        let mut desk = Desk {
            voice: &mut self.voice,
            chat: &mut self.chat,
            state: &self.state,
            wake: Arc::new(|| {}),
            out: Vec::new(),
        };
        desk.drive();
        let look = desk.sight().look();
        std::thread::sleep(Duration::from_millis(20));
        look.stage
    }

    fn until(&mut self, what: &str, most: u64, mut done: impl FnMut(&Self, Stage) -> bool) {
        let since = Instant::now();
        loop {
            let stage = self.step();
            if done(self, stage) {
                return;
            }
            assert!(since.elapsed() < Duration::from_secs(most), "{what} did not happen: {:?}", self.asked());
        }
    }

    fn wait(&mut self, ms: u64) {
        let since = Instant::now();
        while since.elapsed() < Duration::from_millis(ms) {
            self.step();
        }
    }

    fn say(&mut self, sound: &[f32]) {
        if let Some(room) = ROOM.lock().as_mut() {
            room.person.extend(sound);
        }
    }

    fn asked(&self) -> Vec<&str> {
        self.chat.messages.iter().filter(|message| message.user).map(|message| message.body.as_str()).collect()
    }
}

fn talk_through(leak: f32) {
    let drowned = leak > 0.5;
    let turns = [
        (
            "What is the capital of France?",
            "The capital of France is Paris. It lies on the river Seine and is home to about two million people.",
        ),
        (
            "And how many people live in Tokyo?",
            "About fourteen million people live in Tokyo. It is one of the largest cities in the world. Many more live in the towns around it.",
        ),
        ("Wait, tell me about Berlin instead.", "Berlin is the capital of Germany. It has nearly four million people."),
        (
            "Tell me something about the moon.",
            "The moon goes around the earth once a month. It is about four hundred thousand kilometres away.",
        ),
    ];
    let turns: Vec<_> = turns.iter().enumerate().filter(|(at, _)| !(drowned && *at == 2)).map(|(_, turn)| *turn).collect();
    let (asks, replies): (Vec<&str>, Vec<&str>) = turns.iter().copied().unzip();
    let tts = speak::load().expect("the voice files");
    let sounds: Vec<Vec<f32>> = asks.iter().map(|text| spoken(&tts, text, 6)).collect();
    *ROOM.lock() = Some(Room { person: VecDeque::new(), air: Air::new(leak, 120) });
    let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
    let _model = scripted::install(&state, &replies);
    let chat = Chat::restore(&state);
    let mut talk = Talk { state, chat, voice: Voice::default() };
    talk.voice.open = true;
    talk.voice.listen(Mode::Talk, &(Arc::new(|| {}) as crate::agent::Wake));
    talk.wait(4000);
    for (at, sound) in sounds.iter().enumerate() {
        talk.say(sound);
        talk.until("the question", 20, |talk, _| talk.asked().len() > at);
        talk.until("the answer", 20, |_, stage| stage == Stage::Speaking);
        if at == 1 && !drowned {
            talk.wait(2500);
        } else {
            talk.until("the end of the answer", 30, |_, stage| stage == Stage::Listening);
            talk.wait(500);
        }
    }
    let asked = talk.asked();
    assert_eq!(asked.len(), turns.len(), "leak {leak}: {asked:?}");
    talk.voice.let_go();
    *ROOM.lock() = None;
    std::thread::sleep(Duration::from_secs(1));
}

#[test]
#[ignore = "needs the voice files on this computer"]
fn a_talk_goes_on_when_the_speaker_is_heard_in_the_microphone() {
    talk_through(0.12);
}

#[test]
#[ignore = "needs the voice files on this computer"]
fn a_talk_goes_on_when_the_speaker_drowns_the_person() {
    talk_through(0.6);
}

#[test]
#[ignore = "needs the voice files on this computer"]
fn what_is_said_right_after_the_name_is_done() {
    let tts = speak::load().expect("the voice files");
    let turns = [
        (vec!["Hey Orryn, tell me about the capital of France."], "capital of france"),
        (vec!["Hi Orryn.", "How many people live in Tokyo?"], "live in tokyo"),
        (vec!["Hey Orryn, write a short message to my brother."], "message to my brother"),
    ];
    for ((hum, voice), (texts, wanted)) in [(0.0006, 6), (0.002, 1), (0.006, 3)].into_iter().zip(turns) {
        let mut air = Air::new(0.0, 40);
        air.hum = Hum::new(hum);
        *ROOM.lock() = Some(Room { person: VecDeque::new(), air });
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        state.write().settings.hey_orryn = true;
        let _model = scripted::install(&state, &["Fine."]);
        let chat = Chat::restore(&state);
        let mut talk = Talk { state, chat, voice: Voice::default() };
        talk.until("listening for the name", 5, |talk, _| talk.voice.mode == Mode::Wake);
        talk.wait(3000);
        let sound: Vec<f32> = texts
            .iter()
            .flat_map(|text| spoken(&tts, text, voice).into_iter().chain(vec![0.0; RATE as usize]))
            .collect();
        for _ in 0..3 {
            if talk.voice.mode == Mode::Wake {
                talk.say(&sound);
                talk.wait(sound.len() as u64 * 1000 / RATE as u64);
            }
        }
        talk.until(wanted, 15, |talk, _| !talk.asked().is_empty());
        let asked = talk.asked()[0].to_lowercase();
        assert!(asked.contains(wanted) && !asked.contains("hey"), "in a room at {hum}: {asked}");
        talk.voice.let_go();
        *ROOM.lock() = None;
        std::thread::sleep(Duration::from_millis(600));
    }
}
