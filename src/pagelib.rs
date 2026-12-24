use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::crypto::VaultKey;
use crate::{paths, storage};

const FILE: &str = "saved-pages.enc";
const MOST: usize = 60;
const LARGEST: usize = 200_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    pub id: String,
    pub title: String,
    pub html: String,
    pub at: i64,
}

static STORE: Mutex<Option<Vec<Saved>>> = Mutex::new(None);

fn read() -> Vec<Saved> {
    let Ok(key) = VaultKey::load_or_create() else {
        return Vec::new();
    };
    std::fs::read(paths::data_dir().join(FILE))
        .ok()
        .and_then(|blob| key.decrypt(&blob).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(all: &[Saved]) -> bool {
    let Ok(key) = VaultKey::load_or_create() else {
        return false;
    };
    let Ok(json) = serde_json::to_vec(all) else {
        return false;
    };
    let Ok(blob) = key.encrypt(&json) else {
        return false;
    };
    storage::write_atomic(&paths::data_dir().join(FILE), &blob).is_ok()
}

pub fn list() -> Vec<Saved> {
    let mut store = STORE.lock();
    let mut all = store.get_or_insert_with(read).clone();
    all.sort_by_key(|page| std::cmp::Reverse(page.at));
    all
}

pub fn count() -> usize {
    STORE.lock().get_or_insert_with(read).len()
}

pub fn add(pages: Vec<Saved>) -> usize {
    let mut store = STORE.lock();
    let all = store.get_or_insert_with(read);
    let fresh: Vec<Saved> = pages
        .into_iter()
        .filter(|page| page.html.len() <= LARGEST && !all.iter().any(|known| known.id == page.id))
        .take(MOST.saturating_sub(all.len()))
        .collect();
    let added = fresh.len();
    if added > 0 {
        all.extend(fresh);
        write(all);
    }
    added
}

pub fn keep(title: &str, html: &str) -> Result<(), String> {
    if html.len() > LARGEST {
        return Err("This page is too large to keep".into());
    }
    let mut store = STORE.lock();
    let all = store.get_or_insert_with(read);
    all.retain(|page| page.html != html);
    all.push(Saved {
        id: uuid::Uuid::new_v4().to_string(),
        title: title.chars().take(80).collect(),
        html: html.to_string(),
        at: chrono::Utc::now().timestamp(),
    });
    if all.len() > MOST {
        all.sort_by_key(|page| page.at);
        let extra = all.len() - MOST;
        all.drain(..extra);
    }
    if write(all) {
        Ok(())
    } else {
        Err("Could not keep the page".into())
    }
}

pub fn forget(id: &str) {
    let mut store = STORE.lock();
    let all = store.get_or_insert_with(read);
    all.retain(|page| page.id != id);
    write(all);
}

pub fn find(id: &str) -> Option<Saved> {
    STORE
        .lock()
        .get_or_insert_with(read)
        .iter()
        .find(|page| page.id == id)
        .cloned()
}
