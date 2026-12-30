use std::collections::VecDeque;

use sherpa_onnx::{KeywordSpotter, KeywordSpotterConfig, OnlineStream};

use super::audio::{RATE, loudness, span};
use super::models;

const BEAT: usize = span(20);
const FRAME: usize = span(40);
const FRAMES: usize = 8;
const BLANKS: usize = 1;
const KEPT: usize = span(4000);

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

fn ended(steps: usize, last: usize) -> usize {
    let latest = (steps * FRAMES).saturating_sub(BLANKS + 2);
    latest.saturating_sub((latest + FRAMES - last % FRAMES) % FRAMES)
}

struct Lift {
    loud: f32,
    gain: f32,
}

impl Default for Lift {
    fn default() -> Self {
        Self { loud: 0.0, gain: 1.0 }
    }
}

impl Lift {
    fn raise(&mut self, beat: &[f32]) -> Vec<f32> {
        const FADES: f32 = 0.985;
        const WANTED: f32 = 0.09;
        const MOST: f32 = 24.0;
        self.loud = loudness(beat).max(self.loud * FADES);
        let gain = (WANTED / self.loud.max(1e-6)).clamp(1.0, MOST);
        let from = std::mem::replace(&mut self.gain, gain);
        let step = (gain - from) / beat.len().max(1) as f32;
        beat.iter().zip(0u16..).map(|(one, at)| (one * (from + step * f32::from(at))).clamp(-1.0, 1.0)).collect()
    }
}

#[derive(Default)]
struct Recent {
    samples: VecDeque<f32>,
    fed: usize,
}

impl Recent {
    fn add(&mut self, samples: &[f32]) {
        self.samples.extend(samples);
        self.fed += samples.len();
        self.samples.drain(..self.samples.len().saturating_sub(KEPT));
    }

    fn part(&self, from: usize, to: usize) -> Vec<f32> {
        let first = self.fed - self.samples.len();
        let place = |at: usize| at.clamp(first, self.fed) - first;
        self.samples.range(place(from)..place(to.max(from))).copied().collect()
    }

    fn begins_with(&self, from: usize, to: usize) -> bool {
        const BEFORE: usize = span(400);
        const EDGE: usize = span(150);
        const QUIETER: f32 = 0.5;
        let before = self.part(from.saturating_sub(BEFORE), from.saturating_sub(EDGE));
        loudness(&before) < QUIETER * loudness(&self.part(from, to))
    }
}

pub struct Spotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
    steps: usize,
    lift: Lift,
    recent: Recent,
    rest: Vec<f32>,
}

impl Spotter {
    pub fn load() -> Option<Self> {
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
        config.num_trailing_blanks = BLANKS as i32;
        config.keywords_score = 2.0;
        config.keywords_threshold = 0.1;
        config.keywords_buf = Some(phrases());
        let spotter = KeywordSpotter::create(&config)?;
        let stream = spotter.create_stream();
        Some(Self { spotter, stream, steps: 0, lift: Lift::default(), recent: Recent::default(), rest: Vec::new() })
    }

    fn fresh(&mut self) {
        self.stream = self.spotter.create_stream();
        self.steps = 0;
        self.lift = Lift::default();
        self.recent = Recent::default();
        self.rest.clear();
    }

    pub fn heard(&mut self, samples: &[f32]) -> Option<Vec<f32>> {
        self.rest.extend(samples);
        let whole = self.rest.len() / BEAT * BEAT;
        let ready: Vec<f32> = self.rest.drain(..whole).collect();
        let mut called = None;
        for beat in ready.chunks(BEAT) {
            self.recent.add(beat);
            let raised = self.lift.raise(beat);
            self.stream.accept_waveform(RATE, &raised);
            called = self.called().or(called);
        }
        let mut after = self.recent.part(called?, self.recent.fed);
        after.append(&mut self.rest);
        self.fresh();
        Some(after)
    }

    fn called(&mut self) -> Option<usize> {
        let mut called = None;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            self.steps += 1;
            let found = self.spotter.get_result(&self.stream).filter(|found| !found.keyword.is_empty());
            let Some(found) = found else {
                continue;
            };
            self.spotter.reset(&self.stream);
            let place = |time: &f32| (time * RATE as f32 / FRAME as f32).round() as usize;
            let (Some(first), Some(last)) = (found.timestamps.first().map(place), found.timestamps.last().map(place)) else {
                continue;
            };
            let end = ended(self.steps, last);
            if self.recent.begins_with(end.saturating_sub(last - first) * FRAME, end * FRAME) {
                called = Some(end * FRAME);
            }
        }
        called
    }
}

#[cfg(test)]
mod tests {
    use super::super::{room, speak};
    use super::*;

    fn tone(ms: usize, strength: f32) -> Vec<f32> {
        (0..span(ms)).map(|at| strength * (at as f32 * 0.2).sin()).collect()
    }

    fn raised(lift: &mut Lift, sound: &[f32]) -> f32 {
        let out: Vec<f32> = sound.chunks(BEAT).flat_map(|beat| lift.raise(beat)).collect();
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
    fn the_end_of_the_name_is_found_in_the_step_that_heard_it_or_the_one_before() {
        for (steps, last, end) in [(15, 36, 116), (16, 42, 122), (9, 22, 62), (9, 23, 63), (8, 14, 54), (1, 3, 3)] {
            assert_eq!(ended(steps, last), end, "{last} after {steps} steps");
        }
    }

    #[test]
    fn the_name_counts_where_a_sentence_begins_however_loud_the_room_is() {
        let begins = |before: &[(usize, f32)], voice: f32| {
            let mut recent = Recent::default();
            for (ms, strength) in before {
                recent.add(&tone(*ms, *strength));
            }
            let from = recent.fed;
            recent.add(&tone(600, voice));
            let to = recent.fed;
            recent.add(&tone(700, voice));
            recent.begins_with(from, to)
        };
        for room in [0.0, 0.0006, 0.002, 0.006, 0.02] {
            assert!(begins(&[(9000, room)], 0.06), "a room at {room}");
            assert!(begins(&[(3000, 0.06), (600, room)], 0.06), "after a pause in a room at {room}");
        }
        assert!(begins(&[], 0.06), "right after listening started");
        assert!(!begins(&[(3000, 0.06)], 0.06), "inside a sentence");
        assert!(!begins(&[(3000, 0.06), (100, 0.002)], 0.06), "between two words");
    }

    #[test]
    fn what_is_said_after_the_name_is_kept_to_the_last_sample() {
        let mut recent = Recent::default();
        for at in 0..500 {
            recent.add(&[at as f32; BEAT]);
        }
        assert_eq!(recent.samples.len(), KEPT);
        let after = recent.part(recent.fed - span(1000), recent.fed);
        assert_eq!(after.len(), span(1000));
        assert_eq!((after[0], after[after.len() - 1]), (450.0, 499.0));
        assert!(recent.part(recent.fed, recent.fed).is_empty());
        assert_eq!(recent.part(0, recent.fed).len(), KEPT);
    }
    #[test]
    #[ignore = "needs the voice files on this computer"]
    fn the_name_is_heard_from_every_voice_near_and_far_in_any_room() {
        let tts = speak::load().expect("the voice files");
        let say = |text: &str| -> Vec<Vec<f32>> {
            (0..10).map(|voice| room::spoken(&tts, text, voice)).collect()
        };
        let calls = ["Hey Orryn", "Hi Orryn", "Hello Orryn", "Hey Orryn, turn on the flashlight"].map(|text| (text, say(text)));
        let talks = [
            "Can you send me the report before lunch? I will read it on the train and call you back.",
            "We walked along the river, had a coffee and went home before it started to rain.",
            "Hey, are you coming to the party on Friday?",
            "Hi there, how was your day?",
        ]
        .map(|text| (text, say(text)));
        let woken = |voices: &[Vec<f32>], strength: f32, hum: f32| {
            let mut spotter = Spotter::load().expect("the voice files");
            let woke = |said: &Vec<f32>| {
                let mut sound = vec![0.0; span(1500)];
                sound.extend(said.iter().map(|one| one * strength));
                sound.extend(vec![0.0; span(1000)]);
                let mut hum = room::Hum::new(hum);
                sound.iter_mut().for_each(|one| *one += hum.next());
                sound.chunks(100).filter(|part| spotter.heard(part).is_some()).count() > 0
            };
            voices.iter().map(woke).filter(|woke| *woke).count()
        };
        std::thread::scope(|scope| {
            for (strength, hum) in [(0.6, 0.0), (0.6, 0.002), (0.6, 0.006), (0.03, 0.0002)] {
                let (calls, talks) = (&calls, &talks);
                scope.spawn(move || {
                    for (text, voices) in calls {
                        let heard = woken(voices, strength, hum);
                        assert!(heard >= 8, "{text} at {strength} in a room at {hum}: {heard} of 10 voices");
                    }
                    for (text, voices) in talks {
                        let heard = woken(voices, strength, hum);
                        assert!(heard <= 1, "{text} at {strength} in a room at {hum}: {heard} of 10 voices");
                    }
                });
            }
        });
    }
}
