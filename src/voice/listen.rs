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
use super::net::Net;
use super::orders;
use super::router::{self, Quick};
use super::speak::Mouth;
use super::tongue::{Heard, Home, Letters};
use super::{Event, models};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Hold,
    Talk,
    Wake,
}

pub enum Input {
    Sound(Vec<f32>),
    Mode(Mode),
    Finish,
    Speaker,
}

const fn span(ms: usize) -> usize {
    RATE as usize * ms / 1000
}

const BEFORE: usize = span(400);
const START: usize = span(90);
const START_OVER: usize = span(260);
const EARLY: usize = span(240);
const END_QUICK: usize = span(350);
const END: usize = span(800);
const END_OPEN: usize = span(1700);
const DUCK: usize = span(60);
const PART: usize = span(600);
const PART_MOST: usize = span(12_000);
const MOST: usize = span(28_000);
const UNLOAD: Duration = Duration::from_secs(180);
pub const SILENCE: Duration = Duration::from_secs(45);

const PHRASE: &str = "HH EY1 AO1 R IH0 N @HEY_ORRYN\nHH EY1 AO1 R AH0 N @HEY_ORRYN\nHH EY1 AO1 R IH1 N @HEY_ORRYN\nHH EY1 AO0 R IH0 N @HEY_ORRYN\nHH EY1 AO0 R AH0 N @HEY_ORRYN\nHH EY1 AO0 R IH1 N @HEY_ORRYN\nHH EY1 OW1 R IH0 N @HEY_ORRYN\nHH EY1 OW1 R AH0 N @HEY_ORRYN\nHH EY1 OW1 R IH1 N @HEY_ORRYN\nHH EY1 AA1 R IH0 N @HEY_ORRYN\nHH EY1 AA1 R AH0 N @HEY_ORRYN\nHH EY1 AA1 R IH1 N @HEY_ORRYN\n";

pub struct Ears {
    net: Net,
    letters: Letters,
    speech: VoiceActivityDetector,
}

impl Ears {
    pub fn load() -> Option<Self> {
        let folder = models::hear();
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
            net: Net::load(&folder.join("model.int8.onnx"), 4)?,
            letters: Letters::load(&folder.join("tokens.txt"))?,
            speech: VoiceActivityDetector::create(&speech, 60.0)?,
        })
    }

    fn write(&self, samples: &[f32], home: &Home) -> Heard {
        const LEAST: usize = span(100);
        if samples.len() < LEAST {
            return Heard::default();
        }
        let size = samples.len() as f32;
        let middle = samples.iter().sum::<f32>() / size;
        let spread = samples.iter().map(|s| (s - middle).powi(2)).sum::<f32>() / size;
        let scale = 1.0 / (spread + 1e-5).sqrt();
        let mut even: Vec<f32> = samples.iter().map(|s| (s - middle) * scale).collect();
        self.net
            .run(&mut even, |scores, width| self.letters.hear(scores, width, home))
            .unwrap_or_default()
    }

    fn talking(&self, samples: &[f32]) -> bool {
        self.speech.accept_waveform(samples);
        while !self.speech.is_empty() {
            self.speech.pop();
        }
        self.speech.detected()
    }
}

struct Spotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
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
        config.keywords_score = 1.5;
        config.keywords_threshold = 0.15;
        config.keywords_buf = Some(PHRASE.into());
        let spotter = KeywordSpotter::create(&config)?;
        let stream = spotter.create_stream();
        Some(Self { spotter, stream })
    }

    fn heard(&self, samples: &[f32]) -> bool {
        self.stream.accept_waveform(RATE, samples);
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            if self
                .spotter
                .get_result(&self.stream)
                .is_some_and(|found| !found.keyword.is_empty())
            {
                self.spotter.reset(&self.stream);
                return true;
            }
        }
        false
    }
}

#[derive(Default)]
struct Clip {
    before: VecDeque<f32>,
    samples: Vec<f32>,
    speaking: bool,
    voiced: usize,
    quiet: usize,
    early: Option<Early>,
    over: Option<String>,
    read: usize,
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

    fn add(&mut self, samples: &[f32], talking: bool, over: bool, hold: bool) -> Step {
        if !self.speaking {
            self.before.extend(samples);
            let extra = self.before.len().saturating_sub(BEFORE + self.voiced);
            self.before.drain(..extra);
            self.voiced = if talking { self.voiced + samples.len() } else { 0 };
            if self.voiced < if over { START_OVER } else { START } {
                return Step::Wait;
            }
            self.speaking = true;
            self.samples = self.before.drain(..).collect();
            return Step::Began;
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
    pub token: u64,
}

static ROOM: Mutex<()> = Mutex::new(());

impl Listener {
    fn say(&self, event: Event) {
        let _ = self.tell.send(event);
        (self.wake)();
    }

    fn open(&self, kind: Kind) -> Option<Sound> {
        use crate::platform::permissions;
        if kind == Kind::Both
            && self.mouth.rate.load(Ordering::Acquire) == 0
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
                self.mouth.rate.store(sound.rate(), Ordering::Release);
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
        let mut ears: Option<Ears> = None;
        let mut spotter: Option<Spotter> = None;
        let mut mode = Mode::Off;
        let mut clip = Clip::default();
        let mut used = Instant::now();
        let mut spoke: Option<Instant> = None;
        let mut checked = Instant::now();
        let mut costs = Duration::ZERO;
        loop {
            let input = match self.input.recv_timeout(Duration::from_millis(250)) {
                Ok(input) => Some(input),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if !super::owned(self.token) {
                return;
            }
            let speaking = self.mouth.queue.lock().saying().is_some();
            if speaking
                || self.mouth.busy.load(Ordering::Acquire)
                || self.mouth.waiting.load(Ordering::Acquire) > 0
            {
                used = Instant::now();
                spoke = Some(used);
            }
            let heard = match input {
                Some(Input::Mode(next)) => {
                    mode = next;
                    clip = Clip::default();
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
                        self.end(ears.as_ref(), &mut clip);
                    } else if mode == Mode::Talk {
                        self.end(ears.as_ref(), &mut clip);
                    }
                    None
                }
                Some(Input::Sound(samples)) => Some(samples),
                None => None,
            };

            let need = match mode {
                Mode::Hold | Mode::Talk => Some(Kind::Both),
                _ if spoke.is_some_and(|at| at.elapsed() < LINGER) => Some(Kind::Both),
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
                        ears = Ears::load();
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

            let Some(samples) = heard else {
                if mode == Mode::Off && used.elapsed() > UNLOAD {
                    ears = None;
                    spotter = None;
                }
                continue;
            };
            match (mode, &ears, &spotter) {
                (Mode::Wake, _, Some(spotter)) if !speaking => {
                    if spotter.heard(&samples) {
                        mode = Mode::Off;
                        spoke = Some(Instant::now());
                        self.say(Event::Woke);
                    }
                }
                (Mode::Hold | Mode::Talk, Some(_), _)
                    if speaking && !sound.as_ref().is_some_and(Sound::clean) => {}
                (Mode::Hold | Mode::Talk, Some(ears), _) => {
                    if !speaking {
                        self.levels.show(&samples, RATE as f32);
                    }
                    let talking = ears.talking(&samples);
                    if talking {
                        used = Instant::now();
                    }
                    match clip.add(&samples, talking, speaking, mode == Mode::Hold) {
                        Step::Wait => {
                            if speaking {
                                self.mouth.queue.lock().soften(clip.voiced >= DUCK);
                            }
                            if clip.speaking && talking && clip.due(costs) {
                                let began = Instant::now();
                                clip.read = clip.samples.len();
                                let part = ears.write(&clip.samples, &self.home.lock().clone());
                                costs = began.elapsed();
                                self.say(Event::Part(part.text));
                            }
                        }
                        Step::Began => {
                            if speaking {
                                self.mouth.turn.fetch_add(1, Ordering::AcqRel);
                                let mut queue = self.mouth.queue.lock();
                                clip.over = queue.saying().map(str::to_string);
                                let heard = queue.cut();
                                drop(queue);
                                self.say(Event::Interrupted(heard));
                            }
                            self.say(Event::Began);
                        }
                        Step::Pause => {
                            let heard = ears.write(&clip.samples, &self.home.lock().clone());
                            let quick = router::quick(&heard.text, heard.code);
                            if quick.is_none() {
                                self.say(Event::Pause(heard.text.clone()));
                            }
                            clip.early = Some(Early::new(heard, quick));
                        }
                        Step::Ended => self.end(Some(ears), &mut clip),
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

    fn end(&self, ears: Option<&Ears>, clip: &mut Clip) {
        let clip = std::mem::take(clip);
        let (Some(ears), true) = (ears, clip.speaking) else {
            return self.say(Event::Nothing);
        };
        ears.speech.reset();
        let (heard, quick) = match clip.early {
            Some(early) => (early.heard, early.quick),
            None => {
                let heard = ears.write(&clip.samples, &self.home.lock().clone());
                let quick = router::quick(&heard.text, heard.code);
                (heard, quick)
            }
        };
        let echo = clip.over.is_some_and(|over| router::alike(&heard.text, &over));
        if echo || heard.text.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return self.say(Event::Nothing);
        }
        self.say(Event::Heard(heard, quick));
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
            let name = match clip.add(&[0.1; FRAME], talking, over, false) {
                Step::Wait => continue,
                Step::Began => "began",
                Step::Pause => "pause",
                Step::Ended => "ended",
            };
            return ((at + 1) * 20, Some(name));
        }
        (ms, None)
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
}
