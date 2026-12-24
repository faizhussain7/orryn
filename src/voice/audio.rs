use std::collections::VecDeque;

use parking_lot::Mutex;
use rune::Live;
use sherpa_onnx::LinearResampler;

pub const RATE: i32 = 16_000;
const FADE: usize = 480;
const SOFT: f32 = 0.18;
const EASE: f32 = 0.0015;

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

#[derive(Default)]
pub struct Queue {
    pieces: VecDeque<Piece>,
    heard: String,
    soft: bool,
    gain: Option<f32>,
    rate: i32,
}

impl Queue {
    pub fn tune(&mut self, rate: i32) {
        self.rate = rate;
        for piece in &mut self.pieces {
            piece.tune(rate);
        }
    }

    pub fn soften(&mut self, soft: bool) {
        self.soft = soft;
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

    fn fill(&mut self, out: &mut [f32]) {
        let mut done = 0;
        while done < out.len() {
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
            {
                self.heard.push_str(&piece.text);
                self.heard.push(' ');
            }
        }
        out[done..].fill(0.0);
        let wanted = if self.soft { SOFT } else { 1.0 };
        let mut gain = self.gain.unwrap_or(1.0);
        if gain != 1.0 || wanted != 1.0 {
            for sample in &mut out[..done] {
                gain += (wanted - gain) * EASE;
                *sample *= gain;
            }
            self.gain = Some(if (gain - wanted).abs() < 0.005 { wanted } else { gain });
        }
    }

    pub fn cut(&mut self) -> String {
        let mut heard = std::mem::take(&mut self.heard);
        let mut fading = None;
        if let Some(mut piece) = self.pieces.pop_front() {
            let part = piece.at as f32 / piece.samples.len().max(1) as f32;
            let words: Vec<&str> = piece.text.split_whitespace().collect();
            let kept = (words.len() as f32 * part) as usize;
            heard.push_str(&words[..kept.min(words.len())].join(" "));
            let end = (piece.at + FADE).min(piece.samples.len());
            let mut tail = piece.samples.drain(piece.at..end).collect::<Vec<_>>();
            let count = tail.len().max(1) as f32;
            for (at, sample) in tail.iter_mut().enumerate() {
                *sample *= 1.0 - at as f32 / count;
            }
            fading = Some(tail).filter(|tail| !tail.is_empty());
        }
        self.pieces.clear();
        self.soft = false;
        if let Some(tail) = fading {
            self.push(0, String::new(), tail, self.rate);
        }
        heard.trim().to_string()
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
        Some(mut queue) if !queue.is_empty() => {
            queue.fill(out);
            drop(queue);
            levels.show(out, rate as f32);
        }
        _ => out.fill(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutting_keeps_only_the_words_that_were_heard() {
        let mut queue = Queue::default();
        queue.push(1, "First sentence.".into(), vec![0.5; 1000], RATE);
        queue.push(1, "one two three four".into(), vec![0.5; 4000], RATE);
        queue.push(1, "Never heard.".into(), vec![0.5; 1000], RATE);
        let mut out = vec![0.0; 3000];
        queue.fill(&mut out);
        assert_eq!(queue.cut(), "First sentence. one two");
        let mut tail = vec![1.0; 2000];
        queue.fill(&mut tail);
        assert!(tail[0] > 0.4 && tail[FADE - 1] < 0.01, "it fades instead of clicking");
        assert!(tail[FADE..].iter().all(|s| *s == 0.0), "nothing plays after the cut");
        assert!(queue.is_empty());
    }

    #[test]
    fn talking_over_it_makes_it_quieter_before_it_stops() {
        let mut queue = Queue::default();
        queue.push(1, "A long answer.".into(), vec![0.5; 40_000], RATE);
        let mut out = vec![0.0; 8000];
        queue.soften(true);
        queue.fill(&mut out);
        assert!(out[0] > 0.45, "it does not jump");
        assert!(out[7999] < 0.12, "{}", out[7999]);
        queue.soften(false);
        queue.fill(&mut out);
        assert!(out[7999] > 0.45, "it comes back when it was only a noise");
    }

    #[test]
    fn a_sentence_goes_on_from_the_same_word_when_the_speaker_changes() {
        let mut queue = Queue::default();
        queue.tune(16_000);
        queue.push(1, "one two three four".into(), vec![0.5; 16_000], 16_000);
        queue.push(1, "five six".into(), vec![0.5; 8_000], 16_000);
        let mut out = vec![0.0; 8_000];
        queue.fill(&mut out);
        queue.tune(48_000);
        let left: usize = queue.pieces.iter().map(|piece| piece.samples.len() - piece.at).sum();
        assert!((47_000..=49_000).contains(&left), "one second is left at the new rate, got {left}");
        assert_eq!(queue.cut(), "one two");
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
