use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

use parking_lot::Mutex;

use crate::bench;

const MOST: usize = 5_000;

type State = (u64, Option<SystemTime>);

static KNOWN: LazyLock<Mutex<HashMap<(String, String), State>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Now {
    Same,
    Unread,
    Differs,
}

fn state(path: &Path) -> Option<State> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

fn key(shown: &str) -> (String, String) {
    (bench::chat().unwrap_or_default(), shown.to_string())
}

pub(super) fn note(shown: &str, path: &Path) {
    let Some(state) = state(path) else {
        return;
    };
    let mut known = KNOWN.lock();
    if known.len() >= MOST {
        known.clear();
    }
    known.insert(key(shown), state);
}

fn now(shown: &str, path: &Path) -> Now {
    let there = state(path);
    match KNOWN.lock().get(&key(shown)) {
        _ if there.is_none_or(|(size, _)| size == 0) => Now::Same,
        None => Now::Unread,
        Some(known) if there == Some(*known) => Now::Same,
        Some(_) => Now::Differs,
    }
}

pub(super) fn moved(shown: &str, path: &Path) -> bool {
    now(shown, path) == Now::Differs
}

pub fn unsure(asked: &str) -> Option<String> {
    let (path, shown) = super::writable(asked).ok()?;
    match now(&shown, &path) {
        Now::Same => None,
        Now::Unread => Some(format!(
            "Nothing was saved. {shown} already has something in it that you have not read. Read it first. Then change a part of it with edit_file, or save all of it again with write_file. For something new, use another name."
        )),
        Now::Differs => Some(format!(
            "Nothing was saved. {shown} was changed after you read it, by the user, a command or another program. Read it again and keep those changes."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn a_file_is_known_until_something_else_changes_it() {
        let dir = TempDir::new();
        let path = dir.path().join("a.txt");
        assert_eq!(now("known/a.txt", &path), Now::Same);
        std::fs::write(&path, "").unwrap();
        assert_eq!(now("known/a.txt", &path), Now::Same);
        std::fs::write(&path, "one").unwrap();
        assert_eq!(now("known/a.txt", &path), Now::Unread);
        note("known/a.txt", &path);
        assert_eq!(now("known/a.txt", &path), Now::Same);
        std::fs::write(&path, "one two").unwrap();
        assert_eq!(now("known/a.txt", &path), Now::Differs);
        let _bench = bench::of(Some("another-chat-93"), false);
        assert_eq!(now("known/a.txt", &path), Now::Unread);
    }
}
