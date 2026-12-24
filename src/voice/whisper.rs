use std::ffi::{CStr, CString, c_char, c_float, c_int};
use std::path::Path;
use std::ptr::NonNull;

use super::audio::RATE;
use super::words::LANGUAGES;

const WINDOW: usize = 1500;
const LEAST: usize = 384;
const PER_SECOND: usize = 50;
const MARGIN: usize = 100;
const STEP: usize = 64;
const MOST_WORDS: usize = 200;
const WORDS_PER_SECOND: usize = 9;
const TIMES: usize = 4;
const SEEN: usize = 8;
const NEVER_SAID: &[char] = &['♪', '♫', '♬', '♩', '♭', '♮', '♯', '[', ']', '{', '}', '(', ')', '*', '<', '>', '|', '_'];

#[repr(C)]
struct Context {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn orryn_ear_open(path: *const c_char, gpu: bool) -> *mut Context;
    fn orryn_ear_take_in(ear: *mut Context, samples: *const c_float, count: c_int, window: c_int, threads: c_int) -> bool;
    fn whisper_free(ear: *mut Context);
    fn whisper_decode(ear: *mut Context, tokens: *const c_int, count: c_int, past: c_int, threads: c_int) -> c_int;
    fn whisper_get_logits(ear: *mut Context) -> *mut c_float;
    fn whisper_n_vocab(ear: *mut Context) -> c_int;
    fn whisper_lang_id(code: *const c_char) -> c_int;
    fn whisper_token_to_str(ear: *mut Context, token: c_int) -> *const c_char;
    fn whisper_token_eot(ear: *mut Context) -> c_int;
    fn whisper_token_sot(ear: *mut Context) -> c_int;
    fn whisper_token_nosp(ear: *mut Context) -> c_int;
    fn whisper_token_not(ear: *mut Context) -> c_int;
    fn whisper_token_lang(ear: *mut Context, language: c_int) -> c_int;
    fn whisper_token_transcribe(ear: *mut Context) -> c_int;
}

struct Tokens {
    start: c_int,
    end: c_int,
    silence: c_int,
    transcribe: c_int,
    untimed: c_int,
}

pub struct Whisper {
    ear: NonNull<Context>,
    threads: c_int,
    tokens: Tokens,
    languages: Vec<(&'static str, c_int)>,
    allowed: Vec<bool>,
}

unsafe impl Send for Whisper {}

pub struct Impression {
    pub languages: Vec<(&'static str, f32)>,
    pub silence: f32,
    most: usize,
}

pub struct Written {
    pub text: String,
    pub trust: f32,
}

fn window(samples: usize) -> usize {
    let needed = (samples * PER_SECOND).div_ceil(RATE as usize) + MARGIN;
    needed.next_multiple_of(STEP).clamp(LEAST, WINDOW)
}

fn most_words(samples: usize) -> usize {
    (samples * WORDS_PER_SECOND / RATE as usize + 12).min(MOST_WORDS)
}

fn chances(scores: &[f32]) -> Vec<f32> {
    let top = scores.iter().copied().fold(f32::MIN, f32::max);
    let shares: Vec<f32> = scores.iter().map(|score| (score - top).exp()).collect();
    let sum: f32 = shares.iter().sum();
    shares.into_iter().map(|share| share / sum).collect()
}

fn echo(tokens: &[c_int]) -> Option<usize> {
    (1..=tokens.len() / TIMES).find_map(|unit| {
        let length = (unit * TIMES).max(SEEN);
        let tail = &tokens[tokens.len().checked_sub(length)?..];
        tail.iter().zip(&tail[unit..]).all(|(one, next)| one == next).then_some(length - unit)
    })
}

impl Whisper {
    pub fn load(path: &Path, threads: i32) -> Option<Self> {
        let path = CString::new(path.to_str()?).ok()?;
        crate::llm::graphics::prepare();
        let ear = NonNull::new(unsafe { orryn_ear_open(path.as_ptr(), cfg!(target_os = "macos")) })?;
        let at = ear.as_ptr();
        let tokens = unsafe {
            Tokens {
                start: whisper_token_sot(at),
                end: whisper_token_eot(at),
                silence: whisper_token_nosp(at),
                transcribe: whisper_token_transcribe(at),
                untimed: whisper_token_not(at),
            }
        };
        let languages = LANGUAGES
            .iter()
            .filter_map(|language| {
                let code = CString::new(language.code).ok()?;
                let id = unsafe { whisper_lang_id(code.as_ptr()) };
                (id >= 0).then(|| (language.code, unsafe { whisper_token_lang(at, id) }))
            })
            .collect();
        let mut whisper = Self { ear, threads, tokens, languages, allowed: Vec::new() };
        whisper.allowed = (0..=whisper.tokens.end)
            .map(|token| {
                let piece = String::from_utf8_lossy(whisper.piece(token)).into_owned();
                token == whisper.tokens.end || !piece.contains(NEVER_SAID)
            })
            .collect();
        Some(whisper)
    }

    fn piece(&self, token: c_int) -> &[u8] {
        unsafe { CStr::from_ptr(whisper_token_to_str(self.ear.as_ptr(), token)) }.to_bytes()
    }

    fn follow(&self, tokens: &[c_int], past: usize) -> Option<&[f32]> {
        let ear = self.ear.as_ptr();
        unsafe {
            let count = tokens.len() as c_int;
            if whisper_decode(ear, tokens.as_ptr(), count, past as c_int, self.threads) != 0 {
                return None;
            }
            let width = whisper_n_vocab(ear) as usize;
            let scores = whisper_get_logits(ear).add(width * (tokens.len() - 1));
            Some(std::slice::from_raw_parts(scores, width))
        }
    }

    pub fn listen(&self, samples: &[f32]) -> Option<Impression> {
        let taken = unsafe {
            orryn_ear_take_in(
                self.ear.as_ptr(),
                samples.as_ptr(),
                samples.len() as c_int,
                window(samples.len()) as c_int,
                self.threads,
            )
        };
        if !taken {
            return None;
        }
        let scores = self.follow(&[self.tokens.start], 0)?;
        let known: Vec<f32> = self.languages.iter().map(|(_, token)| scores[*token as usize]).collect();
        let languages = self.languages.iter().map(|(code, _)| *code).zip(chances(&known)).collect();
        let silence = chances(scores)[self.tokens.silence as usize];
        Some(Impression { languages, silence, most: most_words(samples.len()) })
    }

    pub fn write(&self, impression: &Impression, code: &str) -> Option<Written> {
        let (_, language) = self.languages.iter().find(|(known, _)| *known == code)?;
        let opening = [*language, self.tokens.transcribe, self.tokens.untimed];
        let mut scores = self.follow(&opening, 1)?;
        let mut said: Vec<c_int> = Vec::new();
        let mut trust = 0.0;
        loop {
            let words = &scores[..self.allowed.len()];
            let (token, _) = words
                .iter()
                .enumerate()
                .filter(|(at, _)| self.allowed[*at] && !(said.is_empty() && *at == self.tokens.end as usize))
                .max_by(|a, b| a.1.total_cmp(b.1))?;
            trust += chances(words)[token].ln();
            let token = token as c_int;
            if let Some(extra) = echo(&said) {
                said.truncate(said.len() - extra);
                break;
            }
            if token == self.tokens.end || said.len() >= impression.most {
                break;
            }
            said.push(token);
            scores = self.follow(&[token], opening.len() + said.len())?;
        }
        let bytes: Vec<u8> = said.iter().flat_map(|token| self.piece(*token)).copied().collect();
        Some(Written {
            text: String::from_utf8_lossy(&bytes).replace('\u{fffd}', "").trim().to_string(),
            trust: trust / (said.len() + 1) as f32,
        })
    }
}

impl Drop for Whisper {
    fn drop(&mut self) {
        unsafe { whisper_free(self.ear.as_ptr()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_follows_the_length_of_what_was_said() {
        let seconds = |count: usize| window(count * RATE as usize);
        assert_eq!(seconds(1), LEAST);
        assert_eq!(seconds(10), 640);
        assert_eq!(seconds(29), WINDOW);
    }

    #[test]
    fn words_that_go_round_in_circles_are_noticed() {
        assert_eq!(echo(&[9, 1, 2, 1, 2, 1, 2, 1, 2]), Some(6));
        assert_eq!(echo(&[5; 8]), Some(7));
        assert_eq!(echo(&[5, 5, 5]), None);
        assert_eq!(echo(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), None);
    }
}
