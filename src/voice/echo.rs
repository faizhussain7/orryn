use super::audio::{RATE, loudness};

const SURE: f32 = 2.0;
const LOUD: f32 = 0.02;
const LEARN: usize = RATE as usize;
const HUM: f32 = 0.5;
const RISE: f32 = 0.5;
const FALL: f32 = 4.0;
const STEP: f32 = 0.01;

#[derive(Default)]
pub struct Echo {
    hum: f32,
    leak: f32,
    most: f32,
    learned: usize,
}

impl Echo {
    pub fn person(&mut self, samples: &[f32], played: f32, talking: bool) -> bool {
        let level = loudness(samples);
        let time = samples.len() as f32 / RATE as f32;
        if played == 0.0 {
            if !talking {
                self.hum += (level - self.hum) * (time / HUM).min(1.0);
            }
            return talking;
        }
        let share = (level - self.hum).max(0.0) / played;
        if played > LOUD && self.learned < LEARN {
            self.learned += samples.len();
            self.leak = self.leak.max(share);
            return false;
        }
        if talking && level > SURE * (self.leak * played + self.hum) {
            self.most = self.most.max(share);
            return true;
        }
        if played > LOUD {
            let pace = if share > self.leak { RISE } else { FALL };
            self.leak += (share - self.leak) * (time / pace).min(1.0);
        }
        false
    }

    pub fn mistook(&mut self, certain: bool) {
        let most = std::mem::take(&mut self.most);
        let most = if certain { most } else { most.min(self.leak * SURE + STEP) };
        self.leak = self.leak.max(most);
    }

    pub fn understood(&mut self) {
        self.most = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEAT: [f32; 320] = [1.0; 320];

    fn at(level: f32) -> Vec<f32> {
        BEAT.map(|one| one * level).to_vec()
    }

    fn taught(leak: f32) -> Echo {
        let mut echo = Echo::default();
        for _ in 0..50 {
            echo.person(&at(0.001), 0.0, false);
        }
        for beat in 0..100 {
            echo.person(&at(0.001 + leak * if beat % 3 == 0 { 0.2 } else { 0.05 }), 0.2, true);
        }
        echo
    }

    #[test]
    fn its_own_voice_is_not_a_person_however_loud_the_speaker_is() {
        for leak in [0.0, 0.03, 0.12, 0.5, 1.2] {
            let mut echo = taught(leak);
            assert!((0..200).all(|_| !echo.person(&at(0.001 + leak * 0.2), 0.2, true)), "leak {leak}");
        }
    }

    #[test]
    fn a_person_is_heard_over_its_voice_unless_the_speaker_drowns_them() {
        for (leak, heard) in [(0.0, true), (0.03, true), (0.12, true), (0.5, false)] {
            assert_eq!(taught(leak).person(&at(0.08 + leak * 0.2), 0.2, true), heard, "leak {leak}");
        }
    }

    #[test]
    fn a_louder_speaker_is_mistaken_for_a_person_only_once() {
        let mut echo = taught(0.03);
        let louder = at(0.2 * 0.3);
        assert!(echo.person(&louder, 0.2, true));
        echo.mistook(true);
        assert!(!echo.person(&louder, 0.2, true));
    }

    #[test]
    fn a_word_of_agreement_does_not_make_it_deaf() {
        let mut echo = taught(0.0);
        assert!(echo.person(&at(0.08), 0.2, true));
        echo.mistook(false);
        assert!(echo.person(&at(0.08), 0.2, true));
    }
}
