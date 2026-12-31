use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use rune::{El, Family, TextStyle, Tx, col, el, text};
use rune_kit::{Kit, Skeleton};

use super::chat::markdown;
use super::theme::{Pal, label};
use super::{App, Sheet};
use crate::files::{self, Piece};

const SHOWN: usize = 400;
pub const WIDTH: f32 = 760.0;
const MONO: TextStyle = TextStyle { family: Family::Mono, ..TextStyle::new(12.5, 400.0).lh(18.0) };

type Read = Result<Vec<Piece>, String>;

#[derive(Default)]
pub struct Book {
    pub name: String,
    pub pieces: Option<Read>,
    found: Arc<Mutex<Option<Read>>>,
}

impl App {
    pub fn open_book(&mut self, path: String, tx: &mut Tx) {
        let name = Path::new(&path).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.book = Book { name, ..Book::default() };
        self.sheet = Some(Sheet::Book);
        let (found, wake, chat) = (self.book.found.clone(), self.wake(), self.chat.session_id.clone());
        std::thread::spawn(move || {
            let _bench = crate::bench::of(Some(&chat), false);
            *found.lock() = Some(files::picture(&path).and_then(|path| files::pieces(&path)));
            wake();
        });
        self.tap(tx);
        tx.request_poll();
    }

    pub(super) fn book_arrived(&mut self) -> bool {
        let found = self.book.found.lock().take();
        let arrived = found.is_some();
        if arrived {
            self.book.pieces = found;
        }
        arrived
    }
}

fn mark(bytes: &[u8]) -> String {
    let mut state = DefaultHasher::new();
    bytes.hash(&mut state);
    format!("book-{:x}", state.finish())
}

fn picture(app: &App, kit: &Kit, bytes: &Arc<[u8]>, width: f32) -> El {
    let image = app.picture(&mark(bytes), bytes);
    match image.as_ref().and_then(|image| image.size().map(|size| (image, size))) {
        Some((image, [w, h])) => {
            let wide = width.min(w as f32);
            el().pixels(image.pixels()).size(wide, wide * h as f32 / w.max(1) as f32).clip_rounded(10.0)
        }
        None => Skeleton::new().width(width).height(width * 0.6).build(kit),
    }
}

fn fenced(language: &str, source: &str) -> String {
    let longest = source.split(|c| c != '`').map(str::len).max().unwrap_or_default();
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}{language}\n{}\n{fence}", source.trim_end())
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, width: f32) -> El {
    let pieces = match &app.book.pieces {
        None => return label("Opening the notebook…", 13.5, pal.muted),
        Some(Err(problem)) => return label(problem.clone(), 13.5, pal.danger).w_full().wrap(),
        Some(Ok(pieces)) if pieces.is_empty() => return label("This notebook is empty.", 13.5, pal.muted),
        Some(Ok(pieces)) => pieces,
    };
    let mut page = col().w_full().gap(14.0);
    for (at, piece) in pieces.iter().take(SHOWN).enumerate() {
        let key = format!("book-{at}");
        page = page.child(match piece {
            Piece::Text(text) => markdown(kit, text.clone(), &key),
            Piece::Code { language, source } => markdown(kit, fenced(language, source), &key),
            Piece::Output(said) => col().key(key).w_full().pl(14.0).child(
                text(said.clone()).font(MONO).color(pal.secondary).w_full().wrap_anywhere().selectable(true),
            ),
            Piece::Picture(bytes) => picture(app, kit, bytes, width).key(key),
        });
    }
    if pieces.len() > SHOWN {
        page = page.child(label("The rest of this notebook is too long to show here.", 13.0, pal.muted));
    }
    page
}
