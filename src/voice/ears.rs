use super::models;
use super::net::Net;
use super::tongue::{Letters, Read};
use super::whisper::{Impression, Whisper};
use super::words::CLUES;

const THREADS: i32 = 4;
const KEEP_GOING: f32 = 1.6;
const FIRST: f32 = 0.7;
const OTHER: f32 = 0.35;
const LEAST: f32 = 1e-4;
const SILENT: f32 = 0.5;
const DOUBTFUL: f32 = -0.5;
const TRUSTED: f32 = -0.75;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub text: String,
    pub code: &'static str,
    pub sure: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Home {
    pub device: Vec<String>,
    pub now: String,
    pub only: Vec<String>,
    pub taking_turns: bool,
}

pub fn same_speech(a: &str, b: &str) -> bool {
    a == b || matches!((a, b), ("hi", "ur") | ("ur", "hi"))
}

impl Home {
    fn allows(&self, code: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|one| one == code)
    }

    fn leaning(&self, code: &str) -> f32 {
        if self.taking_turns {
            return 0.0;
        }
        let place = self.device.iter().position(|one| same_speech(one, code));
        let device = match place {
            Some(0) => FIRST,
            Some(_) => OTHER,
            None => 0.0,
        };
        if same_speech(&self.now, code) { device + KEEP_GOING } else { device }
    }

    pub fn choose(&self, chances: &[(&'static str, f32)]) -> Option<&'static str> {
        let whole = |code: &str| -> f32 {
            chances.iter().filter(|(other, _)| same_speech(code, other)).map(|(_, chance)| chance).sum()
        };
        chances
            .iter()
            .filter(|(code, _)| self.allows(code))
            .map(|(code, chance)| {
                let written_as_before = f32::from(u8::from(self.now == *code)) * 0.5;
                let within = (chance / whole(code).max(LEAST)).max(LEAST).ln() + written_as_before;
                (whole(code).max(LEAST).ln() + self.leaning(code), within, *code)
            })
            .max_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(.., code)| code)
    }
}

struct Pack {
    net: Net,
    letters: Letters,
}

impl Pack {
    fn load() -> Option<Self> {
        let folder = models::pack();
        folder.exists().then_some(())?;
        Some(Self {
            net: Net::load(&folder.join("model.int8.onnx"), THREADS)?,
            letters: Letters::load(&folder.join("tokens.txt"))?,
        })
    }

    fn write(&self, samples: &[f32], codes: &[&str]) -> Option<Read> {
        let size = samples.len() as f32;
        let middle = samples.iter().sum::<f32>() / size;
        let spread = samples.iter().map(|s| (s - middle).powi(2)).sum::<f32>() / size;
        let scale = 1.0 / (spread + 1e-5).sqrt();
        let mut even: Vec<f32> = samples.iter().map(|s| (s - middle) * scale).collect();
        self.net
            .run(&mut even, |scores, width| self.letters.hear(scores, width, codes))
            .flatten()
    }
}

pub fn in_pack(code: &str) -> bool {
    CLUES.iter().any(|clues| clues.code == code)
}

fn nothing(silence: f32, trust: f32) -> bool {
    silence > SILENT && trust < DOUBTFUL
}

pub struct Ears {
    whisper: Whisper,
    pack: Option<Option<Pack>>,
}

impl Ears {
    pub fn load() -> Option<Self> {
        Some(Self { whisper: Whisper::load(&models::hear(), THREADS)?, pack: None })
    }

    pub fn write(&mut self, samples: &[f32], home: &Home) -> Heard {
        let Some(impression) = self.whisper.listen(samples) else {
            return Heard::default();
        };
        let Some(code) = home.choose(&impression.languages) else {
            return Heard::default();
        };
        self.from_pack(samples, home, code)
            .or_else(|| self.from_whisper(&impression, code))
            .unwrap_or_default()
    }

    fn from_pack(&mut self, samples: &[f32], home: &Home, code: &'static str) -> Option<Heard> {
        if !in_pack(code) {
            return None;
        }
        let codes: Vec<&str> = CLUES
            .iter()
            .map(|clues| clues.code)
            .filter(|one| same_speech(one, code) && home.allows(one))
            .collect();
        let read = self.pack.get_or_insert_with(Pack::load).as_ref()?.write(samples, &codes)?;
        Some(Heard { text: read.text, code: read.code, sure: read.sure })
    }

    fn from_whisper(&self, impression: &Impression, code: &'static str) -> Option<Heard> {
        let written = self.whisper.write(impression, code)?;
        let nothing = nothing(impression.silence, written.trust);
        (!nothing).then(|| Heard { text: written.text, code, sure: written.trust > TRUSTED })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(device: &[&str], now: &str) -> Home {
        Home {
            device: device.iter().map(|code| code.to_string()).collect(),
            now: now.into(),
            ..Home::default()
        }
    }

    #[test]
    fn a_conversation_stays_in_its_language_until_the_person_clearly_changes_it() {
        let english = home(&["en"], "en");
        for doubtful in [
            [("bn", 0.62), ("en", 0.28)],
            [("en", 0.47), ("bn", 0.36)],
            [("hi", 0.55), ("en", 0.35)],
        ] {
            assert_eq!(english.choose(&doubtful), Some("en"), "{doubtful:?}");
        }
        assert_eq!(english.choose(&[("hi", 0.77), ("ur", 0.16), ("en", 0.01)]), Some("hi"));
        assert_eq!(english.choose(&[("es", 0.99), ("en", 0.005)]), Some("es"));
        let spanish = home(&["en"], "es");
        assert_eq!(spanish.choose(&[("pt", 0.5), ("es", 0.45), ("en", 0.05)]), Some("es"));
        assert_eq!(spanish.choose(&[("en", 0.95), ("es", 0.01)]), Some("en"));
    }

    #[test]
    fn hindi_and_urdu_count_as_one_when_a_language_is_chosen() {
        let split = [("en", 0.4), ("hi", 0.32), ("ur", 0.28)];
        assert_eq!(home(&["ar"], "ar").choose(&split), Some("hi"));
        assert_eq!(home(&["en"], "ur").choose(&[("hi", 0.5), ("ur", 0.4), ("en", 0.1)]), Some("ur"));
    }

    #[test]
    fn live_translation_only_hears_its_two_languages() {
        let pair = Home { only: vec!["en".into(), "ar".into()], taking_turns: true, ..home(&["en"], "en") };
        assert_eq!(pair.choose(&[("fa", 0.7), ("ar", 0.25), ("en", 0.05)]), Some("ar"));
        let urdu = Home { only: vec!["en".into(), "ur".into()], ..home(&["en"], "en") };
        assert_eq!(urdu.choose(&[("hi", 0.8), ("ur", 0.15), ("en", 0.05)]), Some("ur"));
    }

    #[test]
    fn noise_is_not_turned_into_words() {
        for (silence, trust) in [(0.93, -0.65), (0.77, -2.58), (0.52, -3.0), (0.87, -1.71)] {
            assert!(nothing(silence, trust), "{silence} {trust}");
        }
        for (silence, trust) in [(0.05, -0.31), (0.4, -1.11), (0.47, -0.03), (0.7, -0.1)] {
            assert!(!nothing(silence, trust), "{silence} {trust}");
        }
    }

    #[test]
    fn the_language_pack_covers_what_the_small_model_hears_badly() {
        for code in ["hi", "ur", "ar", "fa", "bn", "mr", "te", "ta"] {
            assert!(in_pack(code), "{code}");
        }
        for code in ["en", "es", "fr", "de", "zh", "ja"] {
            assert!(!in_pack(code), "{code}");
        }
    }
}
