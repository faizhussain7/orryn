//! Turns an answer into sentences worth hearing, picks the language, and makes the voice.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sherpa_onnx::{GenerationConfig, LinearResampler, OfflineTts, OfflineTtsConfig, Wave};

use super::audio::{Queue, RATE};
use super::models;

const IDLE: Duration = Duration::from_secs(180);
/// Shorter pieces are joined to the next one, so the voice does not stutter.
const SHORT: usize = 12;
const LONG: usize = 220;

/// The languages Supertonic speaks. The computer's own voices cover the others.
const SPOKEN: [&str; 31] = [
    "en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu",
    "id", "it", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi",
];

/// Hindi and Urdu sound alike and are often written down as the other one.
pub fn twin(code: &str, urdu: bool) -> &str {
    match code {
        "hi" | "ur" if urdu => "ur",
        "hi" | "ur" => "hi",
        _ => code,
    }
}

pub fn language(text: &str, usual: &str) -> String {
    use whatlang::Lang;
    let Some(found) = whatlang::detect(text) else {
        return usual.to_string();
    };
    let code = match found.lang() {
        Lang::Eng => "en",
        Lang::Kor => "ko",
        Lang::Jpn => "ja",
        Lang::Ara => "ar",
        Lang::Bul => "bg",
        Lang::Ces => "cs",
        Lang::Dan => "da",
        Lang::Deu => "de",
        Lang::Ell => "el",
        Lang::Spa => "es",
        Lang::Est => "et",
        Lang::Fin => "fi",
        Lang::Fra => "fr",
        Lang::Hin => "hi",
        Lang::Hrv => "hr",
        Lang::Hun => "hu",
        Lang::Ind => "id",
        Lang::Ita => "it",
        Lang::Lit => "lt",
        Lang::Lav => "lv",
        Lang::Nld => "nl",
        Lang::Pol => "pl",
        Lang::Por => "pt",
        Lang::Ron => "ro",
        Lang::Rus => "ru",
        Lang::Slk => "sk",
        Lang::Slv => "sl",
        Lang::Swe => "sv",
        Lang::Tur => "tr",
        Lang::Ukr => "uk",
        Lang::Vie => "vi",
        Lang::Cmn => "zh",
        Lang::Ben => "bn",
        Lang::Urd => "ur",
        Lang::Mar => "mr",
        Lang::Tel => "te",
        Lang::Tam => "ta",
        Lang::Tha => "th",
        Lang::Heb => "he",
        Lang::Kan => "kn",
        Lang::Guj => "gu",
        Lang::Pan => "pa",
        Lang::Mal => "ml",
        _ => usual,
    };
    let latin = found.script() == whatlang::Script::Latin;
    let same = script_of(usual) == found.script();
    // Short Latin text is easily mistaken for a neighbour, so the usual language wins there.
    if code != usual && same && (latin || usual != code) && !found.is_reliable() {
        usual.to_string()
    } else {
        code.to_string()
    }
}

fn script_of(code: &str) -> whatlang::Script {
    use whatlang::Script;
    match code {
        "ar" | "ur" => Script::Arabic,
        "hi" | "mr" => Script::Devanagari,
        "ru" | "uk" | "bg" => Script::Cyrillic,
        "zh" => Script::Mandarin,
        "bn" => Script::Bengali,
        "te" => Script::Telugu,
        "ta" => Script::Tamil,
        "ko" => Script::Hangul,
        "el" => Script::Greek,
        _ => Script::Latin,
    }
}

fn plain(line: &str) -> String {
    let line = line.trim();
    let line = line.trim_start_matches(['#', '>', ' ']);
    let line = ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "• "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if c == '['
            && let Some(end) = rest.find("](")
            && let Some(close) = rest[end..].find(')')
        {
            out.push_str(&rest[1..end]);
            rest = &rest[end + close + 1..];
            continue;
        }
        if rest.starts_with("http://") || rest.starts_with("https://") {
            rest = &rest[rest.find(char::is_whitespace).unwrap_or(rest.len())..];
            continue;
        }
        let picture = matches!(c as u32, 0x2190..=0x2bff | 0x1f000..=0x1ffff | 0xfe00..=0xfe0f | 0x200d);
        if !picture && !matches!(c, '*' | '`' | '_' | '~' | '|' | '[' | ']' | '{' | '}' | '<' | '>') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The sentences to say. While the answer is still being written only finished sentences come
/// back, and a sentence that was given once never changes.
pub fn sentences(answer: &str, done: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut lines = answer.split('\n').peekable();
    while let Some(line) = lines.next() {
        let whole = done || lines.peek().is_some();
        let start = line.trim_start();
        if start.starts_with("```") || start.starts_with("$$") {
            fenced = !fenced;
            continue;
        }
        if fenced || start.starts_with('|') || (!whole && start.starts_with(['`', '$'])) {
            continue;
        }
        split(line, whole, &mut out);
    }
    out
}

fn split(line: &str, whole: bool, out: &mut Vec<String>) {
    let mut push = |piece: &str| {
        let piece = plain(piece);
        if piece.chars().any(char::is_alphanumeric) {
            out.push(piece);
        }
    };
    let mut from = 0;
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let end = at + c.len_utf8();
        let size = line[from..end].chars().count();
        let next = chars.peek().map(|(_, c)| *c);
        let stop = match c {
            '。' | '！' | '？' => true,
            '.' | '!' | '?' | '…' | '।' | '؟' | '۔' | ':' | ';' => {
                next.is_some_and(char::is_whitespace)
            }
            ',' | '،' | '、' | '，' if size > LONG => true,
            _ => false,
        };
        let listed = c == '.' && line[from..at].trim().chars().all(|c| c.is_ascii_digit());
        if stop && size >= SHORT.min(if c.is_ascii() { SHORT } else { 4 }) && !listed {
            push(&line[from..end]);
            from = end;
        }
    }
    if whole {
        push(&line[from..]);
    }
}

pub struct Say {
    pub turn: u64,
    pub text: String,
    /// The language the user spoke, for text too short to tell.
    pub usual: String,
}

#[derive(Clone)]
pub struct Mouth {
    pub queue: Arc<Mutex<Queue>>,
    /// The speaker's rate, or 0 while it is closed.
    pub rate: Arc<AtomicI32>,
    pub turn: Arc<AtomicU64>,
    /// Sentences asked for that are not in the queue yet.
    pub waiting: Arc<AtomicUsize>,
    /// An answer is still being written.
    pub busy: Arc<AtomicBool>,
    pub voice: Arc<AtomicI32>,
    /// There is no voice here for the language of the answer, so it is only shown.
    pub mute: Arc<AtomicBool>,
}

fn load() -> Option<OfflineTts> {
    let folder = models::speak();
    let file = |name: &str| Some(folder.join(name).display().to_string());
    let mut config = OfflineTtsConfig::default();
    let model = &mut config.model.supertonic;
    model.duration_predictor = file("duration_predictor.int8.onnx");
    model.text_encoder = file("text_encoder.int8.onnx");
    model.vector_estimator = file("vector_estimator.int8.onnx");
    model.vocoder = file("vocoder.int8.onnx");
    model.tts_json = file("tts.json");
    model.unicode_indexer = file("unicode_indexer.bin");
    model.voice_style = file("voice.bin");
    config.model.num_threads = 4;
    config.max_num_sentences = 1;
    config.silence_scale = 0.2;
    OfflineTts::create(&config)
}

/// The device's own voice, for languages that Supertonic does not speak.
fn system_voice(code: &str, text: &str) -> Option<(Vec<f32>, i32)> {
    let to = std::env::temp_dir().join(format!("orryn-{}.wav", uuid::Uuid::new_v4()));
    let made = crate::platform::voice::speak(code, text, &to);
    let wave = made.then(|| Wave::read(&to.display().to_string())).flatten();
    let _ = std::fs::remove_file(&to);
    wave.map(|wave| (wave.samples().to_vec(), wave.sample_rate()))
}

pub fn run(jobs: Receiver<Say>, mouth: Mouth, wake: crate::agent::Wake) {
    let mut tts = None;
    loop {
        let job = match jobs.recv_timeout(IDLE) {
            Ok(job) => job,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                tts = None;
                continue;
            }
            Err(_) => return,
        };
        let current = {
            let (turn, mine) = (mouth.turn.clone(), job.turn);
            move || turn.load(Ordering::Acquire) == mine
        };
        if current()
            && let Some((samples, rate)) = voice(&job, &mouth, &mut tts, current.clone())
                .inspect(|_| mouth.mute.store(false, Ordering::Release))
                .or_else(|| {
                    mouth.mute.store(true, Ordering::Release);
                    Some((reading_time(&job.text), RATE))
                })
        {
            let opened = Instant::now();
            while mouth.rate.load(Ordering::Acquire) == 0 && opened.elapsed() < Duration::from_secs(3)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            let to = mouth.rate.load(Ordering::Acquire);
            let samples = if to == 0 || to == rate {
                samples
            } else {
                LinearResampler::create(rate, to)
                    .map(|change| change.resample(&samples, true))
                    .unwrap_or_default()
            };
            if current() && to != 0 && !samples.is_empty() {
                mouth.queue.lock().push(job.turn, job.text, samples);
            }
        }
        mouth.waiting.fetch_sub(1, Ordering::AcqRel);
        wake();
    }
}

/// Silence for as long as it takes to read `text`.
fn reading_time(text: &str) -> Vec<f32> {
    let ms = (text.chars().count() * 60).max(1500);
    vec![0.0; ms * RATE as usize / 1000]
}

fn voice(
    job: &Say,
    mouth: &Mouth,
    tts: &mut Option<OfflineTts>,
    current: impl Fn() -> bool + 'static,
) -> Option<(Vec<f32>, i32)> {
    let code = language(&job.text, &job.usual);
    if !SPOKEN.contains(&code.as_str())
        && let Some(made) = system_voice(&code, &job.text)
    {
        return Some(made);
    }
    if !SPOKEN.contains(&code.as_str()) {
        return None;
    }
    if tts.is_none() {
        *tts = load();
    }
    let config = GenerationConfig {
        sid: mouth.voice.load(Ordering::Relaxed),
        speed: 1.05,
        num_steps: 5,
        extra: Some([("lang".to_string(), serde_json::json!(code))].into()),
        ..Default::default()
    };
    let made = tts.as_ref()?.generate_with_config(
        &job.text,
        &config,
        Some(move |_: &[f32], _: f32| current()),
    )?;
    Some((made.samples().to_vec(), made.sample_rate()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_worth_hearing_are_said() {
        let answer = "## Result\n**Paris** is the capital of France. See [the guide](https://a.b/c) for more! 🎉\n\n```rust\nfn main() {}\n```\n| a | b |\n|---|---|\n- First thing to do\n- It costs 3.5 euros\n";
        assert_eq!(
            sentences(answer, true),
            [
                "Result",
                "Paris is the capital of France.",
                "See the guide for more!",
                "First thing to do",
                "It costs 3.5 euros"
            ]
        );
    }

    #[test]
    fn a_growing_answer_never_changes_what_was_already_said() {
        let texts = [
            "Hi. It is sunny today, about 21.5 degrees. Take a hat! \n```ui\ncard \"x\"\n```\nAnything else?\n1. Walk to the park\n2. Eat lunch there.",
            "今日は晴れです。帽子を持って行ってください。楽しんで！",
            "आज धूप है। टोपी ले जाइए। और कुछ चाहिए?",
            "الجو مشمس اليوم. خذ قبعة معك! هل تريد شيئا آخر؟ نعم",
        ];
        for text in texts {
            let full = sentences(text, true);
            assert!(full.len() >= 2, "{full:?}");
            for (at, _) in text.char_indices() {
                let part = sentences(&text[..at], false);
                assert_eq!(part, full[..part.len()], "at {at} of {text}");
            }
        }
    }

    #[test]
    fn hindi_and_urdu_follow_the_choice() {
        assert_eq!(twin(&language("آج موسم کیسا رہے گا اور مجھے کیا پہننا چاہیے", "en"), false), "hi");
        assert_eq!(twin(&language("आज मौसम कैसा रहेगा", "en"), true), "ur");
        assert_eq!(twin("ar", false), "ar");
        assert!(reading_time("ٹھیک ہے").len() >= RATE as usize);
    }

    #[test]
    fn the_voice_follows_the_language_of_the_answer() {
        for (text, usual, code) in [
            ("Il fait beau aujourd'hui et il y a du soleil partout.", "en", "fr"),
            ("OK", "es", "es"),
            ("今天天气很好，我们去公园吧。", "en", "zh"),
            ("আজ আবহাওয়া খুব ভালো।", "en", "bn"),
            ("आज मौसम बहुत अच्छा है।", "hi", "hi"),
            ("16:20", "hi", "hi"),
        ] {
            assert_eq!(language(text, usual), code, "{text}");
        }
    }
}
