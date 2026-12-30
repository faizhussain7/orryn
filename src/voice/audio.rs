use std::collections::VecDeque;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rune::Live;
use sherpa_onnx::LinearResampler;

pub const RATE: i32 = 16_000;

pub const fn span(ms: usize) -> usize {
    RATE as usize * ms / 1000
}

const FADE: usize = 480;
const RECENT: usize = 2;
const KEPT: Duration = Duration::from_secs(15);
const TRAVEL: Duration = Duration::from_millis(250);
const TAIL: Duration = Duration::from_millis(50);
const SILENT: f32 = 0.002;

#[derive(Clone)]
pub struct Levels {
    pub bands: [Live<[f32; 4]>; 3],
    pub loud: Live<f32>,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(|_| Live::new([0.0; 4])),
            loud: Live::new(0.0),
        }
    }
}

const TONES: [f32; 12] = [
    120.0, 190.0, 280.0, 400.0, 560.0, 780.0, 1080.0, 1500.0, 2050.0, 2800.0, 3800.0, 5200.0,
];

fn bands(samples: &[f32], rate: f32) -> [f32; 12] {
    TONES.map(|tone| {
        let turn = 2.0 * (std::f32::consts::TAU * tone / rate).cos();
        let (mut one, mut two) = (0.0f32, 0.0f32);
        for sample in samples {
            (one, two) = (sample + turn * one - two, one);
        }
        let power = (one * one + two * two - turn * one * two).max(0.0);
        let size = power.sqrt() * 2.0 / samples.len().max(1) as f32;
        ((size * 1000.0 + 1.0).ln() / 5.0).clamp(0.0, 1.0)
    })
}

impl Levels {
    pub fn show(&self, samples: &[f32], rate: f32) {
        if samples.is_empty() {
            return;
        }
        let found = bands(samples, rate);
        for (group, live) in found.as_chunks::<4>().0.iter().zip(&self.bands) {
            let old = live.get();
            live.set(std::array::from_fn(|i| {
                group[i].max(old[i] * 0.72)
            }));
        }
        let loud = found.iter().sum::<f32>() / found.len() as f32;
        self.loud.set(loud.max(self.loud.get() * 0.8));
    }

    pub fn rest(&self) {
        for live in &self.bands {
            live.set([0.0; 4]);
        }
        self.loud.set(0.0);
    }
}

struct Piece {
    turn: u64,
    text: String,
    samples: Vec<f32>,
    rate: i32,
    at: usize,
}

impl Piece {
    fn tune(&mut self, rate: i32) {
        if rate == self.rate || rate == 0 || self.rate == 0 {
            return;
        }
        let part = self.at as f64 / self.samples.len().max(1) as f64;
        self.samples = resampled(&self.samples, self.rate, rate);
        self.at = (part * self.samples.len() as f64) as usize;
        self.rate = rate;
    }
}

pub fn resampled(samples: &[f32], from: i32, to: i32) -> Vec<f32> {
    if from == to {
        return samples.to_vec();
    }
    LinearResampler::create(from, to)
        .map(|change| change.resample(samples, true))
        .unwrap_or_default()
}

pub fn loudness(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|sample| sample * sample).sum::<f32>();
    (power / samples.len().max(1) as f32).sqrt()
}

#[derive(Default)]
pub struct Queue {
    pieces: VecDeque<Piece>,
    heard: Vec<String>,
    recent: VecDeque<String>,
    played: VecDeque<(Instant, f32)>,
    held: bool,
    faded: f32,
    rate: i32,
}

impl Queue {
    pub fn tune(&mut self, rate: i32) {
        self.rate = rate;
        for piece in &mut self.pieces {
            piece.tune(rate);
        }
    }

    pub fn hold(&mut self, held: bool) {
        if held && self.pieces.is_empty() {
            self.faded = 1.0;
        }
        if self.held && !held && self.faded >= 1.0 {
            let back = self.rate as usize / 4;
            if let Some(piece) = self.pieces.front_mut() {
                piece.at = piece.at.saturating_sub(back);
            }
        }
        self.held = held;
    }

    pub fn held(&self) -> bool {
        self.held
    }

    pub fn push(&mut self, turn: u64, text: String, samples: Vec<f32>, rate: i32) {
        let mut piece = Piece { turn, text, samples, rate, at: 0 };
        piece.tune(self.rate);
        self.pieces.push_back(piece);
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    pub fn saying(&self) -> Option<&str> {
        self.pieces
            .front()
            .map(|piece| piece.text.as_str())
            .filter(|text| !text.is_empty())
    }

    pub fn speaking(&self) -> bool {
        !self.held && self.saying().is_some()
    }

    pub fn recently(&self) -> String {
        let now = self.saying().map(str::to_string);
        self.recent.iter().cloned().chain(now).collect::<Vec<_>>().join(" ")
    }

    pub fn loudest(&self, at: Instant) -> f32 {
        let mut top = 0.0f32;
        for (when, loud) in self.played.iter().rev() {
            let Some(age) = at.checked_duration_since(*when) else {
                continue;
            };
            let late = age.saturating_sub(TRAVEL).as_secs_f32() / TAIL.as_secs_f32();
            if late > 16.0 {
                break;
            }
            top = top.max(loud * 0.5f32.powf(late));
        }
        if top < SILENT { 0.0 } else { top }
    }

    fn sounding(&self) -> bool {
        !self.pieces.is_empty() && !(self.held && self.faded >= 1.0)
    }

    fn done(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(text);
    }

    pub fn fill(&mut self, out: &mut [f32], at: Instant) {
        let mut done = 0;
        while done < out.len() && self.sounding() {
            let Some(piece) = self.pieces.front_mut() else {
                break;
            };
            let count = (out.len() - done).min(piece.samples.len() - piece.at);
            out[done..done + count]
                .copy_from_slice(&piece.samples[piece.at..piece.at + count]);
            piece.at += count;
            done += count;
            if piece.at == piece.samples.len()
                && let Some(piece) = self.pieces.pop_front()
                && !piece.text.is_empty()
            {
                self.heard.push(piece.text.clone());
                self.done(piece.text);
            }
        }
        out[done..].fill(0.0);
        let wanted = if self.held { 1.0 } else { 0.0 };
        if self.faded != wanted {
            const STEP: f32 = 1.0 / FADE as f32;
            for sample in &mut out[..done] {
                self.faded = (self.faded + if self.held { STEP } else { -STEP }).clamp(0.0, 1.0);
                *sample *= 1.0 - self.faded;
            }
            if self.pieces.is_empty() {
                self.faded = wanted;
            }
        }
        while self.played.front().is_some_and(|(when, _)| at.saturating_duration_since(*when) > KEPT) {
            self.played.pop_front();
        }
        self.played.push_back((at, loudness(out)));
    }

    pub fn cut(&mut self) -> Vec<String> {
        let mut heard = std::mem::take(&mut self.heard);
        let mut fading = None;
        if let Some(mut piece) = self.pieces.pop_front() {
            let part = piece.at as f32 / piece.samples.len().max(1) as f32;
            let words: Vec<&str> = piece.text.split_whitespace().collect();
            let kept = (words.len() as f32 * part) as usize;
            if kept > 0 {
                heard.push(words[..kept.min(words.len())].join(" "));
            }
            if !self.held && piece.at > 0 {
                let end = (piece.at + FADE).min(piece.samples.len());
                let mut tail = piece.samples.drain(piece.at..end).collect::<Vec<_>>();
                let count = tail.len().max(1) as f32;
                for (at, sample) in tail.iter_mut().enumerate() {
                    *sample *= 1.0 - at as f32 / count;
                }
                fading = Some(tail).filter(|tail| !tail.is_empty());
            }
            self.done(piece.text);
        }
        self.pieces.clear();
        self.held = false;
        self.faded = 0.0;
        if let Some(tail) = fading {
            self.push(0, String::new(), tail, self.rate);
        }
        heard
    }

    pub fn fresh(&mut self, turn: u64) {
        self.pieces.retain(|piece| piece.turn == turn);
        self.heard.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Both,
    Microphone,
    Speaker,
}

impl Kind {
    pub fn hears(self) -> bool {
        self != Self::Speaker
    }

    #[cfg(any(test, not(target_os = "macos")))]
    pub fn speaks(self) -> bool {
        self != Self::Microphone
    }
}

pub fn play(queue: &Mutex<Queue>, levels: &Levels, out: &mut [f32], rate: i32) {
    match queue.try_lock() {
        Some(mut queue) if queue.sounding() => {
            queue.fill(out, Instant::now());
            drop(queue);
            levels.show(out, rate as f32);
        }
        _ => out.fill(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(queue: &mut Queue, count: usize) -> Vec<f32> {
        let mut out = vec![1.0; count];
        queue.fill(&mut out, Instant::now());
        out
    }

    #[test]
    fn cutting_keeps_only_the_words_that_were_heard() {
        let mut queue = Queue::default();
        queue.push(1, "First sentence.".into(), vec![0.5; 1000], RATE);
        queue.push(1, "one two three four".into(), vec![0.5; 4000], RATE);
        queue.push(1, "Never heard.".into(), vec![0.5; 1000], RATE);
        heard(&mut queue, 3000);
        assert_eq!(queue.cut(), ["First sentence.", "one two"]);
        let tail = heard(&mut queue, 2000);
        assert!(tail[0] > 0.4 && tail[FADE - 1] < 0.01, "it fades instead of clicking");
        assert!(tail[FADE..].iter().all(|s| *s == 0.0), "nothing plays after the cut");
        assert!(queue.is_empty());
        assert_eq!(queue.recently(), "First sentence. one two three four");
    }

    #[test]
    fn it_waits_while_a_person_speaks_and_then_goes_on_from_the_same_place() {
        let mut queue = Queue::default();
        queue.tune(RATE);
        queue.push(1, "A long answer.".into(), (0..40_000).map(|at| at as f32 / 40_000.0).collect(), RATE);
        heard(&mut queue, 20_000);
        queue.hold(true);
        let pause = heard(&mut queue, 1000);
        assert!(pause[0] > 0.45 && pause[FADE] == 0.0, "it fades out");
        assert!(!queue.speaking() && !queue.sounding());
        queue.hold(false);
        let after = heard(&mut queue, 1000);
        assert!(after[0] < 0.01, "it fades in");
        assert!((0.38..0.46).contains(&after[999]), "it repeats a quarter of a second, {}", after[999]);
    }

    #[test]
    fn an_answer_that_is_ready_while_a_person_speaks_stays_silent_until_they_are_done() {
        let mut queue = Queue::default();
        queue.hold(true);
        queue.push(1, "Too soon.".into(), vec![0.5; 4000], RATE);
        assert!(!queue.sounding());
        queue.hold(false);
        assert!(heard(&mut queue, 1000)[999] > 0.45);
        assert!(queue.speaking());
    }

    #[test]
    fn what_was_just_played_is_remembered_until_its_echo_is_gone() {
        let mut queue = Queue::default();
        queue.push(1, "Hello.".into(), vec![0.5; 320], RATE);
        let start = Instant::now();
        queue.fill(&mut [0.0; 320], start);
        let after = |ms: u64| queue.loudest(start + Duration::from_millis(ms));
        assert!(after(0) == 0.5 && after(240) == 0.5);
        assert!(after(350) < 0.2 && after(350) > 0.0);
        assert_eq!(after(800), 0.0);
    }

    #[test]
    fn a_sentence_goes_on_from_the_same_word_when_the_speaker_changes() {
        let mut queue = Queue::default();
        queue.tune(16_000);
        queue.push(1, "one two three four".into(), vec![0.5; 16_000], 16_000);
        queue.push(1, "five six".into(), vec![0.5; 8_000], 16_000);
        heard(&mut queue, 8_000);
        queue.tune(48_000);
        let left: usize = queue.pieces.iter().map(|piece| piece.samples.len() - piece.at).sum();
        assert!((47_000..=49_000).contains(&left), "one second is left at the new rate, got {left}");
        assert_eq!(queue.cut(), ["one two"]);
        queue.push(1, "late".into(), vec![0.5; 16_000], 16_000);
        let late = queue.pieces.back().map(|piece| piece.samples.len()).unwrap_or_default();
        assert!((47_000..=49_000).contains(&late), "a sentence made for the old speaker fits the new one");
    }

    #[test]
    fn speaking_alone_needs_no_microphone() {
        assert!(!Kind::Speaker.hears() && Kind::Speaker.speaks());
        assert!(Kind::Microphone.hears() && !Kind::Microphone.speaks());
        assert!(Kind::Both.hears() && Kind::Both.speaks());
    }

    #[test]
    fn a_tone_lights_its_own_band() {
        let tone: Vec<f32> = (0..1600)
            .map(|i| 0.3 * (std::f32::consts::TAU * 400.0 * i as f32 / 16_000.0).sin())
            .collect();
        let found = bands(&tone, 16_000.0);
        let top = (0..12).max_by(|a, b| found[*a].total_cmp(&found[*b]));
        assert_eq!(top, Some(3));
    }
}
