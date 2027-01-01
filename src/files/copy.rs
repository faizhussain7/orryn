use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::before::built;
use super::ignored::Ignored;
use super::kept::{self, Saved};
use super::{Changes, What, allowed, at, home, private, root, shown};
use crate::bench;
use crate::device::{free_space, human_bytes};

pub const COPIES: &str = "copies";
const FILES: usize = if cfg!(target_os = "android") { 20_000 } else { 200_000 };
const BYTES: u64 = if cfg!(target_os = "macos") {
    20 << 30
} else if cfg!(target_os = "android") {
    256 << 20
} else {
    2 << 30
};
const SPARE: u64 = 2 << 30;
const LISTED: usize = 500;
const DEEP: usize = 64;

type Mark = (u64, u64);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Copied {
    pub name: String,
    pub from: String,
    pub(crate) files: BTreeMap<String, Mark>,
}

impl Copied {
    pub fn place(&self) -> String {
        format!("{}/{COPIES}/{}", bench::NAME, self.name)
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }

    fn paper(name: &str) -> String {
        format!("copy-{}", &kept::mark(name.as_bytes())[..24])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Differs {
    pub path: String,
    pub what: What,
    pub clash: bool,
}

struct Found {
    inner: String,
    mark: Mark,
    ignored: bool,
}

fn mark(meta: &std::fs::Metadata) -> Mark {
    let when = meta.modified().ok().and_then(|when| when.duration_since(UNIX_EPOCH).ok());
    (meta.len(), when.map_or(0, |when| when.as_millis() as u64))
}

fn mark_at(path: &Path) -> Option<Mark> {
    std::fs::symlink_metadata(path).ok().filter(std::fs::Metadata::is_file).map(|meta| mark(&meta))
}

fn walk(folder: &Path, rules: Ignored, ignored: bool, enter: bool, deep: usize, start: &Path, each: &mut impl FnMut(Found) -> bool) -> bool {
    if deep > DEEP {
        return true;
    }
    let rules = if ignored { rules } else { rules.inside(folder) };
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (item.path(), item.file_name());
        let Ok(kind) = item.file_type() else {
            continue;
        };
        if name == ".DS_Store" || kind.is_symlink() {
            continue;
        }
        let out = ignored || rules.holds(&path, kind.is_dir()) || kind.is_dir() && (name == ".git" || built(&path) || name == "node_modules");
        let on = if kind.is_dir() {
            out && !enter || walk(&path, rules.clone(), out, enter, deep + 1, start, each)
        } else {
            item.metadata().is_ok_and(|meta| each(Found { inner: shown(start, &path), mark: mark(&meta), ignored: out }))
        };
        if !on {
            return false;
        }
    }
    true
}

fn duplicate(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    if cloned(from, to) {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for item in std::fs::read_dir(from)?.flatten() {
        let kind = item.file_type()?;
        let (path, place) = (item.path(), to.join(item.file_name()));
        if kind.is_dir() {
            duplicate(&path, &place)?;
        } else if kind.is_file() {
            kept::copy(&path, &place)?;
        } else {
            #[cfg(unix)]
            if let Some(aim) = std::fs::read_link(&path).ok().filter(|aim| aim.is_relative()) {
                let _ = std::os::unix::fs::symlink(aim, &place);
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn cloned(from: &Path, to: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let name = |path: &Path| CString::new(path.as_os_str().as_bytes()).ok();
    let Some((from, to)) = name(from).zip(name(to)) else {
        return false;
    };
    unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) == 0 }
}

fn free_name(folder: &Path, name: &str) -> String {
    let (stem, end) = match name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
        Some((stem, end)) => (stem, format!(".{end}")),
        None => (name, String::new()),
    };
    let mut names = std::iter::once(name.to_string()).chain((2..).map(|turn| format!("{stem} {turn}{end}")));
    names.find(|name| std::fs::symlink_metadata(folder.join(name)).is_err()).unwrap_or_else(|| name.to_string())
}

fn copied(chat: &str, from: &Path, named: String, place: &Path) -> Result<Copied, String> {
    let (mut files, mut count, mut bytes) = (BTreeMap::new(), 0, 0);
    walk(from, Ignored::default(), false, true, 0, from, &mut |found| {
        count += 1;
        bytes += found.mark.0;
        if !found.ignored {
            files.insert(found.inner, found.mark);
        }
        count <= FILES && bytes <= BYTES
    });
    if count > FILES || bytes > BYTES {
        return Err(format!("\"{named}\" is too large to copy ({} files or more, {} or more). Copy a smaller folder inside it", count.min(FILES), human_bytes(bytes)));
    }
    let needed = if cfg!(target_os = "macos") { SPARE } else { SPARE.min(BYTES) + bytes };
    if free_space(place).is_some_and(|free| free < needed) {
        return Err("There is not enough free storage for a copy".into());
    }
    let folder = place.join(COPIES);
    std::fs::create_dir_all(&folder).map_err(|e| format!("Could not make a copy: {e}"))?;
    let name = free_name(&folder, &from.file_name().unwrap_or_default().to_string_lossy());
    let copy = Copied { name, from: named, files };
    duplicate(from, &folder.join(&copy.name)).map_err(|e| {
        let _ = std::fs::remove_dir_all(folder.join(&copy.name));
        format!("Could not make a copy: {e}")
    })?;
    bench::store(chat, &Copied::paper(&copy.name), &copy)?;
    Ok(copy)
}

pub fn copy_in(asked: &str) -> Result<Copied, String> {
    let (root, from) = at(asked, Some(true))?;
    if !root.lead.is_empty() || !from.is_dir() || from == root.path {
        return Err("Name one of the user's folders, such as Documents/Work".into());
    }
    copied(&bench::chat()?, &from, root.shown(&from), &bench::files()?)
}

pub fn copies(chat: &str) -> Vec<Copied> {
    let folder = bench::files_of(chat).join(COPIES);
    let names = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|item| item.file_name().to_string_lossy().into_owned());
    let mut all: Vec<Copied> = names.filter_map(|name| bench::stored(chat, &Copied::paper(&name))).collect();
    all.sort_by(|a: &Copied, b| a.name.cmp(&b.name));
    all
}

pub fn copy_named(chat: &str, asked: &str) -> Option<Copied> {
    let asked = asked.trim().trim_end_matches('/');
    let last = asked.rsplit(['/', '\\']).next().unwrap_or(asked);
    let mut all = copies(chat);
    let at = match all.iter().position(|copy| copy.name == last) {
        Some(at) => at,
        None if all.len() == 1 && (asked.is_empty() || asked == all[0].from) => 0,
        None => return None,
    };
    Some(all.swap_remove(at))
}

fn known(chat: &str, name: &str) -> Result<(Copied, PathBuf), String> {
    let copy = copy_named(chat, name).ok_or("That copy is no longer in the Workbench")?;
    let place = bench::files_of(chat).join(COPIES).join(&copy.name);
    Ok((copy, place))
}

fn same(one: &Path, other: &Path) -> bool {
    let size = |path: &Path| std::fs::metadata(path).map(|meta| meta.len()).ok();
    size(one).is_some() && size(one) == size(other) && kept::mark_of(one).ok() == kept::mark_of(other).ok()
}

fn compared(copy: &Copied, place: &Path, home: &Path) -> Vec<Differs> {
    let origin = home.join(&copy.from);
    let mut all = Vec::new();
    let mut there = std::collections::HashSet::new();
    walk(place, Ignored::default(), false, false, 0, place, &mut |found| {
        let before = copy.files.get(&found.inner);
        there.insert(found.inner.clone());
        if before == Some(&found.mark) || found.ignored && before.is_none() {
            return true;
        }
        let original = origin.join(&found.inner);
        if !same(&place.join(&found.inner), &original) {
            let now = mark_at(&original);
            let what = if before.is_some() { What::Changed } else { What::Made };
            all.push(Differs { path: found.inner, what, clash: now.as_ref() != before });
        }
        all.len() < LISTED
    });
    if all.len() < LISTED {
        let gone = copy.files.iter().filter(|(path, _)| !there.contains(*path) && !place.join(path).exists());
        all.extend(gone.filter_map(|(path, before)| {
            let now = mark_at(&origin.join(path))?;
            Some(Differs { path: path.clone(), what: What::Removed, clash: now != *before })
        }));
    }
    all.truncate(LISTED);
    all.sort_by(|a, b| a.path.cmp(&b.path));
    all
}

pub fn differs(chat: &str, name: &str) -> Result<(Copied, Vec<Differs>), String> {
    let (copy, place) = known(chat, name)?;
    let all = compared(&copy, &place, &root()?);
    Ok((copy, all))
}

pub fn difference(chat: &str, name: &str, path: &str) -> Option<Vec<super::Line>> {
    let (copy, place) = known(chat, name).ok()?;
    let inner = Path::new(path);
    let plain = inner.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    plain.then(|| super::lines::files(&root().ok()?.join(&copy.from).join(inner), &place.join(inner))).flatten()
}

fn moved(copy: &mut Copied, (place, home, older): (&Path, &Path, &Path), picked: &[Differs]) -> Result<Changes, String> {
    let mut changes = Changes::default();
    for one in picked {
        let (new, old) = (place.join(&one.path), home.join(&copy.from).join(&one.path));
        let folder = old.parent().ok_or("That file has no folder")?;
        let near = folder.ancestors().find(|near| near.exists()).and_then(|near| near.canonicalize().ok());
        if near.is_none_or(|near| !near.starts_with(home)) || std::fs::symlink_metadata(&old).is_ok_and(|meta| !meta.is_file()) {
            return Err(format!("{} is not a place Orryn can change", one.path));
        }
        let failed = |e: std::io::Error| format!("Could not keep {}: {e}", one.path);
        let before = kept::keep(&old, older)?;
        let written = if one.what == What::Removed {
            std::fs::remove_file(&old).map_err(failed)?;
            copy.files.remove(&one.path);
            String::new()
        } else {
            std::fs::create_dir_all(folder).map_err(failed)?;
            kept::copy(&new, &old).map_err(failed)?;
            copy.files.extend(mark_at(&old).map(|mark| (one.path.clone(), mark)));
            kept::mark_of(&old).map_err(failed)?
        };
        let path = shown(home, &old);
        if allowed(home, &old) { changes.files.push(Saved { path, written, before, from: None }) } else { changes.left += 1 }
    }
    Ok(changes)
}

pub fn keep_from(chat: &str, name: &str, wanted: impl Fn(&Differs) -> bool) -> Result<Changes, String> {
    let (mut copy, place) = known(chat, name)?;
    let home = root()?;
    let picked: Vec<Differs> = compared(&copy, &place, &home).into_iter().filter(|one| wanted(one)).collect();
    if picked.is_empty() {
        return Err("Nothing was chosen to keep".into());
    }
    let paper = Copied::paper(&copy.name);
    let changes = moved(&mut copy, (&place, &home, &kept::older()), &picked);
    bench::store(chat, &paper, &copy)?;
    changes
}

pub fn forget(chat: &str, name: &str) {
    if let Ok((copy, place)) = known(chat, name) {
        let _ = std::fs::remove_dir_all(place);
        bench::unstore(chat, &Copied::paper(&copy.name));
    }
}

pub fn bring_home(inside: &Path) -> Result<String, String> {
    let home = home().and_then(|home| home.canonicalize().ok()).ok_or("Files on this device could not be opened")?;
    let folder = home.join(if cfg!(target_os = "android") { "Download" } else { "Downloads" });
    bring(inside, &home, &folder)
}

fn bring(inside: &Path, home: &Path, folder: &Path) -> Result<String, String> {
    let name = free_name(folder, &inside.file_name().unwrap_or_default().to_string_lossy());
    if private(&name) {
        return Err("That name is hidden, so it was not saved".into());
    }
    let to = folder.join(name);
    let done = std::fs::create_dir_all(folder).and_then(|()| if inside.is_dir() { duplicate(inside, &to) } else { kept::copy(inside, &to) });
    done.map_err(|e| format!("Could not save it: {e}"))?;
    Ok(shown(home, &to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    struct Desk {
        _folder: TempDir,
        home: PathBuf,
        bench: PathBuf,
        older: PathBuf,
        chat: String,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            bench::clear(&self.chat);
        }
    }

    fn desk() -> Desk {
        let folder = TempDir::new();
        let top = folder.path().canonicalize().unwrap();
        let (home, bench, older) = (top.join("home"), top.join("bench"), top.join("older"));
        for (name, text) in [
            ("app/src/main.rs", "one"),
            ("app/notes.md", "first"),
            ("app/old.txt", "gone soon"),
            ("app/.gitignore", "target/\n"),
            ("app/target/big.o", "made"),
        ] {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(&bench).unwrap();
        Desk { _folder: folder, home, bench, older, chat: uuid::Uuid::new_v4().to_string() }
    }

    fn told(all: &[Differs]) -> Vec<(&str, What, bool)> {
        all.iter().map(|one| (one.path.as_str(), one.what, one.clash)).collect()
    }

    #[test]
    fn a_copy_is_changed_first_and_only_the_picked_files_are_kept() {
        let desk = desk();
        let mut copy = copied(&desk.chat, &desk.home.join("app"), "app".into(), &desk.bench).unwrap();
        let place = desk.bench.join(COPIES).join("app");
        assert_eq!((copy.name.as_str(), copy.count()), ("app", 4));
        assert_eq!(std::fs::read_to_string(place.join("target/big.o")).unwrap(), "made");
        assert!(compared(&copy, &place, &desk.home).is_empty());
        std::fs::write(place.join("src/main.rs"), "two!").unwrap();
        std::fs::write(place.join("src/new.rs"), "new").unwrap();
        std::fs::write(place.join("target/more.o"), "made").unwrap();
        std::fs::write(place.join("notes.md"), "second").unwrap();
        std::fs::remove_file(place.join("old.txt")).unwrap();
        std::fs::write(desk.home.join("app/notes.md"), "mine now").unwrap();
        let all = compared(&copy, &place, &desk.home);
        assert_eq!(
            told(&all),
            [("notes.md", What::Changed, true), ("old.txt", What::Removed, false), ("src/main.rs", What::Changed, false), ("src/new.rs", What::Made, false)]
        );
        let picked: Vec<Differs> = all.into_iter().filter(|one| one.path.starts_with("src/")).collect();
        let changes = moved(&mut copy, (&place, &desk.home, &desk.older), &picked).unwrap();
        assert_eq!((changes.files.len(), changes.left), (2, 0));
        let read = |name: &str| std::fs::read_to_string(desk.home.join("app").join(name)).unwrap_or_else(|_| "gone".into());
        assert_eq!((read("src/main.rs"), read("src/new.rs"), read("notes.md"), read("old.txt")), ("two!".into(), "new".into(), "mine now".into(), "gone soon".into()));
        assert_eq!(told(&compared(&copy, &place, &desk.home)).len(), 2);
        kept::undo_in(&desk.home, &changes.files, &desk.older).into_iter().for_each(|one| assert!(one.outcome.is_ok()));
        assert_eq!((read("src/main.rs"), read("src/new.rs")), ("one".into(), "gone".into()));
    }

    #[test]
    fn a_second_copy_gets_its_own_name() {
        let desk = desk();
        let from = desk.home.join("app");
        let names: Vec<String> = (0..2).map(|_| copied(&desk.chat, &from, "app".into(), &desk.bench).unwrap().name).collect();
        assert_eq!(names, ["app", "app 2"]);
        assert_eq!(free_name(&from, "notes.md"), "notes 2.md");
        assert_eq!(free_name(&from, ".gitignore"), ".gitignore 2");
    }

    #[test]
    fn a_file_taken_out_never_replaces_another() {
        let desk = desk();
        let to = desk.home.join("Downloads");
        let inside = desk.home.join("app/notes.md");
        assert_eq!(bring(&inside, &desk.home, &to).unwrap(), "Downloads/notes.md");
        assert_eq!(bring(&inside, &desk.home, &to).unwrap(), "Downloads/notes 2.md");
        assert_eq!(bring(&desk.home.join("app/src"), &desk.home, &to).unwrap(), "Downloads/src");
        assert!(to.join("src/main.rs").is_file());
    }
}
