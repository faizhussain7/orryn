use std::collections::{BTreeMap, HashSet};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const FILE: &str = "routines.json";
const SAVE_EVERY: i64 = 10 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Memo {
    last: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seen: Option<Vec<u64>>,
}

#[derive(Default)]
struct Memos {
    all: BTreeMap<String, Memo>,
    saved: i64,
}

static MEMOS: Mutex<Option<Memos>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut Memos) -> T) -> T {
    let mut memos = MEMOS.lock();
    work(memos.get_or_insert_with(|| Memos { all: crate::state::load_json(FILE).unwrap_or_default(), saved: 0 }))
}

fn save(memos: &mut Memos) {
    memos.saved = chrono::Utc::now().timestamp();
    let _ = crate::state::save_json(FILE, &memos.all);
}

pub(super) fn last(id: &str) -> i64 {
    with(|memos| memos.all.get(id).map_or(0, |memo| memo.last))
}

pub(super) fn seen(id: &str) -> Option<Vec<u64>> {
    with(|memos| memos.all.get(id)?.seen.clone())
}

pub(super) fn mark(id: &str, at: i64) {
    with(|memos| {
        memos.all.entry(id.to_string()).or_default().last = at;
        if chrono::Utc::now().timestamp() - memos.saved > SAVE_EVERY {
            save(memos);
        }
    });
}

pub(super) fn saw(id: &str, lines: Vec<u64>) {
    with(|memos| {
        let memo = memos.all.entry(id.to_string()).or_default();
        if memo.seen.as_ref() != Some(&lines) {
            memo.seen = Some(lines);
            save(memos);
        }
    });
}

pub(super) fn begin(id: &str, last: i64) {
    with(|memos| {
        memos.all.insert(id.to_string(), Memo { last, seen: None });
        save(memos);
    });
}

pub(super) fn only(ids: &HashSet<&str>) {
    with(|memos| {
        let before = memos.all.len();
        memos.all.retain(|id, _| ids.contains(id.as_str()));
        if memos.all.len() != before {
            save(memos);
        }
    });
}

pub(super) fn keep() {
    with(save);
}
