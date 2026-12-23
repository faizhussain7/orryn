//! Hears speech, knows when a person has finished, and writes down what they said.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OfflineRecognizer, OfflineRecognizerConfig, OnlineStream,
    VadModelConfig, VoiceActivityDetector,
};

use super::Sound;
use super::audio::{Kind, Levels, RATE};
use super::router::{self, Quick};
use super::speak::Mouth;
use super::{Event, models};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    /// One request, for as long as the button is held.
    Hold,
    /// Keeps listening after each answer, and can be interrupted.
    Talk,
    /// Waits for "Hey Orryn" and writes nothing down.
    Wake,
}

pub enum Input {
    Sound(Vec<f32>),
    Mode(Mode),
    /// The button was let go.
    Finish,
    /// Only the speaker is needed.
    Speaker,
}

const fn span(ms: usize) -> usize {
    RATE as usize * ms / 1000
}

/// Kept from before speech was noticed, so first words are not clipped.
const BEFORE: usize = span(400);
const START: usize = span(90);
/// Speaking over Orryn has to last a little longer, so a cough does not stop it.
const START_OVER: usize = span(200);
const EARLY: usize = span(240);
const END_QUICK: usize = span(350);
const END: usize = span(800);
const MOST: usize = span(28_000);
const UNLOAD: Duration = Duration::from_secs(180);
/// A conversation closes itself after this much silence.
pub const SILENCE: Duration = Duration::from_secs(45);

/// "Hey Orryn", as sounds, with the ways people say it.
const PHRASE: &str = "HH EY1 AO1 R IH0 N @HEY_ORRYN\nHH EY1 AO1 R AH0 N @HEY_ORRYN\nHH EY1 AO1 R IH1 N @HEY_ORRYN\nHH EY1 AO0 R IH0 N @HEY_ORRYN\nHH EY1 AO0 R AH0 N @HEY_ORRYN\nHH EY1 AO0 R IH1 N @HEY_ORRYN\nHH EY1 OW1 R IH0 N @HEY_ORRYN\nHH EY1 OW1 R AH0 N @HEY_ORRYN\nHH EY1 OW1 R IH1 N @HEY_ORRYN\nHH EY1 AA1 R IH0 N @HEY_ORRYN\nHH EY1 AA1 R AH0 N @HEY_ORRYN\nHH EY1 AA1 R IH1 N @HEY_ORRYN\n";

pub struct Ears {
    words: OfflineRecognizer,
    speech: VoiceActivityDetector,
}

impl Ears {
    pub fn load() -> Option<Self> {
        let folder = models::hear();
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.omnilingual.model =
            Some(folder.join("model.int8.onnx").display().to_string());
        config.model_config.tokens = Some(folder.join("tokens.txt").display().to_string());
        config.model_config.num_threads = 4;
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
            words: OfflineRecognizer::create(&config)?,
            speech: VoiceActivityDetector::create(&speech, 60.0)?,
        })
    }

    pub fn write(&self, samples: &[f32]) -> String {
        let stream = self.words.create_stream();
        stream.accept_waveform(RATE, samples);
        self.words.decode(&stream);
        stream
            .get_result()
            .map(|found| found.text.replace("<unk>", "").trim().to_string())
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

/// What a person is saying right now.
#[derive(Default)]
struct Clip {
    before: VecDeque<f32>,
    samples: Vec<f32>,
    speaking: bool,
    voiced: usize,
    quiet: usize,
    /// Written down during a pause, in case that was the end.
    early: Option<(String, Option<Quick>)>,
    /// What Orryn was saying when this began.
    over: Option<String>,
}

pub enum Step {
    Wait,
    Began,
    /// A pause: worth writing down now, in case nothing follows.
    Pause,
    Ended,
}

impl Clip {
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
            Some((_, quick)) => {
                let end = if quick.is_some() { END_QUICK } else { END };
                if self.quiet >= end { Step::Ended } else { Step::Wait }
            }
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
}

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
        let mut sound: Option<Sound> = None;
        let mut ears: Option<Ears> = None;
        let mut spotter: Option<Spotter> = None;
        let mut mode = Mode::Off;
        let mut clip = Clip::default();
        let mut used = Instant::now();
        // When the speaker was last needed.
        let mut spoke: Option<Instant> = None;
        let mut checked = Instant::now();
        loop {
            let input = match self.input.recv_timeout(Duration::from_millis(250)) {
                Ok(input) => Some(input),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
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
                // Without echo removal it would hear itself, so it listens only when it is quiet.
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
                        Step::Wait => {}
                        Step::Began => {
                            if speaking {
                                // Stop first, tell the app afterwards.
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
                            let text = ears.write(&clip.samples);
                            let quick = router::quick(&text);
                            if quick.is_none() {
                                self.say(Event::Pause(text.clone()));
                            }
                            clip.early = Some((text, quick));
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
        let (text, quick) = clip.early.unwrap_or_else(|| {
            let text = ears.write(&clip.samples);
            let quick = router::quick(&text);
            (text, quick)
        });
        let echo = clip.over.is_some_and(|over| router::alike(&text, &over));
        if echo || text.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return self.say(Event::Nothing);
        }
        self.say(Event::Heard(text, quick));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = span(20);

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
        clip.early = Some(("what is the".into(), None));
        assert_eq!(feed(&mut clip, 300, false, false).1, None, "still inside a normal pause");
        assert_eq!(feed(&mut clip, 200, true, false).1, None);
        assert!(clip.early.is_none(), "speech goes on, so the early text is thrown away");
        assert_eq!(feed(&mut clip, 400, false, false).1, Some("pause"));
        clip.early = Some(("what is the capital of france".into(), None));
        assert_eq!(feed(&mut clip, 900, false, false).1, Some("ended"));
    }

    #[test]
    fn a_known_command_ends_sooner() {
        let mut clip = Clip::default();
        feed(&mut clip, 200, true, false);
        feed(&mut clip, 500, true, false);
        let (pause, _) = feed(&mut clip, 400, false, false);
        clip.early = Some(("what time is it".into(), Some(Quick::Time("en"))));
        let (rest, step) = feed(&mut clip, 900, false, false);
        assert_eq!(step, Some("ended"));
        assert!(pause + rest <= 400, "{pause} + {rest}");
    }

    #[test]
    fn a_cough_does_not_interrupt_but_speech_does_within_a_third_of_a_second() {
        let mut clip = Clip::default();
        assert_eq!(feed(&mut clip, 140, true, true).1, None);
        feed(&mut clip, 60, false, true);
        let (after, step) = feed(&mut clip, 600, true, true);
        assert_eq!(step, Some("began"));
        assert!(after <= 300, "{after}");
        assert!(clip.samples.len() >= START_OVER, "the first words are kept");
    }
}
