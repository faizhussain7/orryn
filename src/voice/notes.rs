use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::audio::{Kind, Levels, Queue, RATE};
use super::ears::Home;
use super::listen::{Hears, Input, Mode};
use super::{Hearing, Sound, models};

const fn span(ms: usize) -> usize {
    RATE as usize * ms / 1000
}

const BEFORE: usize = span(400);
const START: usize = span(90);
const BRIEF: usize = span(5_000);
const LONG: usize = span(15_000);
const MOST: usize = span(28_000);
const SILENCE: usize = span(20 * 60_000);
const LONGEST: usize = span(5 * 3_600_000);

pub type Microphone = fn(Sender<Input>, Levels) -> Result<Sound, String>;

pub enum Said {
    Going,
    Paused(Option<String>),
    Line(u32, String),
}

pub struct Scribe {
    pub input: Receiver<Input>,
    pub back: Sender<Input>,
    pub levels: Levels,
    pub home: Home,
    pub hearing: Hearing,
    pub microphone: Microphone,
}

#[derive(Default)]
struct Cut {
    before: VecDeque<f32>,
    samples: Vec<f32>,
    voiced: usize,
    quiet: usize,
}

impl Cut {
    fn add(&mut self, samples: &[f32], talking: bool) -> Option<Vec<f32>> {
        if self.samples.is_empty() {
            self.voiced = if talking { self.voiced + samples.len() } else { 0 };
            self.before.extend(samples);
            if self.voiced < START {
                self.before.drain(..self.before.len().saturating_sub(BEFORE + self.voiced));
                return None;
            }
            self.samples = self.before.drain(..).collect();
            self.quiet = 0;
            return None;
        }
        self.samples.extend(samples);
        self.quiet = if talking { 0 } else { self.quiet + samples.len() };
        let pause = match self.samples.len() {
            ..BRIEF => span(1_100),
            BRIEF..LONG => span(600),
            _ => span(200),
        };
        (self.quiet >= pause || self.samples.len() >= MOST).then(|| self.take()).flatten()
    }

    fn take(&mut self) -> Option<Vec<f32>> {
        let whole = std::mem::take(self);
        (!whole.samples.is_empty()).then_some(whole.samples)
    }
}

pub fn ready() -> bool {
    models::basic().ready()
}

pub fn microphone(heard: Sender<Input>, levels: Levels) -> Result<Sound, String> {
    Sound::open(Kind::Microphone, heard, Arc::new(Mutex::new(Queue::default())), levels)
}

pub fn home(only: &[String]) -> Home {
    let device = crate::platform::voice::languages();
    let now = device.first().cloned().unwrap_or_else(|| "en".into());
    Home { device, now, only: only.to_vec(), taking_turns: false }
}

impl Scribe {
    fn write(&mut self, ears: &mut dyn Hears, samples: &[f32], end: usize, tell: &mut impl FnMut(Said)) -> bool {
        let heard = ears.write(samples, &self.home);
        let text = heard.text.trim();
        if text.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return false;
        }
        if heard.sure {
            self.home.now = heard.code.to_string();
        }
        let at = end.saturating_sub(samples.len()) / RATE as usize;
        tell(Said::Line(at as u32, text.to_string()));
        true
    }

    pub fn run(mut self, mut tell: impl FnMut(Said)) -> u32 {
        const CHECK: Duration = Duration::from_secs(2);
        let Some(mut ears) = (self.hearing)() else {
            tell(Said::Paused(Some("The voice files could not be opened. Remove them in Settings and download them again".into())));
            return 0;
        };
        let mut sound: Option<Sound> = None;
        let mut going = true;
        let mut cut = Cut::default();
        let (mut passed, mut spoke) = (0, 0);
        let mut checked = Instant::now();
        while passed < LONGEST && passed - spoke < SILENCE {
            if checked.elapsed() > CHECK {
                checked = Instant::now();
                if sound.as_ref().is_some_and(Sound::stale) {
                    sound = None;
                }
            }
            if going && sound.is_none() {
                match (self.microphone)(self.back.clone(), self.levels.clone()) {
                    Ok(open) => {
                        sound = Some(open);
                        tell(Said::Going);
                    }
                    Err(problem) => {
                        going = false;
                        tell(Said::Paused(Some(problem)));
                    }
                }
            }
            let ready = match self.input.recv_timeout(Duration::from_millis(250)) {
                Ok(Input::Sound(samples, _)) if going => {
                    self.levels.show(&samples, RATE as f32);
                    passed += samples.len();
                    let talking = ears.talking(&samples);
                    cut.add(&samples, talking)
                }
                Ok(Input::Mode(Mode::Off)) if going => {
                    going = false;
                    sound = None;
                    self.levels.rest();
                    tell(Said::Paused(None));
                    cut.take()
                }
                Ok(Input::Mode(mode)) => {
                    going = mode != Mode::Off;
                    None
                }
                Ok(Input::Finish) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(_) | Err(RecvTimeoutError::Timeout) => None,
            };
            if let Some(samples) = ready {
                ears.rest();
                if self.write(ears.as_mut(), &samples, passed, &mut tell) {
                    spoke = passed;
                }
            }
        }
        drop(sound);
        self.levels.rest();
        if let Some(samples) = cut.take() {
            self.write(ears.as_mut(), &samples, passed, &mut tell);
        }
        (passed / RATE as usize) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = span(20);

    fn feed(cut: &mut Cut, ms: usize, talking: bool) -> Vec<usize> {
        (0..ms / 20).filter_map(|_| cut.add(&[0.1; FRAME], talking)).map(|whole| whole.len() * 1000 / RATE as usize).collect()
    }

    #[test]
    fn speech_is_cut_at_pauses_and_nothing_is_lost() {
        let mut cut = Cut::default();
        assert!(feed(&mut cut, 3_000, false).is_empty());
        assert!(feed(&mut cut, 60, true).is_empty() && feed(&mut cut, 2_000, false).is_empty(), "a knock is not speech");
        assert!(feed(&mut cut, 2_000, true).is_empty());
        assert!(feed(&mut cut, 700, false).is_empty(), "a short pause belongs to a short sentence");
        assert_eq!(feed(&mut cut, 600, false).len(), 1);
        assert!(feed(&mut cut, 8_000, true).is_empty());
        assert_eq!(feed(&mut cut, 700, false).len(), 1, "a longer passage ends sooner");
        let long = feed(&mut cut, 60_000, true);
        assert_eq!(long, [28_000, 28_000], "speech without a pause is written in parts");
        assert!(cut.take().is_some_and(|rest| rest.len() >= span(3_500)));
        assert!(cut.take().is_none());
    }
}
