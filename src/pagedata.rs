use parking_lot::Mutex;

use crate::crypto::VaultKey;
use crate::{paths, storage};

const FILE: &str = "pages.enc";
const PAGES: usize = 200;
const LARGEST: usize = 65536;

static STORE: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);

fn read() -> Vec<(String, String)> {
    let Ok(key) = VaultKey::load_or_create() else {
        return Vec::new();
    };
    std::fs::read(paths::data_dir().join(FILE))
        .ok()
        .and_then(|blob| key.decrypt(&blob).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write(entries: &[(String, String)]) -> bool {
    let Ok(key) = VaultKey::load_or_create() else {
        return false;
    };
    let Ok(json) = serde_json::to_vec(entries) else {
        return false;
    };
    let Ok(blob) = key.encrypt(&json) else {
        return false;
    };
    storage::write_atomic(&paths::data_dir().join(FILE), &blob).is_ok()
}

pub fn get(page: &str) -> String {
    let mut store = STORE.lock();
    let entries = store.get_or_insert_with(read);
    entries
        .iter()
        .find(|(key, _)| key == page)
        .map_or_else(|| "{}".to_string(), |(_, data)| data.clone())
}

pub fn put(page: &str, data: &str) -> bool {
    let valid = data.len() <= LARGEST
        && serde_json::from_str::<serde_json::Value>(data).is_ok_and(|value| value.is_object());
    if !valid || page.is_empty() || page.len() > 200 {
        return false;
    }
    let mut store = STORE.lock();
    let entries = store.get_or_insert_with(read);
    entries.retain(|(key, _)| key != page);
    entries.push((page.to_string(), data.to_string()));
    if entries.len() > PAGES {
        let extra = entries.len() - PAGES;
        entries.drain(..extra);
    }
    write(entries)
}
