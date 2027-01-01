use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;

use super::App;
use crate::files::{self, Line};
use crate::personal::intake::is_pdf;
use crate::personal::papers::KEPT;
use crate::photo;
use crate::state::SharedState;

const LARGEST: u64 = 60 * 1024 * 1024;

pub enum Seen {
    Page(Arc<[u8]>),
    Lines(Vec<Line>),
    Nothing,
}

#[derive(Default)]
pub struct Glimpses(Arc<Mutex<HashMap<String, Option<Arc<Seen>>>>>);

impl Glimpses {
    pub fn put(&self, key: &str, seen: Seen) {
        self.0.lock().insert(key.to_string(), Some(Arc::new(seen)));
    }

    pub fn clear(&self) {
        self.0.lock().retain(|_, seen| seen.is_none());
    }

    pub fn ready(&self) -> bool {
        self.0.lock().values().all(Option::is_some)
    }
}

fn first_page(path: &Path) -> Option<Arc<[u8]>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > LARGEST {
        return None;
    }
    small(&std::fs::read(path).ok()?)
}

fn small(bytes: &[u8]) -> Option<Arc<[u8]>> {
    if is_pdf(bytes) {
        let pages = crate::platform::scans::pages(bytes, 1).ok()?;
        return photo::thumb(pages.first()?).ok();
    }
    photo::is_photo(bytes).then(|| photo::thumb(bytes).ok()).flatten()
}

fn kept(state: &SharedState, title: &str) -> Option<Arc<[u8]>> {
    let state = state.read();
    let copy = state.personal.kept(title)?.copies.first()?;
    small(&state.copy_of(copy).ok()?)
}

impl App {
    fn glimpse(&self, key: String, look: impl FnOnce() -> Seen + Send + 'static) -> Option<Arc<Seen>> {
        let mut known = self.glimpses.0.lock();
        if let Some(seen) = known.get(&key) {
            return seen.clone();
        }
        known.insert(key.clone(), None);
        let (held, wake) = (self.glimpses.0.clone(), self.wake());
        std::thread::spawn(move || {
            let seen = Arc::new(look());
            held.lock().insert(key, Some(seen));
            wake();
        });
        None
    }

    pub fn page_of(&self, path: &str) -> Option<Arc<Seen>> {
        let (chat, asked, state) = (self.chat.session_id.clone(), path.to_string(), self.state.clone());
        self.glimpse(format!("page:{path}"), move || {
            let page = match asked.strip_prefix(KEPT) {
                Some(title) => kept(&state, title),
                None => {
                    let _bench = crate::bench::of(Some(&chat), false);
                    files::locate(&asked).ok().and_then(|path| first_page(&path))
                }
            };
            page.map_or(Seen::Nothing, Seen::Page)
        })
    }

    pub fn difference_in(&self, copy: &str, path: &str) -> Option<Arc<Seen>> {
        let (chat, name, inner) = (self.chat.session_id.clone(), copy.to_string(), path.to_string());
        self.glimpse(format!("lines:{copy}/{path}"), move || files::difference(&chat, &name, &inner).map_or(Seen::Nothing, Seen::Lines))
    }
}
