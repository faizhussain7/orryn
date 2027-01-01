use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use rune::{El, Tx, col, icon, row};
use rune_kit::Kit;

use super::cards::{changed, trial};
use super::motion::arrive;
use super::settings::rows::{group, tile};
use super::theme::{Kind, Pal, button, icon_button, label};
use super::{App, MOBILE, Sheet, icons};
use crate::bench::{self, Shelf};
use crate::device::human_bytes;
use crate::files::{self, Changes, Copied, Differs};
use crate::genui::UiBlock;

const NOTE: usize = 6_000;

#[derive(Clone, Default, PartialEq)]
struct Seen {
    chat: String,
    steps: usize,
    pending: bool,
    turn: u64,
}

struct Kept {
    chat: String,
    copy: String,
    from: String,
    changes: Result<Changes, String>,
    left: Vec<Differs>,
}

type Found = (String, Shelf, HashMap<String, Vec<Differs>>);

#[derive(Default)]
pub struct Bench {
    pub shelf: Shelf,
    pub differs: HashMap<String, Vec<Differs>>,
    pub sure: bool,
    turn: u64,
    seen: Seen,
    looking: bool,
    found: Arc<Mutex<Option<Found>>>,
    kept: Arc<Mutex<Vec<Kept>>>,
    whole: Arc<AtomicU64>,
}

impl Bench {
    pub fn whole(&self) -> u64 {
        self.whole.load(Ordering::Relaxed)
    }

    pub fn measured(&self, bytes: u64) {
        self.whole.store(bytes, Ordering::Relaxed);
    }

    pub fn again(&mut self) {
        self.turn += 1;
    }
}

fn differing(chat: &str, copies: &[Copied]) -> HashMap<String, Vec<Differs>> {
    copies.iter().filter_map(|copy| Some((copy.name.clone(), files::differs(chat, &copy.name).ok()?.1))).collect()
}

impl App {
    pub fn open_bench(&mut self, tx: &mut Tx) {
        self.bench.sure = false;
        self.bench.again();
        self.sheet = Some(Sheet::Bench);
        self.tap(tx);
        tx.request_poll();
    }

    pub fn measure_benches(&self) {
        let (whole, wake) = (self.bench.whole.clone(), self.wake());
        std::thread::spawn(move || {
            whole.store(bench::all_of_them(), Ordering::Relaxed);
            wake();
        });
    }

    pub fn tidy_benches(&self) {
        let chats = self.state.read().sessions.iter().map(|session| session.id.clone()).chain([self.chat.session_id.clone()]).collect();
        std::thread::spawn(move || bench::tidy(&chats, false));
    }

    pub fn clear_benches(&mut self, tx: &mut Tx) {
        if self.chat.pending() {
            self.say("Wait for the current task to finish", tx);
            return;
        }
        let (whole, freed) = (self.bench.whole.clone(), self.bench.whole());
        self.bench.again();
        self.background(move || {
            bench::tidy(&Default::default(), true);
            whole.store(bench::all_of_them(), Ordering::Relaxed);
            (format!("Freed {}", human_bytes(freed)), None)
        });
    }

    pub(super) fn watch_bench(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.trial_settled(tx);
        if let Some((chat, shelf, differs)) = self.bench.found.lock().take() {
            self.bench.looking = false;
            if chat == self.chat.session_id {
                changed |= self.bench.shelf != shelf || self.bench.differs != differs;
                (self.bench.shelf, self.bench.differs) = (shelf, differs);
            }
        }
        let now = Seen {
            chat: self.chat.session_id.clone(),
            steps: self.chat.messages.last().map_or(0, |last| last.steps.len()),
            pending: self.chat.pending(),
            turn: self.bench.turn,
        };
        if self.bench.looking || now == self.bench.seen {
            return changed;
        }
        if now.chat != self.bench.seen.chat {
            changed |= !self.bench.shelf.is_empty();
            (self.bench.shelf, self.bench.differs) = Default::default();
        }
        self.bench.seen = now;
        self.bench.looking = true;
        let (found, wake, chat) = (self.bench.found.clone(), self.wake(), self.chat.session_id.clone());
        let whole = matches!(self.sheet, Some(Sheet::Bench)) && !self.chat.pending();
        std::thread::spawn(move || {
            let shelf = bench::look(&chat);
            let differs = if whole { differing(&chat, &shelf.copies) } else { HashMap::new() };
            *found.lock() = Some((chat, shelf, differs));
            wake();
        });
        changed
    }

    pub fn keep_trial(&mut self, copy: String, picked: Vec<String>, tx: &mut Tx) {
        if self.chat.pending() {
            self.say("Wait for the current task to finish", tx);
            return;
        }
        self.say("Keeping the changes…", tx);
        let (kept, wake, chat) = (self.bench.kept.clone(), self.wake(), self.chat.session_id.clone());
        std::thread::spawn(move || {
            let from = files::copy_named(&chat, &copy).map(|copy| copy.from).unwrap_or_default();
            let changes = files::keep_from(&chat, &copy, |one| picked.contains(&one.path));
            let left = files::differs(&chat, &copy).map(|(_, left)| left).unwrap_or_default();
            kept.lock().push(Kept { chat, copy, from, changes, left });
            wake();
        });
    }

    pub fn clear_trial(&mut self, copy: String, from: String, tx: &mut Tx) {
        if self.chat.pending() {
            self.say("Wait for the current task to finish", tx);
            return;
        }
        self.chat.settle_trial(&copy, vec![UiBlock::Trial { name: copy.clone(), from, files: Vec::new(), over: true }], &self.state);
        self.bench.again();
        let chat = self.chat.session_id.clone();
        self.background(move || {
            files::forget(&chat, &copy);
            ("The copy was cleared".into(), None)
        });
    }

    fn trial_settled(&mut self, tx: &mut Tx) -> bool {
        if self.chat.pending() {
            return false;
        }
        let done = {
            let mut kept = self.bench.kept.lock();
            kept.iter().position(|one| one.chat == self.chat.session_id).map(|at| kept.remove(at))
        };
        let Some(Kept { copy, from, changes, left, .. }) = done else {
            return false;
        };
        match changes {
            Ok(changes) => {
                let title = changed::title(&changes.files);
                let mut after = vec![crate::tools::trial::card(&from, changes)];
                if !left.is_empty() {
                    after.push(UiBlock::Trial { name: copy.clone(), from, files: left, over: false });
                }
                self.chat.settle_trial(&copy, after, &self.state);
                self.say(title, tx);
            }
            Err(problem) => self.say(problem, tx),
        }
        self.bench.again();
        true
    }
}

fn many(count: usize, one: &str, more: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {more}")),
    }
}

fn held(shelf: &Shelf) -> String {
    let notes = (!shelf.notes.is_empty()).then(|| "notes".to_string());
    let parts = [notes, many(shelf.files.len(), "file", "files"), many(shelf.copies.len(), "copy", "copies")];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

pub fn strip(app: &App, pal: &Pal) -> Option<El> {
    let shelf = &app.bench.shelf;
    if shelf.is_empty() {
        return None;
    }
    let held = held(shelf);
    Some(
        row()
            .key("bench-strip")
            .role("button")
            .label(format!("Open the Workbench, {held}"))
            .focusable(true)
            .w_full()
            .h(32.0)
            .px(12.0)
            .gap(8.0)
            .radius(10.0)
            .center_y()
            .hover(pal.raised.alpha(0.5))
            .press_fill(pal.raised)
            .transition(arrive())
            .on_press(|app: &mut App, tx: &mut Tx| app.open_bench(tx))
            .child(icon(&icons::BENCH, 15.0).color(pal.accent).shrink())
            .child(label("Workbench", 12.5, pal.text).shrink())
            .child(label(held, 12.5, pal.muted).grow(1.0).min_w(0.0).truncate())
            .child(icon(&icons::NEXT, 13.0).color(pal.muted).shrink()),
    )
}

fn busy(app: &mut App, tx: &mut Tx) -> bool {
    if app.chat.pending() {
        app.say("Wait for the current task to finish", tx);
    }
    app.chat.pending()
}

fn file(pal: &Pal, name: &str, folder: bool, bytes: u64) -> El {
    let act = |word: &'static str, glyph: &'static rune::Icon, press: fn(&mut App, String, &mut Tx)| {
        let name = name.to_string();
        icon_button(pal, format!("bench-{word}-{name}"), glyph, word)
            .on_press(move |app: &mut App, tx: &mut Tx| press(app, name.clone(), tx))
    };
    let mut line = row()
        .w_full()
        .min_h(56.0)
        .pl(16.0)
        .pr(8.0)
        .gap(12.0)
        .center_y()
        .child(tile(pal, if folder { &icons::FOLDER } else { &icons::FILE }, 34.0, pal.accent))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(name, 14.0, pal.text).w_full().truncate())
                .child(label(human_bytes(bytes), 12.5, pal.muted)),
        );
    if !MOBILE {
        line = line.child(act("Open", &icons::OPEN, |app, name, _| {
            let chat = app.chat.session_id.clone();
            app.background(move || {
                let _bench = bench::of(Some(&chat), false);
                let opened = files::open(&format!("{}/{name}", bench::NAME));
                let (Ok(message) | Err(message)) = opened.map(|name| format!("Opened {name}"));
                (message, None)
            });
        }));
    }
    line.child(act("Keep in Downloads", &icons::SAVE, |app, name, _| {
        let chat = app.chat.session_id.clone();
        app.background(move || {
            let (Ok(message) | Err(message)) = bench::take_out(&chat, &name).map(|path| format!("Saved {path}"));
            (message, None)
        });
    }))
    .child(act("Remove", &icons::TRASH, |app, name, tx| {
        if !busy(app, tx) {
            bench::drop_file(&app.chat.session_id, &name);
            app.bench.again();
            app.tap(tx);
            tx.request_poll();
        }
    }))
}

fn copy(app: &App, pal: &Pal, kit: &Kit, copy: &Copied, width: f32) -> El {
    let key = format!("bench-copy-{}", copy.name);
    let inside = match app.bench.differs.get(&copy.name) {
        Some(all) if !all.is_empty() => trial::view(app, pal, kit, (&copy.name, &copy.from, all, false), &key, width - 32.0),
        known => {
            let note = if known.is_some() { "Nothing in it differs from your folder" } else { "Looking at what differs…" };
            let (name, from) = (copy.name.clone(), copy.from.clone());
            trial::head(pal, format!("A copy of {}", copy.from), note.into()).child(
                button(pal, format!("{key}-clear"), "Clear", Kind::Ghost)
                    .shrink()
                    .on_press(move |app: &mut App, tx: &mut Tx| app.clear_trial(name.clone(), from.clone(), tx)),
            )
        }
    };
    col().w_full().padding(16.0).child(inside)
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, width: f32) -> El {
    let shelf = &app.bench.shelf;
    let mut page = col().w_full().gap(20.0);
    if shelf.is_empty() {
        return page.child(
            label("Nothing is here now. While Orryn works in this chat it keeps its notes, drafts and copies here, away from your own files.", 13.5, pal.muted)
                .w_full()
                .wrap(),
        );
    }
    page = page.child(label("What Orryn set aside in this chat. Your own files stay as they are until you keep something.", 13.0, pal.muted).w_full().wrap());
    if !shelf.notes.is_empty() {
        let mut notes: String = shelf.notes.trim().chars().take(NOTE).collect();
        if notes.len() < shelf.notes.trim().len() {
            notes.push('…');
        }
        let text = label(notes, 13.5, pal.secondary).w_full().wrap().selectable(true);
        page = page.child(group(pal, "Notes", "", [col().w_full().padding(16.0).child(text)]));
    }
    if !shelf.copies.is_empty() {
        page = page.child(group(pal, "Copies", "", shelf.copies.iter().map(|one| copy(app, pal, kit, one, width))));
    }
    if !shelf.files.is_empty() {
        let note = if MOBILE { "Keep a file to open it with other apps." } else { "" };
        page = page.child(group(pal, "Files", note, shelf.files.iter().map(|(name, folder, bytes)| file(pal, name, *folder, *bytes))));
    }
    let results = many(shelf.results, "long result", "long results").map(|text| format!(", with {text}")).unwrap_or_default();
    let clear = if app.bench.sure { "Clear all of it?" } else { "Clear" };
    page.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(label(format!("{} used{results}", human_bytes(shelf.size)), 12.5, pal.muted).grow(1.0).min_w(0.0).wrap())
            .child(button(pal, "bench-clear", clear, Kind::Danger).shrink().on_press(|app: &mut App, tx: &mut Tx| {
                if busy(app, tx) {
                    return;
                }
                if !std::mem::replace(&mut app.bench.sure, true) {
                    app.tap(tx);
                    return;
                }
                bench::clear(&app.chat.session_id);
                app.chat.settle_trials(&app.state);
                app.bench.again();
                app.sheet = None;
                app.say("The Workbench is clear", tx);
            })),
    )
}
