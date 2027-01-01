use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Once};
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{allowed, known, notebook, root, writable};
use crate::bench;

const FILES: usize = 600;
const BYTES: u64 = if cfg!(target_os = "macos") {
    4 << 30
} else if cfg!(target_os = "android") {
    200 << 20
} else {
    1 << 30
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Saved {
    pub path: String,
    pub written: String,
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum What {
    Made,
    Changed,
    Removed,
    Folder,
}

impl Saved {
    pub fn what(&self) -> What {
        match (self.written.is_empty(), &self.before) {
            (false, None) => What::Made,
            (false, Some(_)) => What::Changed,
            (true, Some(_)) => What::Removed,
            (true, None) => What::Folder,
        }
    }
}

pub(super) fn mark(bytes: &[u8]) -> String {
    use sha2::Digest;
    written_out(&sha2::Sha256::digest(bytes))
}

fn written_out(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn mark_of(path: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    let mut file = File::open(path)?;
    let mut digest = sha2::Sha256::new();
    let mut piece = vec![0; 256 * 1024];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(written_out(&digest.finalize())),
            size => digest.update(&piece[..size]),
        }
    }
}

pub(super) fn older() -> PathBuf {
    crate::paths::data_dir().join("older")
}

pub(super) fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::copy(from, to)?;
    if let Ok(when) = from.metadata().and_then(|meta| meta.modified())
        && let Ok(file) = OpenOptions::new().write(true).open(to)
    {
        let _ = file.set_modified(when);
    }
    Ok(())
}

fn stamp() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let now = ((now.as_millis() as u64) << 12) | u64::from(now.subsec_nanos() % 1_000_000) * 4096 / 1_000_000;
    let next = |last: u64| now.max(last + 1);
    LAST.try_update(Ordering::Relaxed, Ordering::Relaxed, |last| Some(next(last))).map_or(now, next)
}

pub(super) fn new_name() -> String {
    let stamp = stamp();
    let mut rest = [0; 10];
    rest.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..10]);
    rest[..2].copy_from_slice(&((stamp & 0xfff) as u16).to_be_bytes());
    uuid::Builder::from_unix_timestamp_millis(stamp >> 12, &rest).into_uuid().to_string()
}

fn age(name: &str) -> Option<u128> {
    let id = uuid::Uuid::parse_str(name).ok()?;
    Some(if id.get_version_num() == 7 { id.as_u128() } else { 0 })
}

pub(super) fn make_room(folder: &Path) {
    let mut kept: Vec<(u128, u64, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            let meta = item.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((age(&item.file_name().to_string_lossy())?, meta.len(), item.path()))
        })
        .collect();
    kept.sort_by_key(|(age, ..)| std::cmp::Reverse(*age));
    let mut bytes = 0;
    for (at, (_, size, path)) in kept.into_iter().enumerate() {
        bytes += size;
        if at > 0 && (at >= FILES || bytes > BYTES) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(super) fn keep(path: &Path, folder: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let failed = |e| format!("Could not keep the old version, so nothing was changed: {e}");
    std::fs::create_dir_all(folder).map_err(failed)?;
    let name = new_name();
    copy(path, &folder.join(&name)).map_err(failed)?;
    make_room(folder);
    Ok(Some(name))
}

pub fn save(asked: &str, text: &str) -> Result<Saved, String> {
    if let Some(saved) = bench::write(asked, text) {
        return saved.map(|path| Saved { path, written: mark(text.as_bytes()), before: None, from: None });
    }
    let (path, shown) = writable(asked)?;
    let cells = if notebook::is(&path) { Some(notebook::from_text(&path, text)?) } else { None };
    let text = cells.as_deref().unwrap_or(text);
    let before = if bench::inner(&shown).is_some() { None } else { keep(&path, &older())? };
    std::fs::write(&path, text).map_err(|e| format!("Could not save that file: {e}"))?;
    known::note(&shown, &path);
    Ok(Saved { path: shown, written: mark(text.as_bytes()), before, from: None })
}

fn failed(problem: std::io::Error) -> String {
    format!("Could not undo that: {problem}")
}

fn put_back(root: &Path, one: &Saved, older: &Path) -> Result<String, String> {
    let shown = &one.path;
    let path = root.join(shown);
    let outside = || format!("\"{shown}\" is not a place Orryn can change");
    if !allowed(root, &path) {
        return Err(outside());
    }
    let there = |path: &Path| path.canonicalize().is_ok_and(|real| allowed(root, &real));
    let old = match &one.before {
        Some(name) if uuid::Uuid::parse_str(name).is_ok() && older.join(name).is_file() => Some(older.join(name)),
        Some(_) => return Err(format!("The old version of {shown} is no longer kept")),
        None => None,
    };
    if one.what() == What::Removed {
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(format!("There is a newer {shown}, so it was left as it is"));
        }
        let folder = path.parent().ok_or_else(outside)?;
        let near = folder.ancestors().find(|folder| folder.exists()).ok_or_else(outside)?;
        if !there(near) {
            return Err(outside());
        }
        std::fs::create_dir_all(folder).map_err(failed)?;
    } else if !there(&path) {
        return Err(format!("{shown} is not there any more"));
    } else if one.what() == What::Folder {
        return match std::fs::remove_dir(&path) {
            Ok(()) => Ok(format!("Removed {shown}")),
            Err(_) => Err(format!("The folder {shown} still has files in it, so it was left as it is")),
        };
    } else if mark_of(&path).map_err(failed)? != one.written {
        return Err(format!("{shown} was changed after Orryn saved it, so it was left as it is"));
    }
    match old {
        Some(old) => {
            copy(&old, &path).map_err(failed)?;
            Ok(format!("Put the old {shown} back"))
        }
        None => {
            std::fs::remove_file(&path).map_err(failed)?;
            Ok(format!("Removed {shown}"))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Again {
    Put(Saved),
    Folder,
}

static UNDONE: LazyLock<Mutex<HashMap<Saved, Option<Again>>>> = LazyLock::new(Mutex::default);

pub fn undone(all: &[Saved]) -> bool {
    let known = UNDONE.lock();
    all.iter().all(|one| known.contains_key(one))
}

pub fn comes_back(all: &[Saved]) -> bool {
    let known = UNDONE.lock();
    all.iter().any(|one| matches!(known.get(one), Some(Some(_))))
}

fn again(older: &Path) -> PathBuf {
    older.join("again")
}

fn held(root: &Path, one: &Saved, older: &Path) -> Option<String> {
    let path = root.join(&one.path);
    let inside = allowed(root, &path) && path.canonicalize().is_ok_and(|real| allowed(root, &real));
    (inside && path.is_file()).then(|| keep(&path, &again(older)).ok().flatten()).flatten()
}

fn way_back(root: &Path, one: &Saved, copy: Option<String>) -> Option<Again> {
    let put = |written: String, before: Option<String>| Some(Again::Put(Saved { path: one.path.clone(), written, before, from: None }));
    let now = || mark_of(&root.join(&one.path)).ok();
    match one.what() {
        What::Folder => Some(Again::Folder),
        What::Made => put(String::new(), Some(copy?)),
        What::Changed => put(now()?, Some(copy?)),
        What::Removed => put(now()?, None),
    }
}

pub(super) struct Undoing {
    one: Saved,
    pub outcome: Result<String, String>,
    steps: Vec<(Saved, Option<Again>)>,
}

pub(super) fn undo_in(root: &Path, all: &[Saved], older: &Path) -> Vec<Undoing> {
    let mut last: HashMap<&str, usize> = HashMap::new();
    let mut outcomes: Vec<Undoing> = Vec::new();
    for one in all.iter().rev() {
        let copy = held(root, one, older);
        let outcome = put_back(root, one, older);
        let step = outcome.is_ok().then(|| (one.clone(), way_back(root, one, copy)));
        match last.get(one.path.as_str()) {
            Some(at) => {
                outcomes[*at].outcome = outcome;
                outcomes[*at].steps.extend(step);
            }
            None => {
                last.insert(&one.path, outcomes.len());
                outcomes.push(Undoing { one: one.clone(), outcome, steps: step.into_iter().collect() });
            }
        }
    }
    outcomes
}

fn redo_in(root: &Path, all: &[(Saved, Again)], older: &Path) -> Vec<(Saved, Result<String, String>)> {
    let back = |(one, way): &(Saved, Again)| {
        let path = root.join(&one.path);
        let outcome = match way {
            Again::Put(way) => put_back(root, way, &again(older)),
            Again::Folder if !allowed(root, &path) => Err(format!("\"{}\" is not a place Orryn can change", one.path)),
            Again::Folder => std::fs::create_dir_all(&path).map(|()| one.path.clone()).map_err(failed),
        };
        (one.clone(), outcome)
    };
    all.iter().map(back).collect()
}

pub fn undo(all: &[Saved]) -> Vec<Result<String, String>> {
    static LEFTOVERS: Once = Once::new();
    let left: Vec<Saved> = all.iter().filter(|one| !undone(std::slice::from_ref(one))).cloned().collect();
    let root = match root() {
        Ok(root) => root,
        Err(problem) => return vec![Err(problem)],
    };
    let older = older();
    LEFTOVERS.call_once(|| {
        let _ = std::fs::remove_dir_all(again(&older));
    });
    let outcomes = undo_in(&root, &left, &older);
    let well: HashSet<&str> = outcomes.iter().filter(|one| one.outcome.is_ok()).map(|one| one.one.path.as_str()).collect();
    let mut known = UNDONE.lock();
    known.extend(left.iter().filter(|one| well.contains(one.path.as_str())).map(|one| (one.clone(), None)));
    for (one, way) in outcomes.iter().filter(|one| one.outcome.is_ok()).flat_map(|one| &one.steps) {
        known.insert(one.clone(), way.clone());
    }
    drop(known);
    outcomes.into_iter().map(|one| one.outcome).collect()
}

pub fn redo(all: &[Saved]) -> Vec<Result<String, String>> {
    let root = match root() {
        Ok(root) => root,
        Err(problem) => return vec![Err(problem)],
    };
    let ways: Vec<(Saved, Again)> = {
        let known = UNDONE.lock();
        all.iter().filter_map(|one| Some((one.clone(), known.get(one)?.clone()?))).collect()
    };
    let outcomes = redo_in(&root, &ways, &older());
    let mut known = UNDONE.lock();
    for (one, _) in outcomes.iter().filter(|(_, outcome)| outcome.is_ok()) {
        known.remove(one);
    }
    outcomes.into_iter().map(|(_, outcome)| outcome).collect()
}

pub fn told_again(outcomes: &[Result<String, String>]) -> (String, String) {
    let first = outcomes.iter().find_map(|outcome| outcome.as_ref().err());
    match first {
        None if outcomes.is_empty() => ("There was nothing to bring back".into(), String::new()),
        None => ("The changes are back".into(), String::new()),
        Some(first) => ("Not all of it came back".into(), first.clone()),
    }
}

pub fn told(outcomes: &[Result<String, String>]) -> (String, String) {
    let failed: Vec<&String> = outcomes.iter().filter_map(|outcome| outcome.as_ref().err()).collect();
    let well: Vec<&String> = outcomes.iter().flatten().collect();
    match (well.as_slice(), failed.as_slice()) {
        ([], []) => ("There was nothing to undo".into(), String::new()),
        ([only], []) => ((*only).clone(), String::new()),
        (all, []) => (format!("{} files are as they were before", all.len()), String::new()),
        ([], [first, ..]) => ("That was not undone".into(), (*first).clone()),
        (_, [first, ..]) => ("Not all of it was undone".into(), (*first).clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn place() -> (TempDir, PathBuf, PathBuf) {
        let folder = TempDir::new();
        let root = folder.path().canonicalize().unwrap().join("home");
        std::fs::create_dir_all(&root).unwrap();
        let older = root.parent().unwrap().join("older");
        (folder, root, older)
    }

    fn write(root: &Path, older: &Path, name: &str, text: &str) -> Saved {
        let path = root.join(name);
        let before = keep(&path, older).unwrap();
        std::fs::write(path, text).unwrap();
        Saved { path: name.into(), written: mark(text.as_bytes()), before, from: None }
    }

    fn read(root: &Path, name: &str) -> String {
        std::fs::read_to_string(root.join(name)).unwrap_or_else(|_| "gone".into())
    }

    #[test]
    fn undo_restores_the_old_file_but_never_newer_edits() {
        let (_folder, root, older) = place();
        std::fs::write(root.join("a.txt"), "old").unwrap();
        let saved = write(&root, &older, "a.txt", "new");
        std::fs::write(root.join("a.txt"), "mine").unwrap();
        assert!(put_back(&root, &saved, &older).is_err());
        assert_eq!(read(&root, "a.txt"), "mine");
        std::fs::write(root.join("a.txt"), "new").unwrap();
        put_back(&root, &saved, &older).unwrap();
        assert_eq!(read(&root, "a.txt"), "old");
        let made = write(&root, &older, "b.txt", "made");
        assert_eq!((saved.what(), made.what()), (What::Changed, What::Made));
        put_back(&root, &made, &older).unwrap();
        assert_eq!(read(&root, "b.txt"), "gone");
    }

    #[test]
    fn a_whole_task_goes_back_to_how_it_was_before_the_first_step() {
        let (_folder, root, older) = place();
        std::fs::write(root.join("a.txt"), "first").unwrap();
        let steps = [
            write(&root, &older, "a.txt", "second"),
            write(&root, &older, "b.txt", "made"),
            write(&root, &older, "a.txt", "third"),
        ];
        let outcomes: Vec<_> = undo_in(&root, &steps, &older).into_iter().map(|one| one.outcome).collect();
        assert_eq!(told(&outcomes), ("2 files are as they were before".into(), String::new()));
        assert_eq!((read(&root, "a.txt").as_str(), read(&root, "b.txt").as_str()), ("first", "gone"));
    }

    #[test]
    fn what_was_undone_can_be_done_again() {
        let (_folder, root, older) = place();
        std::fs::write(root.join("a.txt"), "first").unwrap();
        std::fs::write(root.join("old.txt"), "leaves").unwrap();
        std::fs::create_dir(root.join("new")).unwrap();
        let folder = Saved { path: "new".into(), written: String::new(), before: None, from: None };
        let (two, made, three) =
            (write(&root, &older, "a.txt", "second"), write(&root, &older, "new/b.txt", "made"), write(&root, &older, "a.txt", "third"));
        let gone = Saved { path: "old.txt".into(), written: String::new(), before: keep(&root.join("old.txt"), &older).unwrap(), from: None };
        std::fs::remove_file(root.join("old.txt")).unwrap();
        let all = [folder, two, made, three, gone];
        let all_text = |root: &Path| [read(root, "a.txt"), read(root, "new/b.txt"), read(root, "old.txt")];
        let after = all_text(&root);

        let undone = undo_in(&root, &all, &older);
        assert!(undone.iter().all(|one| one.outcome.is_ok()), "{:?}", undone.iter().map(|one| &one.outcome).collect::<Vec<_>>());
        assert_eq!(all_text(&root), ["first", "gone", "leaves"]);
        assert!(!root.join("new").exists());

        let known: HashMap<Saved, Option<Again>> = undone.into_iter().flat_map(|one| one.steps).collect();
        let ways: Vec<(Saved, Again)> = all.iter().map(|one| (one.clone(), known[one].clone().expect("each step has a way back"))).collect();
        let outcomes: Vec<_> = redo_in(&root, &ways, &older).into_iter().map(|(_, outcome)| outcome).collect();
        assert_eq!(told_again(&outcomes), ("The changes are back".into(), String::new()));
        assert_eq!(all_text(&root), after);

        undo_in(&root, &all, &older);
        std::fs::write(root.join("a.txt"), "mine").unwrap();
        let outcomes: Vec<_> = redo_in(&root, &ways[1..2], &older).into_iter().map(|(_, outcome)| outcome).collect();
        assert_eq!(told_again(&outcomes).0, "Not all of it came back");
        assert_eq!(read(&root, "a.txt"), "mine");
    }

    #[test]
    fn a_file_changed_by_the_user_stays_and_is_named() {
        let (_folder, root, older) = place();
        let steps = [write(&root, &older, "a.txt", "one"), write(&root, &older, "b.txt", "two")];
        std::fs::write(root.join("b.txt"), "mine").unwrap();
        let outcomes: Vec<_> = undo_in(&root, &steps, &older).into_iter().map(|one| one.outcome).collect();
        let (title, sub) = told(&outcomes);
        assert!(title == "Not all of it was undone" && sub.starts_with("b.txt was changed"), "{title}: {sub}");
        assert_eq!((read(&root, "a.txt").as_str(), read(&root, "b.txt").as_str()), ("gone", "mine"));
    }

    #[test]
    fn nothing_outside_the_home_folder_can_be_put_back() {
        let (_folder, root, older) = place();
        std::fs::write(root.parent().unwrap().join("c.txt"), "out").unwrap();
        for path in ["../c.txt", ".ssh/key", "Library/x"] {
            let one = Saved { path: path.into(), written: mark(b"out"), before: None, from: None };
            assert!(put_back(&root, &one, &older).is_err(), "{path}");
        }
        assert_eq!(read(root.parent().unwrap(), "c.txt"), "out");
    }

    #[test]
    fn copies_made_at_the_same_moment_keep_their_order() {
        let names: Vec<String> = (0..5_000).map(|_| new_name()).collect();
        assert!(names.iter().zip(&names[1..]).all(|(before, after)| age(before) < age(after)));
    }

    #[test]
    fn the_oldest_copies_make_room() {
        let (_folder, root, older) = place();
        std::fs::write(root.join("a.txt"), "x").unwrap();
        std::fs::create_dir_all(older.join("held")).unwrap();
        let first = keep(&root.join("a.txt"), &older).unwrap().unwrap();
        for _ in 0..FILES {
            std::fs::write(older.join(new_name()), "y").unwrap();
        }
        let last = keep(&root.join("a.txt"), &older).unwrap().unwrap();
        assert!(!older.join(first).exists() && older.join(last).exists() && older.join("held").is_dir());
    }
}
