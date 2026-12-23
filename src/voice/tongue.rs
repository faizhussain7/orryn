use std::collections::HashSet;
use std::path::Path;

use super::router;
use super::words::{LANGUAGES, Language};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Script {
    Shared,
    Latin,
    Arabic,
    Devanagari,
    Han,
    Kana,
    Hangul,
    Cyrillic,
    Bengali,
    Telugu,
    Tamil,
    Gujarati,
    Gurmukhi,
    Kannada,
    Malayalam,
    Thai,
    Greek,
    Hebrew,
    Never,
}

const SCRIPTS: usize = Script::Never as usize + 1;

impl Script {
    pub fn of(c: char) -> Self {
        match c as u32 {
            0x41..=0x5a | 0x61..=0x7a | 0xc0..=0x24f | 0x1e00..=0x1eff => Self::Latin,
            0x0600..=0x060b | 0x060d..=0x061a | 0x061c..=0x061e | 0x0620..=0x065f
            | 0x066e..=0x06d3 | 0x06d5..=0x06ef | 0x06fa..=0x06ff | 0x0750..=0x077f
            | 0xfb50..=0xfdff | 0xfe70..=0xfeff => Self::Arabic,
            0x0900..=0x0963 | 0x0970..=0x097f => Self::Devanagari,
            0x3041..=0x30ff => Self::Kana,
            0x3400..=0x9fff | 0xf900..=0xfaff => Self::Han,
            0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af => Self::Hangul,
            0x0400..=0x052f => Self::Cyrillic,
            0x0980..=0x09e5 | 0x09f0..=0x09ff => Self::Bengali,
            0x0c00..=0x0c65 => Self::Telugu,
            0x0b80..=0x0be5 => Self::Tamil,
            0x0a80..=0x0ae5 => Self::Gujarati,
            0x0a00..=0x0a65 | 0x0a70..=0x0a7f => Self::Gurmukhi,
            0x0c80..=0x0ce5 => Self::Kannada,
            0x0d00..=0x0d65 | 0x0d7a..=0x0d7f => Self::Malayalam,
            0x0e01..=0x0e4e => Self::Thai,
            0x0370..=0x03ff | 0x1f00..=0x1fff => Self::Greek,
            0x0590..=0x05ff => Self::Hebrew,
            0x20..=0x40 | 0x5b..=0x60 | 0x7b..=0xbf | 0x060c | 0x061b | 0x061f | 0x06d4 | 0x0964
            | 0x0965 | 0x2010..=0x2027 | 0x3000..=0x3002 | 0xff01..=0xff1f => Self::Shared,
            _ => Self::Never,
        }
    }
}

pub struct Letters {
    text: Vec<String>,
    script: Vec<Script>,
    known: Vec<Known>,
}

struct Known {
    from: &'static Language,
    words: HashSet<String>,
    detector: whatlang::Detector,
    phrases: Vec<(&'static str, Vec<u16>)>,
}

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
}

impl Home {
    fn allows(&self, code: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|one| same(one, code))
    }

    fn expects(&self, code: &str) -> f32 {
        let list = if self.only.is_empty() { &self.device } else { &self.only };
        let place = match list.iter().position(|one| same(one, code)) {
            Some(0) => FIRST,
            Some(_) => OTHER,
            None => 0.0,
        };
        if same(&self.now, code) { place.max(NOW) + 0.4 } else { place }
    }
}

fn same(a: &str, b: &str) -> bool {
    a == b || matches!((a, b), ("hi", "ur") | ("ur", "hi"))
}

const BLANK: usize = 0;
const FIRST: f32 = 3.4;
const OTHER: f32 = 0.8;
const NOW: f32 = 2.8;
const WORDS: f32 = 6.5;
const SPELLING: f32 = 2.0;
const PHRASE: f32 = 6.5;
const DOUBT: f32 = 3.5;

impl Letters {
    pub fn load(path: &Path) -> Option<Self> {
        let list = std::fs::read_to_string(path).ok()?;
        let mut text = Vec::new();
        for line in list.lines() {
            let (letter, _) = line.rsplit_once(' ')?;
            text.push(if letter.is_empty() { " ".to_string() } else { letter.to_string() });
        }
        let script: Vec<Script> = text
            .iter()
            .enumerate()
            .map(|(at, letter)| {
                let mut chars = letter.chars();
                match (chars.next(), chars.next()) {
                    _ if at == BLANK => Script::Shared,
                    (Some(c), None) => Script::of(c),
                    _ => Script::Never,
                }
            })
            .collect();
        let places: std::collections::HashMap<&str, u16> =
            text.iter().enumerate().skip(4).map(|(at, letter)| (letter.as_str(), at as u16)).collect();
        let known = LANGUAGES
            .iter()
            .map(|from| {
                let phrases: Vec<&'static str> =
                    from.calls.iter().copied().chain(router::commands(from.code, from.scripts)).collect();
                let words = from.words.split(' ').chain(phrases.iter().flat_map(|phrase| phrase.split(' ')));
                let rivals = LANGUAGES
                    .iter()
                    .filter(|other| other.scripts == from.scripts)
                    .filter_map(|other| whatlang::Lang::all().iter().copied().find(|lang| super::speak::code(*lang) == Some(other.code)))
                    .collect();
                Known {
                    from,
                    detector: whatlang::Detector::with_allowlist(rivals),
                    words: words.map(router::simple).filter(|word| !word.is_empty()).collect(),
                    phrases: phrases
                        .iter()
                        .filter_map(|phrase| {
                            let mut letter = [0; 4];
                            let ids: Option<Vec<u16>> = phrase
                                .chars()
                                .filter(|c| c.is_alphanumeric() || *c == ' ' || !c.is_ascii() && !"¿¡".contains(*c))
                                .map(|c| places.get(&*c.encode_utf8(&mut letter)).copied())
                                .collect();
                            Some((*phrase, ids?))
                        })
                        .collect(),
                }
            })
            .collect();
        Some(Self { text, script, known })
    }

    fn read(&self, scores: &[f32], width: usize) -> Sound {
        let mut best = Vec::with_capacity(scores.len() / width.max(1));
        for row in scores.chunks_exact(width.max(1)) {
            let mut top = [(f32::MIN, BLANK as u16); SCRIPTS];
            for (at, (&score, &script)) in row.iter().zip(&self.script).enumerate() {
                let top = &mut top[script as usize];
                if score > top.0 {
                    *top = (score, at as u16);
                }
            }
            best.push(top);
        }
        Sound { best }
    }

    fn write(&self, sound: &Sound, scripts: &[Script]) -> (String, f32) {
        let mut text = String::new();
        let mut total = 0.0;
        let mut before = BLANK;
        for row in &sound.best {
            let rest = row[Script::Shared as usize];
            let (score, at) = scripts
                .iter()
                .map(|script| row[*script as usize])
                .fold((f32::MIN, BLANK as u16), |a, b| if b.0 > a.0 { b } else { a });
            let named = score > rest.0 || said(row) && usize::from(rest.1) == BLANK;
            let (score, at) = if named { (score, at) } else { rest };
            let at = usize::from(at);
            total += score;
            if at != before && at != BLANK {
                text.push_str(&self.text[at]);
            }
            before = at;
        }
        (text.split_whitespace().collect::<Vec<_>>().join(" "), total)
    }

    pub fn hear(&self, scores: &[f32], width: usize, home: &Home) -> Heard {
        let sound = self.read(scores, width);
        let letters = sound.letters();
        if letters < 2 {
            return Heard::default();
        }
        let space = self.text.iter().position(|letter| letter == " ").unwrap_or(BLANK) as u16;
        let top = sound.top();
        let mut read: Vec<(&[Script], String, f32)> = Vec::new();
        let mut best: Option<(f32, Heard)> = None;
        for known in self.known.iter().filter(|known| home.allows(known.from.code)) {
            let scripts = known.from.scripts;
            if !read.iter().any(|(done, ..)| *done == scripts) {
                let (text, score) = self.write(&sound, scripts);
                let size = if scripts.contains(&Script::Han) { letters * 2 } else { letters };
                read.push((scripts, text, (top - score) / size as f32));
            }
            let Some((_, text, lead)) = read.iter().find(|(done, ..)| *done == scripts) else {
                continue;
            };
            let words = known.words(text);
            let expected = home.expects(known.from.code);
            let by_words = words * WORDS + known.spelling(text) - lead;
            let phrase = known
                .phrases
                .iter()
                .filter(|(_, ids)| (ids.len() > 2 || scripts.contains(&Script::Han)) && ids.len() <= letters * 2 + 2 && letters * 3 <= ids.len() * 4)
                .map(|(phrase, ids)| ((top - fit(scores, width, ids, space)) / ids.len().max(letters) as f32, *phrase, ids.len()))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let by_phrase = phrase.map_or(f32::MIN, |(loss, ..)| PHRASE - loss * 2.2);
            let proven = words > 0.3 || phrase.is_some_and(|(loss, ..)| loss < 1.4);
            let doubt = if expected < NOW && (letters < 4 || !proven) { DOUBT } else { 0.0 };
            let points = expected + by_words.max(by_phrase) - doubt;
            if best.as_ref().is_some_and(|(most, _)| *most >= points) {
                continue;
            }
            let limit = match phrase {
                _ if letters < 4 && expected >= NOW => 6.0,
                Some((.., size)) if size < 6 => 1.0,
                _ if *lead < 0.3 && words > 0.5 => 0.5,
                _ if *lead < 0.3 || expected < NOW => 1.4,
                _ => 3.0,
            };
            let known_phrase = phrase.filter(|(loss, ..)| *loss <= limit).map(|(_, phrase, _)| phrase);
            best = Some((points, Heard {
                text: known_phrase.map_or_else(|| text.clone(), str::to_string),
                code: known.from.code,
                sure: known_phrase.is_some() && letters > 3 || *lead < 1.0 && words > 0.25,
            }));
        }
        best.map(|(_, heard)| heard).filter(|heard| !heard.text.is_empty()).unwrap_or_default()
    }
}

impl Known {
    fn words(&self, text: &str) -> f32 {
        let text = router::simple(text);
        let size = text.chars().filter(|c| *c != ' ').count();
        let hit = if self.from.scripts.contains(&Script::Han) {
            let mut rest = text.as_str();
            let mut hit = 0.0;
            while let Some(c) = rest.chars().next() {
                let word = self.words.iter().filter(|word| rest.starts_with(word.as_str())).map(String::len).max();
                hit += word.map_or(0.0, |size| match rest[..size].chars().count() {
                    1 => 0.4,
                    more => more as f32,
                });
                rest = &rest[word.unwrap_or(c.len_utf8())..];
            }
            hit
        } else {
            text.split(' ')
                .map(|word| {
                    let size = word.chars().count();
                    if self.words.contains(word) {
                        size as f32
                    } else if size > 3 && self.words.iter().any(|one| {
                        one.chars().count().abs_diff(size) < 2 && router::likeness(word, one) >= 0.74
                    }) {
                        size as f32 * 0.6
                    } else {
                        0.0
                    }
                })
                .sum()
        };
        hit / (size as f32 + 3.0)
    }

    fn spelling(&self, text: &str) -> f32 {
        let marks = text.chars().flat_map(char::to_lowercase).filter(|c| self.from.marks.contains(*c)).count();
        let mut points = (marks as f32 * 0.5).min(1.5);
        if self.from.scripts.contains(&Script::Kana) && !text.chars().any(|c| Script::of(c) == Script::Kana) {
            points -= 2.0;
        }
        let size = text.chars().filter(|c| c.is_alphabetic()).count();
        if size >= 8
            && let Some(found) = self.detector.detect(text)
            && super::speak::code(found.lang()).is_some_and(|code| same(code, self.from.code))
        {
            points += SPELLING * found.confidence() as f32 * (size as f32 / 20.0).min(1.0);
        }
        points
    }
}

struct Sound {
    best: Vec<[(f32, u16); SCRIPTS]>,
}

fn said(row: &[(f32, u16); SCRIPTS]) -> bool {
    row[1..Script::Never as usize].iter().any(|(score, _)| *score > row[0].0)
}

impl Sound {
    fn top(&self) -> f32 {
        self.best
            .iter()
            .map(|row| row[..Script::Never as usize].iter().fold(f32::MIN, |a, b| a.max(b.0)))
            .sum()
    }

    fn letters(&self) -> usize {
        let mut before = 0;
        let mut count = 0;
        for row in &self.best {
            let at = row[..Script::Never as usize]
                .iter()
                .fold((f32::MIN, 0), |a, b| if b.0 > a.0 { *b } else { a })
                .1;
            count += usize::from(at != before && usize::from(at) != BLANK);
            before = at;
        }
        count
    }
}

fn fit(scores: &[f32], width: usize, letters: &[u16], space: u16) -> f32 {
    let size = letters.len() * 2 + 1;
    let mut now = vec![f32::NEG_INFINITY; size];
    let mut next = now.clone();
    let id = |place: usize| if place % 2 == 1 { usize::from(letters[place / 2]) } else { BLANK };
    for (at, row) in scores.chunks_exact(width).enumerate() {
        for place in 0..size {
            let mut from = if at == 0 {
                if place < 2 { 0.0 } else { f32::NEG_INFINITY }
            } else {
                now[place]
            };
            if at > 0 {
                if place >= 1 {
                    from = from.max(now[place - 1]);
                }
                if place % 2 == 1 && place >= 3 {
                    let before = letters[place / 2 - 1];
                    if before != letters[place / 2] {
                        from = from.max(now[place - 2]);
                    }
                    if before == space && place >= 5 {
                        from = from.max(now[place - 3]);
                        if letters[place / 2 - 2] != letters[place / 2] {
                            from = from.max(now[place - 4]);
                        }
                    }
                }
            }
            next[place] = from + row[id(place)];
        }
        std::mem::swap(&mut now, &mut next);
    }
    now[size - 1].max(now[size.saturating_sub(2)])
}
