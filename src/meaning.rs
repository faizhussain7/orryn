use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use sha2::{Digest, Sha256};

use crate::care::Pace;
use crate::crypto::VaultKey;
use crate::llm::sense::{self, Sense};
use crate::models::parts::{Files, Part, Setup};
use crate::state::{OrrynState, SharedState};

const HELPER: &str = "granite-embedding-97M-multilingual-r2-Q8_0.gguf";
const PARTS: &[Part] = &[Part {
    name: HELPER,
    from: "https://huggingface.co/mykor/granite-embedding-97m-multilingual-r2-GGUF/resolve/45ce642d3fab2033d167ec09641a159010f7d9d9",
    size: 115_061_088,
    sha256: "25155b89638e501ac33495fa278d551d7545e1e2f62722a499bba1f064c080f2",
    packed: false,
}];

pub const SIZE: u64 = PARTS[0].size;
const WIDTH: usize = 384;
const STEP: usize = 8;
const KEEP_EVERY: usize = 400;
const MOST: usize = if cfg!(target_os = "android") { 4_000 } else { 20_000 };
pub const PATIENCE: Duration = Duration::from_secs(12);
const REST: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(45) };
const BUSY: Duration = Duration::from_millis(500);
const CLOSE: f32 = 0.76;
const NEAR: f32 = 0.08;
const SHORTEST: usize = 12;
const LINE: usize = 110;
const INDEX: &str = "meaning.enc";
const MADE_UP: &[&str] = &["html", "svg", "ui", "mermaid", "css", "javascript"];

type Mark = [u8; 16];

#[derive(Clone)]
struct Vector(Box<[i8; WIDTH]>);

impl Vector {
    fn new(from: &[f32]) -> Option<Self> {
        let most = from.iter().fold(0.0f32, |most, one| most.max(one.abs()));
        if from.len() != WIDTH || most <= 0.0 {
            return None;
        }
        let mut kept = Box::new([0i8; WIDTH]);
        for (to, one) in kept.iter_mut().zip(from) {
            *to = (one / most * 127.0).round() as i8;
        }
        Some(Self(kept))
    }

    fn near(&self, other: &Self) -> f32 {
        let (mut both, mut mine, mut theirs) = (0i32, 0i32, 0i32);
        for (a, b) in self.0.iter().zip(other.0.iter()) {
            let (a, b) = (i32::from(*a), i32::from(*b));
            both += a * b;
            mine += a * a;
            theirs += b * b;
        }
        both as f32 / ((mine as f32).sqrt() * (theirs as f32).sqrt()).max(1.0)
    }
}

struct Ask {
    texts: Vec<String>,
    done: SyncSender<Vec<Option<Vector>>>,
}

#[derive(Default)]
struct Shelf {
    known: HashMap<Mark, Vector>,
    aside: HashMap<Mark, Vector>,
    asks: VecDeque<Ask>,
    ahead: VecDeque<String>,
    chats: Option<SharedState>,
    stale: bool,
    opened: bool,
    running: bool,
}

impl Shelf {
    fn vector(&self, mark: &Mark) -> Option<&Vector> {
        self.known.get(mark).or_else(|| self.aside.get(mark))
    }

    fn waiting(&self) -> bool {
        self.stale || !self.asks.is_empty() || !self.ahead.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub chat: String,
    pub title: String,
    pub at: i64,
    pub text: String,
    pub score: f32,
}

pub struct Meaning {
    pub files: Files,
    helper: PathBuf,
    index: PathBuf,
    key: fn() -> Result<VaultKey, String>,
    shelf: Mutex<Shelf>,
    bell: Condvar,
}

pub fn shared() -> &'static Meaning {
    static SHARED: LazyLock<Meaning> = LazyLock::new(|| {
        let folder = if cfg!(test) {
            std::env::temp_dir().join("orryn-no-search-helper")
        } else {
            crate::paths::app_root().join("search")
        };
        Meaning {
            helper: folder.join(HELPER),
            files: Files::new(folder, PARTS),
            index: crate::paths::data_dir().join(INDEX),
            key: VaultKey::load_or_create,
            shelf: Mutex::default(),
            bell: Condvar::new(),
        }
    });
    &SHARED
}

fn mark(text: &str) -> Mark {
    let whole = Sha256::digest(text.as_bytes());
    let mut short = Mark::default();
    short.copy_from_slice(&whole[..16]);
    short
}

fn spoken(body: &str) -> String {
    let mut said = String::with_capacity(body.len());
    let mut hidden = false;
    for line in body.lines() {
        if let Some(kind) = line.trim_start().strip_prefix("```") {
            let kind = kind.trim().to_ascii_lowercase();
            hidden = !hidden && MADE_UP.contains(&kind.as_str());
            continue;
        }
        if !hidden {
            said.push_str(line);
            said.push('\n');
        }
    }
    said
}

fn pieces(body: &str) -> Vec<String> {
    let mut found = crate::documents::passages(&spoken(body));
    found.retain(|piece| piece.chars().filter(|c| c.is_alphanumeric()).count() >= SHORTEST);
    found
}

pub fn line(piece: &str) -> String {
    let words = piece.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = words.chars().take(LINE).collect();
    if short.len() < words.len() { format!("{}…", short.trim_end()) } else { short }
}

fn everything(state: &OrrynState) -> Vec<String> {
    let mut all = Vec::new();
    for chat in &state.sessions {
        for message in &chat.messages {
            all.extend(pieces(&message.body));
        }
        if all.len() >= MOST {
            all.truncate(MOST);
            break;
        }
    }
    all
}

fn pack(known: &HashMap<Mark, Vector>) -> Vec<u8> {
    let mut packed = Vec::with_capacity(8 + known.len() * (16 + WIDTH));
    packed.extend(&PARTS[0].sha256.as_bytes()[..8]);
    for (mark, vector) in known {
        packed.extend(mark);
        packed.extend(vector.0.iter().map(|one| *one as u8));
    }
    packed
}

fn unpack(packed: &[u8]) -> Option<HashMap<Mark, Vector>> {
    let rest = packed.strip_prefix(&PARTS[0].sha256.as_bytes()[..8])?;
    let entries = rest.chunks_exact(16 + WIDTH).map(|entry| {
        let (mark, body) = entry.split_at(16);
        let mut vector = Box::new([0i8; WIDTH]);
        for (to, one) in vector.iter_mut().zip(body) {
            *to = *one as i8;
        }
        let mut short = Mark::default();
        short.copy_from_slice(mark);
        (short, Vector(vector))
    });
    Some(entries.collect())
}

fn closest(scores: impl IntoIterator<Item = f32>) -> Vec<(usize, f32)> {
    let mut kept: Vec<(usize, f32)> = scores.into_iter().enumerate().filter(|(_, score)| *score >= CLOSE).collect();
    kept.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = kept.first().map_or(0.0, |one| one.1);
    kept.retain(|(_, score)| *score >= best - NEAR);
    kept
}

impl Meaning {
    pub fn ready(&self) -> bool {
        self.files.ready()
    }

    pub fn left(&self) -> u64 {
        self.files.left()
    }

    pub fn get(&'static self, state: SharedState, wake: crate::agent::Wake) {
        self.files.get(std::sync::Arc::new(move || {
            self.learn(&state);
            wake();
        }));
    }

    pub fn remove(&self) {
        self.files.remove();
        let mut shelf = self.shelf.lock();
        shelf.known.clear();
        shelf.aside.clear();
        shelf.ahead.clear();
        let _ = std::fs::remove_file(&self.index);
    }

    pub fn learn(&'static self, state: &SharedState) {
        self.nudge(|shelf| {
            shelf.chats = Some(state.clone());
            shelf.stale = true;
        });
    }

    pub fn read_ahead(&'static self, text: &str) {
        if self.ready() {
            let passages = crate::documents::passages(text);
            self.nudge(|shelf| shelf.ahead = passages.into());
        }
    }

    fn nudge(&'static self, change: impl FnOnce(&mut Shelf)) {
        if !self.ready() {
            return;
        }
        let mut shelf = self.shelf.lock();
        change(&mut shelf);
        if shelf.running {
            self.bell.notify_all();
            return;
        }
        shelf.running = std::thread::Builder::new().name("orryn-meaning".into()).spawn(move || self.run()).is_ok();
    }

    fn run(&self) {
        self.open_index();
        let mut unread = VecDeque::new();
        loop {
            self.gather(&mut unread);
            {
                let mut shelf = self.shelf.lock();
                if unread.is_empty() && !shelf.waiting() {
                    shelf.running = false;
                    return;
                }
            }
            if sense::with(&self.helper, |sense| self.serve(sense, &mut unread)).is_err() {
                let mut shelf = self.shelf.lock();
                shelf.asks.clear();
                shelf.ahead.clear();
                shelf.running = false;
                return;
            }
        }
    }

    fn serve(&self, sense: &mut Sense, unread: &mut VecDeque<String>) {
        let mut pace = Pace::new(self.easy());
        let mut unkept = 0;
        loop {
            self.gather(unread);
            let next = self.shelf.lock().asks.pop_front();
            if let Some(ask) = next {
                let _ = ask.done.send(vectors(sense, &ask.texts));
                continue;
            }
            let ahead: Vec<String> = {
                let mut shelf = self.shelf.lock();
                let some = shelf.ahead.len().min(STEP);
                shelf.ahead.drain(..some).collect()
            };
            if !ahead.is_empty() {
                let found = vectors(sense, &ahead);
                self.set_aside(&ahead, &found);
                continue;
            }
            if unread.is_empty() {
                if unkept > 0 {
                    self.keep();
                    unkept = 0;
                }
                if !self.pause(REST) {
                    return;
                }
                continue;
            }
            if crate::llm::working() {
                self.pause(BUSY);
                continue;
            }
            let texts: Vec<String> = unread.drain(..unread.len().min(STEP)).collect();
            let found = vectors(sense, &texts);
            {
                let mut shelf = self.shelf.lock();
                for (text, vector) in texts.iter().zip(found) {
                    shelf.known.extend(vector.map(|vector| (mark(text), vector)));
                }
            }
            unkept += texts.len();
            if unkept >= KEEP_EVERY {
                self.keep();
                unkept = 0;
            }
            pace.beat();
        }
    }

    fn easy(&self) -> bool {
        let state = self.shelf.lock().chats.clone();
        state.is_none_or(|state| state.read().settings.go_easy)
    }

    fn pause(&self, most: Duration) -> bool {
        let mut shelf = self.shelf.lock();
        shelf.waiting() || !self.bell.wait_for(&mut shelf, most).timed_out() || shelf.waiting()
    }

    fn gather(&self, unread: &mut VecDeque<String>) {
        let state = {
            let mut shelf = self.shelf.lock();
            if !std::mem::take(&mut shelf.stale) {
                return;
            }
            shelf.chats.clone()
        };
        let Some(state) = state else {
            return;
        };
        let all = everything(&state.read());
        let marks: Vec<Mark> = all.iter().map(|text| mark(text)).collect();
        let wanted: HashSet<&Mark> = marks.iter().collect();
        let mut seen = HashSet::new();
        let mut shelf = self.shelf.lock();
        let before = shelf.known.len();
        shelf.known.retain(|mark, _| wanted.contains(mark));
        let dropped = shelf.known.len() < before;
        *unread = marks
            .iter()
            .zip(all)
            .filter(|(mark, _)| !shelf.known.contains_key(*mark) && seen.insert(**mark))
            .map(|(_, text)| text)
            .collect();
        drop(shelf);
        if dropped {
            self.keep();
        }
    }

    fn open_index(&self) {
        if std::mem::replace(&mut self.shelf.lock().opened, true) {
            return;
        }
        let known = std::fs::read(&self.index)
            .ok()
            .and_then(|sealed| (self.key)().ok()?.decrypt(&sealed).ok())
            .and_then(|packed| unpack(&packed));
        if let Some(known) = known {
            self.shelf.lock().known = known;
        }
    }

    fn keep(&self) {
        let packed = pack(&self.shelf.lock().known);
        if let Ok(sealed) = (self.key)().and_then(|key| key.encrypt(&packed)) {
            let _ = crate::storage::write_atomic(&self.index, &sealed);
        }
    }

    fn set_aside(&self, texts: &[String], found: &[Option<Vector>]) {
        let mut shelf = self.shelf.lock();
        if shelf.aside.len() > MOST {
            shelf.aside.clear();
        }
        for (text, vector) in texts.iter().zip(found) {
            shelf.aside.extend(vector.clone().map(|vector| (mark(text), vector)));
        }
    }

    fn feel(&'static self, texts: &[String], until: Instant) -> Option<()> {
        let missing: Vec<String> = {
            let shelf = self.shelf.lock();
            texts.iter().filter(|text| shelf.vector(&mark(text)).is_none()).cloned().collect()
        };
        for some in missing.chunks(STEP * 4) {
            let (done, wait) = sync_channel(1);
            self.nudge(|shelf| shelf.asks.push_back(Ask { texts: some.to_vec(), done }));
            let found = wait.recv_timeout(until.checked_duration_since(Instant::now())?).ok()?;
            self.set_aside(some, &found);
        }
        Some(())
    }

    fn vector(&self, text: &str) -> Option<Vector> {
        self.shelf.lock().vector(&mark(text)).cloned()
    }

    pub fn closeness(&'static self, question: &str, texts: &[String], patience: Duration) -> Option<Vec<f32>> {
        if !self.ready() || texts.is_empty() {
            return None;
        }
        let until = Instant::now() + patience;
        self.feel(&[question.to_string()], until)?;
        let asked = self.vector(question)?;
        let _ = self.feel(texts, until);
        let shelf = self.shelf.lock();
        Some(texts.iter().map(|text| shelf.vector(&mark(text)).map_or(0.0, |one| asked.near(one))).collect())
    }

    pub fn related(&'static self, question: &str, texts: &[String], patience: Duration) -> Option<Vec<usize>> {
        let scores = self.closeness(question, texts, patience)?;
        Some(closest(scores).into_iter().map(|(at, _)| at).collect())
    }

    pub fn chats(&'static self, question: &str, state: &SharedState, patience: Duration) -> Option<Vec<Found>> {
        if !self.ready() {
            return None;
        }
        self.feel(&[question.to_string()], Instant::now() + patience)?;
        let asked = self.vector(question)?;
        let state = state.read();
        let shelf = self.shelf.lock();
        let best: Vec<Option<(f32, String)>> = state
            .sessions
            .iter()
            .map(|chat| {
                let said = chat.messages.iter().flat_map(|message| pieces(&message.body));
                let scored = said.filter_map(|piece| Some((asked.near(shelf.known.get(&mark(&piece))?), piece)));
                scored.max_by(|a, b| a.0.total_cmp(&b.0))
            })
            .collect();
        let found = closest(best.iter().map(|one| one.as_ref().map_or(0.0, |one| one.0)));
        let entry = |(at, score): (usize, f32)| {
            let chat = &state.sessions[at];
            let piece = best[at].as_ref().map_or("", |one| &one.1);
            Found { chat: chat.id.clone(), title: chat.title.clone(), at: chat.updated_at, text: piece.to_string(), score }
        };
        Some(found.into_iter().map(entry).collect())
    }

    pub fn now(&self) -> Setup {
        self.files.now()
    }
}

fn words(text: &str) -> HashSet<String> {
    let lowered = text.to_lowercase();
    lowered.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 2).map(str::to_string).collect()
}

pub fn sharing_words(question: &str, texts: &[String]) -> Vec<usize> {
    let asked = words(question);
    let mut shared: Vec<(usize, usize)> = texts
        .iter()
        .enumerate()
        .map(|(at, text)| (at, words(text).intersection(&asked).count()))
        .filter(|(_, count)| *count > 0)
        .collect();
    shared.sort_by_key(|(at, count)| (std::cmp::Reverse(*count), *at));
    shared.into_iter().map(|(at, _)| at).collect()
}

pub fn earlier(question: &str, state: &SharedState, here: &str) -> Vec<Found> {
    let mut found = shared().chats(question, state, PATIENCE).unwrap_or_default();
    found.retain(|one| one.chat != here);
    if !found.is_empty() {
        return found;
    }
    let state = state.read();
    let mut all = Vec::new();
    let mut whose = Vec::new();
    for chat in state.sessions.iter().filter(|chat| chat.id != here) {
        for piece in chat.messages.iter().flat_map(|message| pieces(&message.body)) {
            all.push(piece);
            whose.push(chat);
        }
    }
    let mut seen = HashSet::new();
    let best = sharing_words(question, &all).into_iter().filter(|at| seen.insert(&whose[*at].id));
    best.map(|at| Found {
        chat: whose[at].id.clone(),
        title: whose[at].title.clone(),
        at: whose[at].updated_at,
        text: all[at].clone(),
        score: 0.0,
    })
    .collect()
}

#[derive(Clone, Default)]
pub struct Recall {
    asked: String,
    busy: Arc<AtomicBool>,
    fresh: Arc<AtomicBool>,
    found: Arc<Mutex<(String, Vec<Found>)>>,
}

impl Recall {
    pub fn want(&mut self, words: &str, state: &SharedState, wake: &crate::agent::Wake) {
        let words = words.trim();
        let idle = !shared().ready() || words.chars().count() < 3 || words == self.asked;
        if idle || self.busy.swap(true, Ordering::Relaxed) {
            return;
        }
        self.asked = words.to_string();
        let (recall, words, state, wake) = (self.clone(), words.to_string(), state.clone(), wake.clone());
        std::thread::spawn(move || {
            let found = shared().chats(&words, &state, PATIENCE).unwrap_or_default();
            *recall.found.lock() = (words, found);
            recall.busy.store(false, Ordering::Relaxed);
            recall.fresh.store(true, Ordering::Relaxed);
            wake();
        });
    }

    pub fn found(&self, words: &str) -> Vec<Found> {
        let found = self.found.lock();
        let asked = &found.0;
        if !asked.is_empty() && words.trim().starts_with(asked.as_str()) { found.1.clone() } else { Vec::new() }
    }

    pub fn changed(&self) -> bool {
        self.fresh.swap(false, Ordering::Relaxed)
    }

    #[cfg(not(target_os = "android"))]
    pub fn show(&mut self, words: &str, found: Vec<Found>) {
        self.asked = words.into();
        *self.found.lock() = (words.into(), found);
    }
}

fn vectors(sense: &mut Sense, texts: &[String]) -> Vec<Option<Vector>> {
    match sense.read(texts) {
        Ok(found) => found.iter().map(|one| Vector::new(one)).collect(),
        Err(_) => vec![None; texts.len()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ChatSession, SavedMessage};

    fn vector(seed: i32) -> Vector {
        let raw: Vec<f32> = (0..WIDTH as i32).map(|at| ((at * seed) % 17 - 8) as f32).collect();
        Vector::new(&raw).unwrap()
    }

    fn chat(id: &str, title: &str, said: &[&str]) -> ChatSession {
        let messages = said.iter().map(|body| SavedMessage { body: body.to_string(), ..SavedMessage::default() });
        ChatSession { id: id.into(), title: title.into(), messages: messages.collect(), ..ChatSession::default() }
    }

    fn sample() -> SharedState {
        let mut state = OrrynState::ephemeral();
        state.sessions = vec![
            chat("trip", "May plans", &["Where should we go?", "We agreed to fly to Lisbon on 14 May and stay near the river."]),
            chat("car", "Monday", &["The car would not start this morning, so I called a garage."]),
            chat("health", "Papa", &["मेरे पिताजी को मधुमेह है और डॉक्टर ने चीनी कम करने को कहा"]),
            chat("here", "Now", &["What did we decide about the holiday in Portugal?"]),
        ];
        std::sync::Arc::new(parking_lot::RwLock::new(state))
    }

    #[test]
    fn a_kept_index_comes_back_the_same_and_another_helpers_index_does_not() {
        let known = HashMap::from([(mark("one"), vector(3)), (mark("two"), vector(5))]);
        let packed = pack(&known);
        let back = unpack(&packed).unwrap();
        assert_eq!(back.len(), 2);
        assert!((back[&mark("one")].near(&vector(3)) - 1.0).abs() < 1e-3);
        let mut other = packed;
        other[0] ^= 1;
        assert!(unpack(&other).is_none());
    }

    #[test]
    fn page_code_is_left_out_but_words_and_other_code_are_read() {
        let body = "Here is your page with a small calendar.\n```html\n<div>hidden</div>\n```\nAnd the script to run it nightly:\n```bash\ncp notes backup\n```";
        let all = pieces(body).join(" ");
        assert!(all.contains("small calendar") && all.contains("cp notes backup") && !all.contains("hidden"));
        assert!(pieces("ok").is_empty());
    }

    #[test]
    fn only_clearly_close_matches_are_kept_best_first() {
        assert_eq!(closest([0.70, 0.84, 0.79, 0.90]).iter().map(|one| one.0).collect::<Vec<_>>(), [3, 1]);
        assert!(closest([0.70, 0.73]).is_empty());
    }

    #[test]
    fn earlier_chats_are_found_by_their_words_without_the_helper_and_never_the_open_one() {
        let found = earlier("what happened with the car and the garage", &sample(), "here");
        assert_eq!(found[0].chat, "car");
        assert!(found.iter().all(|one| one.chat != "here"));
        assert!(earlier("volcano", &sample(), "here").is_empty());
    }

    #[test]
    #[ignore = "needs the real helper file in ORRYN_SENSE"]
    fn meaning_finds_chats_files_and_memories_in_other_words_and_languages() {
        let helper = PathBuf::from(std::env::var("ORRYN_SENSE").unwrap());
        let folder = helper.parent().unwrap().to_path_buf();
        let index = folder.join("test-index.enc");
        let _ = std::fs::remove_file(&index);
        let open = || -> &'static Meaning {
            let files = Files::new(folder.clone(), PARTS);
            assert!(files.ready());
            Box::leak(Box::new(Meaning {
                files,
                helper: helper.clone(),
                index: index.clone(),
                key: || Ok(VaultKey::from_bytes([7; 32])),
                shelf: Mutex::default(),
                bell: Condvar::new(),
            }))
        };
        let meaning = open();
        let state = sample();
        meaning.learn(&state);
        let until = Instant::now() + Duration::from_secs(20);
        while !index.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let first = |meaning: &'static Meaning, words: &str| {
            let started = Instant::now();
            let found = meaning.chats(words, &state, Duration::from_secs(20)).unwrap();
            println!("{words}: {:?} in {:?}", found.iter().map(|one| (&one.chat, one.score)).collect::<Vec<_>>(), started.elapsed());
            found.into_iter().map(|one| one.chat).find(|chat| chat != "here")
        };
        assert_eq!(first(meaning, "summer vacation abroad").as_deref(), Some("trip"));
        assert_eq!(first(meaning, "vehicle broke down").as_deref(), Some("car"));
        assert_eq!(first(meaning, "father's diabetes").as_deref(), Some("health"));
        assert_eq!(first(meaning, "volcano eruptions on Mars"), None);

        let again = open();
        assert_eq!(first(again, "vehicle broke down").as_deref(), Some("car"));

        let facts = ["Allergic to peanuts", "Works as a nurse in Hyderabad", "Runs every Sunday"].map(String::from);
        assert_eq!(meaning.related("what is my job", &facts, Duration::from_secs(20)).unwrap()[0], 1);
        std::fs::remove_file(&index).unwrap();
        while meaning.shelf.lock().running || again.shelf.lock().running {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
