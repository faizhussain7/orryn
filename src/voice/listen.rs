use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OnlineStream, VadModelConfig, VoiceActivityDetector,
};

use super::Sound;
use super::audio::{Kind, Levels, RATE};
use super::echo::Echo;
use super::ears::{Ears, Heard, Home};
use super::orders;
use super::router::{self, Quick};
use super::speak::Mouth;
use super::{Event, models};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Hold,
    Talk,
    Wake,
}

pub enum Input {
    Sound(Vec<f32>, Instant),
    Mode(Mode),
    Finish,
    Speaker,
}

const fn span(ms: usize) -> usize {
    RATE as usize * ms / 1000
}

const BEFORE: usize = span(400);
const NEAR: usize = span(160);
const START: usize = span(90);
const START_OVER: usize = span(260);
const EARLY: usize = span(240);
const END_QUICK: usize = span(350);
const END_ASKED: usize = span(500);
const END: usize = span(1100);
const END_OPEN: usize = span(1700);
const LATER: usize = span(160);
const ECHO: Duration = Duration::from_millis(300);
const PART: usize = span(600);
const PART_MOST: usize = span(12_000);
const MOST: usize = span(28_000);
const UNLOAD: Duration = Duration::from_secs(180);
const SILENCE: Duration = Duration::from_secs(90);

const CALLS: [(&str, &[&str]); 4] = [
    ("#0.08", &["HH EY1", "HH EY2", "HH EY0", "HH EH1", "HH AE1", "HH IY1", "HH EY1 Y"]),
    ("#0.1", &["HH AY1", "HH AY2", "HH AY0"]),
    ("#0.1", &["HH AH0 L OW1", "HH EH0 L OW1", "HH EH1 L OW0"]),
    ("#0.25", &["OW2 K EY1", "OW1 K EY1", "OW0 K EY1"]),
];
const NAMES: [(&[&str], &[&str]); 2] = [
    (&["AO1", "AO0", "OW1", "AA1", "AO2"], &["IH0", "AH0", "IH1", "IY0", "IH2"]),
    (&["AO1", "OW1", "ER0", "AO0", "UH1"], &["AY1", "EH0", "EH1"]),
];

fn phrases() -> String {
    let mut all = String::new();
    for (least, calls) in CALLS {
        for call in calls {
            for (starts, ends) in NAMES {
                for (start, end) in starts.iter().flat_map(|start| ends.iter().map(move |end| (start, end))) {
                    all.push_str(&format!("{call} {start} R {end} N {least} @ORRYN\n"));
                }
            }
        }
    }
    all
}

pub trait Hears {
    fn write(&mut self, samples: &[f32], home: &Home) -> Heard;
    fn talking(&self, samples: &[f32]) -> bool;
    fn rest(&self);
}

struct Hearing {
    ears: Ears,
    speech: VoiceActivityDetector,
}

pub fn hearing() -> Option<Box<dyn Hears>> {
    Hearing::load().map(|hearing| Box::new(hearing) as Box<dyn Hears>)
}

impl Hearing {
    fn load() -> Option<Self> {
        let mut speech = VadModelConfig {
            sample_rate: RATE,
            num_threads: 1,
            ..Default::default()
        };
        speech.silero_vad.model = Some(models::speech().display().to_string());
        speech.silero_vad.threshold = 0.5;
        speech.silero_vad.min_silence_duration = 0.1;
        speech.silero_vad.min_speech_duration = 0.05;
        speech.silero_vad.window_size = 512;
        speech.silero_vad.max_speech_duration = 60.0;
        Some(Self {
            ears: Ears::load()?,
            speech: VoiceActivityDetector::create(&speech, 60.0)?,
        })
    }

}

impl Hears for Hearing {
    fn write(&mut self, samples: &[f32], home: &Home) -> Heard {
        self.ears.write(samples, home)
    }

    fn talking(&self, samples: &[f32]) -> bool {
        self.speech.accept_waveform(samples);
        while !self.speech.is_empty() {
            self.speech.pop();
        }
        self.speech.detected()
    }

    fn rest(&self) {
        self.speech.reset();
    }
}

struct Lift {
    loud: f32,
    gain: f32,
    voiced: usize,
    quiet: usize,
}

impl Default for Lift {
    fn default() -> Self {
        Self { loud: 0.0, gain: 1.0, voiced: 0, quiet: 0 }
    }
}

impl Lift {
    const BEAT: usize = span(20);

    fn raise(&mut self, beat: &[f32]) -> Vec<f32> {
        const FADES: f32 = 0.985;
        const WANTED: f32 = 0.09;
        const MOST: f32 = 24.0;
        const SPEECH: f32 = 0.016;
        const BREATH: usize = span(300);
        let strength = (beat.iter().map(|one| one * one).sum::<f32>() / beat.len().max(1) as f32).sqrt();
        self.loud = strength.max(self.loud * FADES);
        let gain = (WANTED / self.loud.max(1e-6)).clamp(1.0, MOST);
        if strength * gain <= SPEECH {
            self.quiet += beat.len();
        } else {
            if self.quiet >= BREATH {
                (self.voiced, self.quiet) = (0, 0);
            }
            self.voiced += self.quiet + beat.len();
            self.quiet = 0;
        }
        let from = std::mem::replace(&mut self.gain, gain);
        let step = (gain - from) / beat.len().max(1) as f32;
        beat.iter().zip(0u16..).map(|(one, at)| (one * (from + step * f32::from(at))).clamp(-1.0, 1.0)).collect()
    }

    fn on_its_own(&self) -> bool {
        (span(360)..=span(1300)).contains(&self.voiced)
    }
}

struct Spotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
    lift: Lift,
    rest: Vec<f32>,
}

impl Spotter {
    fn load() -> Option<Self> {
        let folder = models::wake();
        let file = |name: &str| {
            Some(
                folder
                    .join(format!("{name}-epoch-13-avg-2-chunk-16-left-64{}.onnx", if name == "decoder" { "" } else { ".int8" }))
                    .display()
                    .to_string(),
            )
        };
        let mut config = KeywordSpotterConfig::default();
        config.model_config.transducer.encoder = file("encoder");
        config.model_config.transducer.decoder = file("decoder");
        config.model_config.transducer.joiner = file("joiner");
        config.model_config.tokens = Some(folder.join("tokens.txt").display().to_string());
        config.model_config.num_threads = 1;
        config.max_active_paths = 8;
        config.keywords_score = 2.0;
        config.keywords_threshold = 0.1;
        config.keywords_buf = Some(phrases());
        let spotter = KeywordSpotter::create(&config)?;
        let stream = spotter.create_stream();
        Some(Self { spotter, stream, lift: Lift::default(), rest: Vec::new() })
    }

    fn heard(&mut self, samples: &[f32]) -> bool {
        self.rest.extend(samples);
        let whole = self.rest.len() / Lift::BEAT * Lift::BEAT;
        let ready: Vec<f32> = self.rest.drain(..whole).collect();
        ready.chunks(Lift::BEAT).any(|beat| {
            let raised = self.lift.raise(beat);
            self.stream.accept_waveform(RATE, &raised);
            self.called()
        })
    }

    fn called(&self) -> bool {
        let mut called = false;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            if self.spotter.get_result(&self.stream).is_some_and(|found| !found.keyword.is_empty()) {
                self.spotter.reset(&self.stream);
                called |= self.lift.on_its_own();
            }
        }
        called
    }
}

#[derive(Default)]
struct Clip {
    before: VecDeque<f32>,
    samples: Vec<f32>,
    speaking: bool,
    rising: usize,
    voiced: usize,
    quiet: usize,
    early: Option<Early>,
    over: Option<Over>,
    read: usize,
}

struct Over {
    said: String,
    since: Instant,
    later: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Worth {
    Words,
    Noise,
    Own,
}

#[derive(Default)]
struct Floor {
    clip: Clip,
    echo: Echo,
    cost: Duration,
}

struct Early {
    heard: Heard,
    quick: Option<Quick>,
    end: usize,
}

impl Early {
    fn new(heard: Heard, quick: Option<Quick>) -> Self {
        let end = if quick.is_some() && router::brief(&heard.text) {
            END_QUICK
        } else if orders::unfinished(&heard.text, heard.code) {
            END_OPEN
        } else if heard.text.trim_end().ends_with(['?', '？', '؟']) {
            END_ASKED
        } else {
            END
        };
        Self { heard, quick, end }
    }
}

pub enum Step {
    Wait,
    Began,
    Pause,
    Ended,
}

impl Clip {
    fn due(&self, cost: Duration) -> bool {
        let gap = PART.max(span(cost.as_millis() as usize * 5));
        self.samples.len() <= PART_MOST && self.samples.len() >= self.read + gap
    }

    fn worth(&self, heard: &Heard, quick: bool) -> Worth {
        if heard.text.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return Worth::Noise;
        }
        match &self.over {
            Some(over) if router::repeats(&heard.text, &over.said) => Worth::Own,
            Some(over) if over.later < LATER && !quick => Worth::Noise,
            _ => Worth::Words,
        }
    }

    fn add(&mut self, samples: &[f32], at: Instant, talking: bool, over: bool, hold: bool) -> Step {
        if !self.speaking {
            let count = samples.len();
            self.voiced = match talking {
                true => self.voiced + count,
                false if over => self.voiced.saturating_sub(count / 2),
                false => 0,
            };
            self.rising = if self.voiced > 0 { self.rising + count } else { 0 };
            self.before.extend(samples);
            let started = self.voiced >= if over { START_OVER } else { START };
            let kept = self.rising + if started && over { NEAR } else { BEFORE };
            self.before.drain(..self.before.len().saturating_sub(kept));
            if !started {
                return Step::Wait;
            }
            self.speaking = true;
            self.samples = self.before.drain(..).collect();
            return Step::Began;
        }
        if let Some(over) = self.over.as_mut().filter(|over| talking && at > over.since + ECHO) {
            over.later += samples.len();
        }
        self.samples.extend(samples);
        if talking {
            self.quiet = 0;
            self.early = None;
        } else {
            self.quiet += samples.len();
        }
        if self.samples.len() >= MOST {
            return Step::Ended;
        }
        if hold {
            return Step::Wait;
        }
        match &self.early {
            None if self.quiet >= EARLY => Step::Pause,
            Some(early) if self.quiet >= early.end => Step::Ended,
            Some(_) => Step::Wait,
            None => Step::Wait,
        }
    }
}

pub struct Listener {
    pub input: Receiver<Input>,
    pub back: Sender<Input>,
    pub tell: Sender<Event>,
    pub wake: crate::agent::Wake,
    pub mouth: Mouth,
    pub levels: Levels,
    pub home: Arc<Mutex<Home>>,
    pub hearing: fn() -> Option<Box<dyn Hears>>,
    pub apart: bool,
    pub token: u64,
}

static ROOM: Mutex<()> = Mutex::new(());

impl Listener {
    fn say(&self, event: Event) {
        let _ = self.tell.send(event);
        (self.wake)();
    }

    fn write(&self, ears: &mut dyn Hears, samples: &[f32]) -> Heard {
        const LEAST: usize = span(100);
        if samples.len() < LEAST {
            return Heard::default();
        }
        let home = self.home.lock().clone();
        ears.write(samples, &home)
    }

    fn open(&self, kind: Kind) -> Option<Sound> {
        use crate::platform::permissions;
        if kind == Kind::Both
            && !cfg!(test)
            && !permissions::check("microphone")
            && !permissions::request("microphone")
        {
            self.say(Event::Failed(
                "Allow the microphone for Orryn, then tap the microphone again".into(),
            ));
            return None;
        }
        match Sound::open(
            kind,
            self.back.clone(),
            self.mouth.queue.clone(),
            self.levels.clone(),
        ) {
            Ok(sound) => {
                let rate = sound.rate();
                if rate > 0 {
                    self.mouth.queue.lock().tune(rate);
                }
                self.mouth.rate.store(rate, Ordering::Release);
                Some(sound)
            }
            Err(problem) => {
                self.say(Event::Failed(problem));
                None
            }
        }
    }

    pub fn run(self) {
        const LINGER: Duration = Duration::from_secs(2);
        let _room = ROOM.lock();
        let mut sound: Option<Sound> = None;
        let mut ears: Option<Box<dyn Hears>> = None;
        let mut spotter: Option<Spotter> = None;
        let mut mode = Mode::Off;
        let mut floor = Floor::default();
        let mut used = Instant::now();
        let mut spoke: Option<Instant> = None;
        let mut checked = Instant::now();
        loop {
            let input = match self.input.recv_timeout(Duration::from_millis(250)) {
                Ok(input) => Some(input),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if !super::owned(self.token) {
                return;
            }
            let speaking = self.mouth.queue.lock().speaking();
            if speaking
                || self.mouth.busy.load(Ordering::Acquire)
                || self.mouth.waiting.load(Ordering::Acquire) > 0
            {
                used = Instant::now();
                spoke = Some(used);
            } else if self.mouth.thinking.load(Ordering::Acquire) {
                used = Instant::now();
            }
            let resting = matches!(mode, Mode::Wake | Mode::Off) && used.elapsed() > LINGER;
            if resting && !matches!(input, Some(Input::Mode(_) | Input::Speaker)) && !self.apart && super::AWAY.load(Ordering::Acquire) {
                super::give_up(self.token);
                return;
            }
            let heard = match input {
                Some(Input::Mode(next)) => {
                    mode = next;
                    floor.clip = Clip::default();
                    self.mouth.queue.lock().hold(false);
                    used = Instant::now();
                    self.levels.rest();
                    None
                }
                Some(Input::Speaker) => {
                    spoke = Some(Instant::now());
                    None
                }
                Some(Input::Finish) => {
                    if mode == Mode::Hold {
                        mode = Mode::Off;
                        spoke = Some(Instant::now());
                        self.end(ears.as_deref_mut(), &mut floor);
                    } else if mode == Mode::Talk {
                        self.end(ears.as_deref_mut(), &mut floor);
                    }
                    None
                }
                Some(Input::Sound(samples, at)) => Some((samples, at)),
                None => None,
            };

            let need = match mode {
                Mode::Hold | Mode::Talk => Some(Kind::Both),
                _ if spoke.is_some_and(|at| at.elapsed() < LINGER) => Some(Kind::Speaker),
                Mode::Wake => Some(Kind::Microphone),
                Mode::Off => None,
            };
            if checked.elapsed() > LINGER {
                checked = Instant::now();
                if sound.as_ref().is_some_and(Sound::stale) {
                    sound = None;
                }
            }
            if sound.as_ref().map(Sound::kind) != need {
                sound = None;
                self.mouth.rate.store(0, Ordering::Release);
                self.levels.rest();
                if let Some(kind) = need {
                    floor.echo = Echo::default();
                    sound = self.open(kind);
                    if sound.is_none() {
                        mode = Mode::Off;
                        spoke = None;
                    }
                }
            }
            let loaded = match mode {
                Mode::Hold | Mode::Talk => {
                    if ears.is_none() {
                        ears = (self.hearing)();
                    }
                    ears.is_some()
                }
                Mode::Wake => {
                    ears = None;
                    if spotter.is_none() {
                        spotter = Spotter::load();
                    }
                    spotter.is_some()
                }
                Mode::Off => true,
            };
            if !loaded {
                mode = Mode::Off;
                self.say(Event::Failed(
                    "The voice files could not be opened. Remove them in Settings and download them again".into(),
                ));
            }

            let Some((samples, at)) = heard else {
                if mode == Mode::Off && used.elapsed() > UNLOAD {
                    ears = None;
                    spotter = None;
                }
                continue;
            };
            match (mode, ears.as_deref_mut(), &mut spotter) {
                (Mode::Wake, _, Some(spotter)) if !speaking => {
                    if spotter.heard(&samples) {
                        mode = Mode::Off;
                        spoke = Some(Instant::now());
                        self.say(Event::Woke);
                    }
                }
                (Mode::Hold | Mode::Talk, Some(ears), _) => {
                    if self.hear(ears, &mut floor, &samples, at, mode == Mode::Hold) {
                        used = Instant::now();
                    }
                    if mode == Mode::Talk && used.elapsed() > SILENCE {
                        mode = Mode::Off;
                        self.say(Event::Silence);
                    }
                }
                _ => {}
            }
        }
    }

    fn hear(
        &self,
        ears: &mut (dyn Hears + 'static),
        floor: &mut Floor,
        samples: &[f32],
        at: Instant,
        hold: bool,
    ) -> bool {
        let (played, speaking) = {
            let queue = self.mouth.queue.lock();
            (queue.loudest(at), queue.speaking())
        };
        if !speaking {
            self.levels.show(samples, RATE as f32);
        }
        let Floor { clip, echo, cost } = floor;
        let talking = ears.talking(samples);
        let person = if clip.speaking { talking } else { echo.person(samples, played, talking) };
        let over = played > 0.0;
        match clip.add(samples, at, person, over, hold) {
            Step::Wait => {
                if clip.speaking && person && clip.due(*cost) {
                    let began = Instant::now();
                    clip.read = clip.samples.len();
                    let part = self.write(ears, &clip.samples);
                    *cost = began.elapsed();
                    self.say(Event::Part(part.text));
                }
            }
            Step::Began => {
                let mut queue = self.mouth.queue.lock();
                clip.over = (over && !hold).then(|| Over {
                    said: queue.recently(),
                    since: Instant::now().max(at),
                    later: 0,
                });
                queue.hold(true);
                drop(queue);
                self.say(Event::Began);
            }
            Step::Pause => {
                let heard = self.write(ears, &clip.samples);
                let quick = router::quick(&heard.text, heard.code);
                let worth = clip.worth(&heard, quick.is_some());
                let words = heard.text.clone();
                let known = quick.is_some();
                clip.early = Some(Early::new(heard, quick));
                if worth != Worth::Words {
                    self.end(Some(ears), floor);
                } else if !known {
                    self.say(Event::Pause(words));
                }
            }
            Step::Ended => self.end(Some(ears), floor),
        }
        person
    }

    fn end(&self, ears: Option<&mut (dyn Hears + 'static)>, floor: &mut Floor) {
        let clip = std::mem::take(&mut floor.clip);
        let (Some(ears), true) = (ears, clip.speaking) else {
            return self.nothing();
        };
        ears.rest();
        let (heard, quick) = match &clip.early {
            Some(early) => (early.heard.clone(), early.quick.clone()),
            None => {
                let heard = self.write(ears, &clip.samples);
                let quick = router::quick(&heard.text, heard.code);
                (heard, quick)
            }
        };
        let worth = clip.worth(&heard, quick.is_some());
        if worth == Worth::Words {
            floor.echo.understood();
            return self.say(Event::Heard(heard, quick));
        }
        if clip.over.is_some() {
            floor.echo.mistook(worth == Worth::Own);
        }
        self.nothing();
    }

    fn nothing(&self) {
        self.mouth.queue.lock().hold(false);
        self.say(Event::Nothing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = span(20);

    fn heard(text: &str) -> Heard {
        Heard { text: text.into(), code: "en", sure: true }
    }

    fn feed(clip: &mut Clip, ms: usize, talking: bool, over: bool) -> (usize, Option<&'static str>) {
        for at in 0..ms / 20 {
            let name = match clip.add(&[0.1; FRAME], Instant::now(), talking, over, false) {
                Step::Wait => continue,
                Step::Began => "began",
                Step::Pause => "pause",
                Step::Ended => "ended",
            };
            return ((at + 1) * 20, Some(name));
        }
        (ms, None)
    }

    fn tone(ms: usize, strength: f32) -> Vec<f32> {
        (0..span(ms)).map(|at| strength * (at as f32 * 0.2).sin()).collect()
    }

    fn raised(lift: &mut Lift, sound: &[f32]) -> f32 {
        let out: Vec<f32> = sound.chunks(Lift::BEAT).flat_map(|beat| lift.raise(beat)).collect();
        out[out.len() / 2..].iter().fold(0.0, |most, one| one.abs().max(most))
    }

    #[test]
    fn a_far_voice_reaches_the_name_listener_as_loud_as_a_near_one() {
        let near = raised(&mut Lift::default(), &tone(600, 0.12));
        for strength in [0.06, 0.02, 0.008] {
            let far = raised(&mut Lift::default(), &tone(600, strength));
            assert!((far - near).abs() < 0.03, "{strength}: {far} next to {near}");
        }
        assert!(raised(&mut Lift::default(), &tone(600, 0.9)) <= 0.9, "a loud voice is left alone");
    }

    #[test]
    fn the_name_counts_only_when_it_is_said_on_its_own() {
        let after = |sounds: &[(usize, f32)]| {
            let mut lift = Lift::default();
            for (ms, strength) in sounds {
                raised(&mut lift, &tone(*ms, *strength));
            }
            lift.on_its_own()
        };
        assert!(after(&[(1000, 0.0), (700, 0.05), (200, 0.0)]));
        assert!(after(&[(4000, 0.05), (500, 0.0), (700, 0.05)]), "a breath starts a new call");
        assert!(!after(&[(1000, 0.0), (3000, 0.05)]), "inside a long sentence");
        assert!(!after(&[(1000, 0.0), (120, 0.05)]), "a knock");
    }

    #[test]
    #[ignore = "needs the voice files on this computer"]
    fn the_name_is_heard_from_every_voice_near_and_far() {
        let tts = super::super::speak::load().expect("the voice files");
        let mut spotter = Spotter::load().expect("the voice files");
        let mut woke = |text: &str, sid: i32, strength: f32| {
            let config = sherpa_onnx::GenerationConfig {
                sid,
                speed: 1.0,
                num_steps: 4,
                extra: Some([("lang".to_string(), serde_json::json!("en"))].into()),
                ..Default::default()
            };
            let made = tts.generate_with_config(text, &config, None::<fn(&[f32], f32) -> bool>).expect("speech");
            let said = super::super::audio::resampled(made.samples(), made.sample_rate(), RATE);
            let mut sound = vec![0.0; span(1000)];
            sound.extend(said.iter().map(|one| one * strength));
            sound.extend(vec![0.0; span(1000)]);
            sound.chunks(100).filter(|part| spotter.heard(part)).count() > 0
        };
        for call in ["Hey Orryn", "Hi Orryn", "Hello Orryn"] {
            for strength in [0.6, 0.03] {
                let heard = (0..10).filter(|voice| woke(call, *voice, strength)).count();
                assert!(heard >= 8, "{call} at {strength}: {heard} of 10 voices");
            }
        }
        for talk in [
            "Can you send me the report before lunch? I will read it on the train and call you back.",
            "We walked along the river, had a coffee and went home before it started to rain.",
            "Hey, are you coming to the party on Friday?",
            "Hi there, how was your day?",
        ] {
            let woken = (0..10).filter(|voice| woke(talk, *voice, 0.6)).count();
            assert!(woken <= 1, "{talk}: {woken} of 10 voices");
        }
    }

    #[test]
    fn a_pause_is_not_the_end_but_silence_is() {
        let mut clip = Clip::default();
        assert_eq!(feed(&mut clip, 1000, false, false).1, None);
        assert_eq!(feed(&mut clip, 500, true, false).1, Some("began"));
        feed(&mut clip, 600, true, false);
        assert_eq!(feed(&mut clip, 400, false, false).1, Some("pause"));
        clip.early = Some(Early::new(heard("what is it"), None));
        assert_eq!(feed(&mut clip, 300, false, false).1, None, "still inside a normal pause");
        assert_eq!(feed(&mut clip, 200, true, false).1, None);
        assert!(clip.early.is_none(), "speech goes on, so the early text is thrown away");
        assert_eq!(feed(&mut clip, 400, false, false).1, Some("pause"));
        clip.early = Some(Early::new(heard("what is the capital of france"), None));
        assert_eq!(feed(&mut clip, 900, false, false).1, Some("ended"));
    }

    #[test]
    fn a_question_mark_in_any_script_ends_the_wait_sooner() {
        for (text, end) in [
            ("What is the capital of France?", END_ASKED),
            ("ما هي عاصمة فرنسا؟", END_ASKED),
            ("フランスの首都はどこですか？", END_ASKED),
            ("I was thinking about a trip.", END),
        ] {
            assert_eq!(Early::new(heard(text), None).end, end, "{text}");
        }
    }

    #[test]
    fn a_known_command_ends_sooner() {
        let mut clip = Clip::default();
        feed(&mut clip, 200, true, false);
        feed(&mut clip, 500, true, false);
        let (pause, _) = feed(&mut clip, 400, false, false);
        clip.early = Some(Early::new(heard("what time is it"), Some(Quick::Time("en"))));
        let (rest, step) = feed(&mut clip, 900, false, false);
        assert_eq!(step, Some("ended"));
        assert!(pause + rest <= 400, "{pause} + {rest}");
    }

    #[test]
    fn a_sentence_left_hanging_gets_more_time() {
        let mut clip = Clip::default();
        feed(&mut clip, 200, true, false);
        feed(&mut clip, 500, true, false);
        feed(&mut clip, 400, false, false);
        clip.early = Some(Early::new(heard("tell me about the"), None));
        assert_eq!(feed(&mut clip, 1000, false, false).1, None);
        assert_eq!(feed(&mut clip, 900, false, false).1, Some("ended"));
    }

    #[test]
    fn a_cough_does_not_interrupt_but_speech_does_within_a_third_of_a_second() {
        let mut clip = Clip::default();
        assert_eq!(feed(&mut clip, 140, true, true).1, None);
        feed(&mut clip, 60, false, true);
        let (after, step) = feed(&mut clip, 600, true, true);
        assert_eq!(step, Some("began"));
        assert!(after <= 330, "{after}");
        assert!(clip.samples.len() >= START_OVER, "the first words are kept");
    }

    const OWN: f32 = 900.0;
    const PERSON: f32 = 300.0;
    const ANSWER: [&str; 3] = [
        "Paris is the capital of France.",
        "It is also the largest city in the country.",
        "About two million people live there.",
    ];

    fn sound(tone: f32, ms: usize, level: f32) -> Vec<f32> {
        (0..span(ms))
            .map(|at| {
                let time = at as f32 / RATE as f32;
                let syllable = 0.35 + 0.65 * (std::f32::consts::PI * 4.0 * time).sin().abs();
                level * syllable * (std::f32::consts::TAU * tone * time).sin()
            })
            .collect()
    }

    fn part(samples: &[f32], tone: f32) -> f32 {
        let turn = 2.0 * (std::f32::consts::TAU * tone / RATE as f32).cos();
        let (one, two) = samples.iter().fold((0.0, 0.0), |(one, two), sample| (sample + turn * one - two, one));
        (one * one + two * two - turn * one * two).max(0.0).sqrt() / samples.len() as f32
    }

    struct Pretend;

    impl Hears for Pretend {
        fn write(&mut self, samples: &[f32], _: &Home) -> Heard {
            let (own, person) = (part(samples, OWN), part(samples, PERSON));
            heard(match person > own {
                _ if samples.len() < span(900) && person > own => "",
                true => "tell me about the moon",
                false => "the largest city",
            })
        }

        fn talking(&self, samples: &[f32]) -> bool {
            super::super::audio::loudness(samples) > 0.004
        }

        fn rest(&self) {}
    }

    struct Scene {
        listener: Listener,
        events: Receiver<Event>,
        floor: Floor,
        air: super::super::room::Air,
        person: VecDeque<f32>,
        now: Instant,
        questions: usize,
        noises: usize,
        silent: usize,
    }

    impl Scene {
        fn new(leak: f32, delay: usize) -> Self {
            let (back, input) = std::sync::mpsc::channel();
            let (tell, events) = std::sync::mpsc::channel();
            let listener = Listener {
                input,
                back,
                tell,
                wake: Arc::new(|| {}),
                mouth: super::super::fresh_mouth(),
                levels: Levels::default(),
                home: Arc::default(),
                hearing: || Some(Box::new(Pretend)),
                apart: false,
                token: 0,
            };
            Self {
                listener,
                events,
                floor: Floor::default(),
                air: super::super::room::Air::new(leak, delay),
                person: VecDeque::new(),
                now: Instant::now(),
                questions: 0,
                noises: 0,
                silent: 0,
            }
        }

        fn beat(&mut self) {
            let queue = &self.listener.mouth.queue;
            let mut out = [0.0; super::super::room::BEAT];
            queue.lock().fill(&mut out, self.now);
            self.silent = if out.iter().all(|sample| *sample == 0.0) { self.silent + 20 } else { 0 };
            let samples = self.air.carry(&out, &mut self.person);
            self.now += Duration::from_millis(20);
            self.listener.hear(&mut Pretend, &mut self.floor, &samples, self.now, false);
            for event in self.events.try_iter() {
                match event {
                    Event::Heard(heard, _) => {
                        assert_eq!(heard.text, "tell me about the moon", "it answered itself");
                        self.questions += 1;
                        let mut queue = queue.lock();
                        queue.cut();
                        queue.fresh(0);
                    }
                    Event::Nothing => self.noises += 1,
                    _ => {}
                }
            }
        }

        fn pass(&mut self, ms: usize) {
            (0..ms / 20).for_each(|_| self.beat());
        }

        fn answer(&mut self) {
            for text in ANSWER {
                self.listener.mouth.queue.lock().push(1, text.into(), sound(OWN, 2000, 0.3), RATE);
            }
        }

        fn say(&mut self, ms: usize) {
            self.person.extend(sound(PERSON, ms, 0.12));
        }

        fn finish(&mut self) {
            for _ in 0..1000 {
                if self.listener.mouth.queue.lock().is_empty() {
                    return;
                }
                self.beat();
            }
            panic!("the answer never ended");
        }
    }

    const ROOMS: [(f32, usize); 10] = [
        (0.0, 40),
        (0.02, 40),
        (0.05, 120),
        (0.12, 40),
        (0.12, 120),
        (0.12, 240),
        (0.3, 120),
        (0.6, 120),
        (0.6, 240),
        (1.5, 200),
    ];

    #[test]
    fn every_question_is_heard_and_none_is_its_own_voice() {
        for (leak, delay) in ROOMS {
            for gap in [60, 300, 1500] {
                let mut scene = Scene::new(leak, delay);
                scene.pass(500);
                for turn in 1..=4 {
                    scene.say(1600);
                    scene.pass(3000);
                    assert_eq!(scene.questions, turn, "leak {leak}, delay {delay}, gap {gap}");
                    scene.answer();
                    scene.finish();
                    scene.pass(gap);
                }
                assert_eq!(scene.questions, 4, "leak {leak}, delay {delay}, gap {gap}");
            }
        }
    }

    #[test]
    fn a_person_can_talk_over_an_answer() {
        for (leak, delay) in ROOMS.into_iter().filter(|(leak, _)| *leak < 0.2) {
            let mut scene = Scene::new(leak, delay);
            scene.pass(500);
            scene.answer();
            scene.pass(2500);
            scene.say(2000);
            let mut took = 0;
            while scene.silent < 40 && took < 2000 {
                scene.beat();
                took += 20;
            }
            assert!(took <= if leak < 0.1 { 400 } else { 800 }, "{took} ms, leak {leak}, delay {delay}");
            scene.pass(3000);
            assert_eq!(scene.questions, 1, "leak {leak}, delay {delay}");
        }
    }

    #[test]
    fn after_a_noise_or_a_louder_speaker_the_answer_goes_on_to_its_end() {
        for (leak, delay) in ROOMS {
            for louder in [false, true] {
                let mut scene = Scene::new(leak, delay);
                scene.pass(500);
                scene.answer();
                scene.pass(2500);
                if louder {
                    scene.air.leak = leak * 4.0 + 0.1;
                } else {
                    scene.say(340);
                }
                scene.finish();
                scene.pass(1500);
                assert_eq!(scene.questions, 0, "leak {leak}, delay {delay}, louder {louder}");
                assert!(scene.noises <= 2, "{} pauses, leak {leak}, delay {delay}, louder {louder}", scene.noises);
                assert!(!scene.listener.mouth.queue.lock().held());
                assert!(scene.listener.mouth.queue.lock().recently().ends_with(ANSWER[2]));
            }
        }
    }
}
