use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant, SystemTime};

use super::inside::away;
use super::kept::{copy, make_room, mark_of, new_name, older};
use super::pattern::{self, Pattern};
use super::{Saved, allowed, private, root, shown};

const PHONE: bool = cfg!(target_os = "android");
const SEEN: usize = if PHONE { 800 } else { 4_000 };
const NAMED: usize = 60;
const TOLD: usize = 400;
const LOOKING: Duration = Duration::from_millis(1_500);
const COPYING: Duration = Duration::from_millis(2_500);
const READ: u64 = 512 << 20;
const COPIED: u64 = if cfg!(target_os = "macos") {
    2 << 30
} else if PHONE {
    48 << 20
} else {
    128 << 20
};

struct Seen {
    size: u64,
    changed: Option<SystemTime>,
    copy: Option<String>,
}

#[derive(Default)]
pub struct Changes {
    pub files: Vec<Saved>,
    pub left: usize,
}

pub struct Before {
    root: PathBuf,
    older: PathBuf,
    held: PathBuf,
    at: SystemTime,
    files: HashMap<PathBuf, Seen>,
    folders: HashSet<PathBuf>,
    listed: Vec<(PathBuf, bool)>,
    named: Vec<PathBuf>,
}

fn pieces(command: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut quote = None;
    let mut letters = command.chars();
    while let Some(letter) = letters.next() {
        let ends = quote.is_none() && (letter.is_whitespace() || ";|&<>()=,".contains(letter));
        if ends {
            all.push(String::new());
        } else if quote == Some(letter) {
            quote = None;
        } else if quote.is_none() && matches!(letter, '"' | '\'') {
            quote = Some(letter);
        } else {
            let kept = if letter == '\\' && cfg!(not(windows)) && quote != Some('\'') { letters.next() } else { Some(letter) };
            all.last_mut().into_iter().for_each(|piece| piece.extend(kept));
        }
    }
    all.retain(|piece| !piece.is_empty() && !piece.starts_with('-'));
    all.truncate(NAMED);
    all
}

fn meant(root: &Path, base: &Path, piece: &str) -> PathBuf {
    const HOMES: &[&str] = &["~", "$HOME", "${HOME}", "%USERPROFILE%", "$env:USERPROFILE"];
    let inner = HOMES.iter().find_map(|home| {
        let rest = piece.strip_prefix(home)?;
        (rest.is_empty() || rest.starts_with(['/', '\\'])).then(|| rest.trim_start_matches(['/', '\\']))
    });
    inner.map_or_else(|| base.join(piece), |rest| root.join(rest))
}

fn plainly(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

pub fn reaches_beyond(command: &str, folder: Option<PathBuf>) -> bool {
    let Ok(root) = root() else {
        return false;
    };
    let folder = folder.map_or_else(|| root.clone(), |folder| folder.canonicalize().unwrap_or(folder));
    let paths = pieces(command).into_iter().map(|piece| plainly(&meant(&root, &folder, &piece)));
    paths.into_iter().any(|path| path.starts_with(&root) && !path.starts_with(&folder))
}

pub fn named_by(command: &str, folder: Option<PathBuf>) -> Vec<String> {
    root().map(|root| named_under(&root, command, folder)).unwrap_or_default()
}

fn named_under(root: &Path, command: &str, folder: Option<PathBuf>) -> Vec<String> {
    let base = folder.map_or_else(|| root.to_path_buf(), |folder| folder.canonicalize().unwrap_or(folder));
    let mut named = BTreeSet::new();
    for piece in pieces(command) {
        let path = plainly(&meant(root, &base, &piece));
        if let Some((folder, name)) = path.parent().zip(path.file_name())
            && pattern::is(&name.to_string_lossy())
        {
            let fits = Pattern::new(&name.to_string_lossy(), true);
            let items = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|item| item.file_name().to_string_lossy().into_owned());
            named.extend(items.filter(|item| !item.starts_with('.') && fits.fits(item)).map(|item| folder.join(item)));
        } else if path.symlink_metadata().is_ok() {
            named.insert(path);
        }
    }
    let line = |path: &PathBuf| format!("{}{}", shown(root, path), if path.is_dir() { " and everything in it" } else { "" });
    named.iter().map(line).collect()
}

pub(super) fn built(folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| name == "__pycache__")
        || ["CACHEDIR.TAG", "pyvenv.cfg"].iter().any(|sign| folder.join(sign).is_file())
}

enum Found {
    File(PathBuf, Metadata),
    Folder(PathBuf),
}

fn inside(folder: &Path) -> Option<Vec<Found>> {
    let items = std::fs::read_dir(folder).ok()?.flatten();
    let found = items.filter(|item| !private(&item.file_name().to_string_lossy())).filter_map(|item| {
        let kind = item.file_type().ok()?;
        if kind.is_dir() {
            Some(Found::Folder(item.path()))
        } else if kind.is_file() {
            Some(Found::File(item.path(), item.metadata().ok()?))
        } else {
            None
        }
    });
    Some(found.collect())
}

impl Before {
    pub fn new(command: &str, folder: Option<&Path>) -> Option<Self> {
        static LEFTOVERS: Once = Once::new();
        let older = older();
        LEFTOVERS.call_once(|| {
            let _ = std::fs::remove_dir_all(older.join("held"));
        });
        Self::within(root().ok()?, older, command, folder)
    }

    fn within(root: PathBuf, older: PathBuf, command: &str, folder: Option<&Path>) -> Option<Self> {
        let base = folder.unwrap_or(&root).canonicalize().ok()?;
        let held = older.join("held").join(new_name());
        let mut before = Self {
            older,
            held,
            at: SystemTime::now(),
            files: HashMap::new(),
            folders: HashSet::new(),
            listed: Vec::new(),
            named: Vec::new(),
            root,
        };
        let mut places = Vec::new();
        for piece in pieces(command) {
            before.note(&meant(&before.root, &base, &piece), &mut places);
        }
        if allowed(&before.root, &base) {
            places.push((base, true));
        }
        before.look(places);
        before.copy_all();
        before.at = SystemTime::now();
        (!before.named.is_empty() || !before.listed.is_empty()).then_some(before)
    }

    fn note(&mut self, path: &Path, places: &mut Vec<(PathBuf, bool)>) {
        let wild = |part: &Component| part.as_os_str().to_string_lossy().contains(['*', '?', '[', '{']);
        let parts: Vec<Component> = path.components().collect();
        if let Some(at) = parts.iter().position(wild) {
            let folder: PathBuf = parts[..at].iter().collect();
            if let Ok(folder) = folder.canonicalize()
                && allowed(&self.root, &folder)
            {
                places.push((folder, at + 1 < parts.len()));
            }
            return;
        }
        let real = path.canonicalize().or_else(|problem| {
            let (folder, name) = path.parent().zip(path.file_name()).ok_or(problem)?;
            Ok::<_, std::io::Error>(folder.canonicalize()?.join(name))
        });
        let Some(real) = real.ok().filter(|real| allowed(&self.root, real)) else {
            return;
        };
        if real.is_dir() {
            places.push((real, true));
        } else {
            if let Ok(meta) = real.metadata() {
                self.see(real.clone(), &meta);
            }
            self.named.push(real);
        }
    }

    fn see(&mut self, path: PathBuf, meta: &Metadata) {
        self.files.insert(path, Seen { size: meta.len(), changed: meta.modified().ok(), copy: None });
    }

    fn look(&mut self, places: Vec<(PathBuf, bool)>) {
        let started = Instant::now();
        let mut left = VecDeque::from(places);
        while let Some((folder, deep)) = left.pop_front() {
            let deep = deep && folder != self.root;
            if self.listed.iter().any(|(known, whole)| *known == folder && (*whole || !deep)) || built(&folder) {
                continue;
            }
            if self.files.len() + self.folders.len() > SEEN || started.elapsed() > LOOKING {
                break;
            }
            let Some(found) = inside(&folder) else {
                continue;
            };
            for one in found {
                match one {
                    Found::File(path, meta) => self.see(path, &meta),
                    Found::Folder(path) => {
                        if deep {
                            left.push_back((path.clone(), true));
                        }
                        self.folders.insert(path);
                    }
                }
            }
            self.folders.insert(folder.clone());
            self.listed.push((folder, deep));
        }
    }

    fn copy_all(&mut self) {
        let started = Instant::now();
        let named: HashSet<&PathBuf> = self.named.iter().collect();
        let mut order: Vec<(bool, u64, PathBuf)> =
            self.files.iter().map(|(path, seen)| (!named.contains(path), seen.size, path.clone())).collect();
        order.sort();
        if order.is_empty() || std::fs::create_dir_all(&self.held).is_err() {
            return;
        }
        let mut bytes = 0;
        for (_, size, path) in order {
            if bytes + size > COPIED || started.elapsed() > COPYING {
                break;
            }
            let name = new_name();
            let here = path.metadata().is_ok_and(|meta| !away(&meta));
            if here && copy(&path, &self.held.join(&name)).is_ok() {
                bytes += size;
                self.files.entry(path).and_modify(|seen| seen.copy = Some(name));
            }
        }
    }

    fn fresh(&self) -> (Vec<PathBuf>, BTreeSet<PathBuf>, usize) {
        let started = Instant::now();
        let (mut files, mut folders, mut beyond) = (Vec::new(), BTreeSet::new(), 0);
        for path in self.named.iter().filter(|path| !self.files.contains_key(*path)) {
            if path.is_dir() {
                folders.insert(path.clone());
            } else if path.is_file() {
                files.push(path.clone());
            }
        }
        let mut left: VecDeque<PathBuf> =
            folders.iter().cloned().chain(self.listed.iter().map(|(folder, _)| folder.clone())).collect();
        while let Some(folder) = left.pop_front() {
            if built(&folder) {
                continue;
            }
            for one in inside(&folder).into_iter().flatten() {
                match one {
                    Found::File(path, _) if self.files.contains_key(&path) || files.contains(&path) => {}
                    Found::File(..) if files.len() >= TOLD || started.elapsed() > LOOKING => beyond += 1,
                    Found::File(path, _) => files.push(path),
                    Found::Folder(path) if self.folders.contains(&path) => {}
                    Found::Folder(path) => {
                        if folders.insert(path.clone()) {
                            left.push_back(path);
                        }
                    }
                }
            }
        }
        (files, folders, beyond)
    }

    pub fn changes(self) -> Changes {
        let (fresh, folders, mut left) = self.fresh();
        let place = |path: &Path| shown(&self.root, path);
        let (mut changed, mut gone, mut spare, mut lost) = (Vec::new(), Vec::new(), HashSet::new(), HashMap::new());
        let mut known: Vec<(&PathBuf, &Seen)> = self.files.iter().collect();
        known.sort_by_key(|(path, _)| *path);
        for (path, seen) in known {
            let now = std::fs::symlink_metadata(path).ok();
            if now.as_ref().is_some_and(|now| now.len() == seen.size && now.modified().ok() == seen.changed) {
                continue;
            }
            let Some(name) = &seen.copy else {
                left += 1;
                continue;
            };
            let was = mark_of(&self.held.join(name)).unwrap_or_default();
            let written = match now {
                Some(now) if !now.is_file() || now.len() > READ => {
                    left += 1;
                    continue;
                }
                Some(_) => mark_of(path).unwrap_or_default(),
                None => String::new(),
            };
            if written == was {
                continue;
            }
            if changed.len() + gone.len() >= TOLD || std::fs::rename(self.held.join(name), self.older.join(name)).is_err() {
                left += 1;
                continue;
            }
            let list = if written.is_empty() { &mut gone } else { &mut changed };
            if written.is_empty() {
                lost.entry(was.clone()).or_insert_with(Vec::new).push(place(path));
            }
            list.push(Saved { path: place(path), written, before: Some(name.clone()), from: None });
            spare.insert(was);
        }
        let folders = folders.iter().map(|path| Saved { path: place(path), written: String::new(), before: None, from: None });
        let mut files: Vec<Saved> = folders.collect();
        for path in fresh {
            let made = path.metadata().ok().filter(|meta| meta.len() <= READ).and_then(|meta| {
                let written = mark_of(&path).ok()?;
                let new = meta.modified().is_ok_and(|when| when >= self.at);
                (new || spare.contains(&written)).then_some(written)
            });
            match made {
                Some(written) => {
                    let from = lost.get_mut(&written).and_then(|places| came_from(places, &path));
                    files.push(Saved { path: place(&path), written, before: None, from });
                }
                None => left += 1,
            }
        }
        if !spare.is_empty() {
            make_room(&self.older);
        }
        files.extend(changed);
        files.extend(gone);
        Changes { files, left }
    }
}

fn came_from(places: &mut Vec<String>, now: &Path) -> Option<String> {
    let name = now.file_name()?.to_string_lossy();
    let same = places.iter().position(|place| place.rsplit('/').next() == Some(&*name));
    let at = same.or(if places.is_empty() { None } else { Some(0) })?;
    Some(places.remove(at))
}

impl Drop for Before {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.held);
    }
}

#[cfg(test)]
mod tests {
    use super::super::What;
    use super::*;
    use crate::testutil::TempDir;

    struct Home {
        _folder: TempDir,
        root: PathBuf,
        older: PathBuf,
    }

    impl Home {
        fn new(files: &[(&str, &str)]) -> Self {
            let folder = TempDir::new();
            let root = folder.path().canonicalize().unwrap().join("home");
            let older = root.parent().unwrap().join("older");
            let home = Self { _folder: folder, root, older };
            for (name, text) in files {
                home.write(name, text);
            }
            std::thread::sleep(Duration::from_millis(5));
            home
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn before(&self, command: &str, folder: &str) -> Before {
            let folder = Some(self.root.join(folder)).filter(|_| !folder.is_empty());
            Before::within(self.root.clone(), self.older.clone(), command, folder.as_deref()).unwrap()
        }

        fn named(&self, command: &str, folder: &str) -> Vec<String> {
            let folder = Some(self.root.join(folder)).filter(|_| !folder.is_empty());
            named_under(&self.root, command, folder)
        }

        fn all(&self) -> Vec<(String, String)> {
            let mut left = vec![self.root.clone()];
            let mut found = Vec::new();
            while let Some(folder) = left.pop() {
                for item in std::fs::read_dir(folder).unwrap().flatten() {
                    let path = item.path();
                    if path.is_dir() {
                        found.push((shown(&self.root, &path), "folder".into()));
                        left.push(path);
                    } else {
                        found.push((shown(&self.root, &path), std::fs::read_to_string(&path).unwrap()));
                    }
                }
            }
            found.sort();
            found
        }
    }

    fn kinds(changes: &Changes) -> Vec<(&str, What)> {
        changes.files.iter().map(|one| (one.path.as_str(), one.what())).collect()
    }

    #[test]
    fn a_command_tells_every_file_it_names() {
        let home = Home::new(&[("Downloads/invoice-march.txt", "a"), ("Downloads/invoice-april.txt", "b"), ("Downloads/photo.jpg", "c"), ("Old/notes.txt", "d")]);
        let both = ["Downloads/invoice-april.txt", "Downloads/invoice-march.txt"];
        assert_eq!(home.named("rm Downloads/invoice-*.txt", ""), both);
        assert_eq!(home.named("rm -f invoice-march.txt 'invoice-april.txt'", "Downloads"), both);
        assert_eq!(home.named("rm ~/Downloads/invoice-march.txt", "Old"), both[1..]);
        assert_eq!(home.named("rm -r Old", ""), ["Old and everything in it"]);
        assert!(home.named("rm missing.txt", "").is_empty());
    }

    #[test]
    fn all_that_a_command_did_in_its_folder_can_be_put_back() {
        let home = Home::new(&[("work/a.txt", "a"), ("work/b.txt", "b"), ("work/old/c.txt", "c"), ("work/same.txt", "s")]);
        let was = home.all();
        let before = home.before("python tidy.py", "work");
        home.write("work/a.txt", "changed");
        home.write("work/new/d.txt", "made");
        std::fs::remove_file(home.root.join("work/b.txt")).unwrap();
        std::fs::remove_dir_all(home.root.join("work/old")).unwrap();
        let changes = before.changes();
        assert_eq!(
            kinds(&changes),
            [
                ("work/new", What::Folder),
                ("work/new/d.txt", What::Made),
                ("work/a.txt", What::Changed),
                ("work/b.txt", What::Removed),
                ("work/old/c.txt", What::Removed),
            ]
        );
        assert_eq!(changes.left, 0);
        let outcomes = super::super::kept::undo_in(&home.root, &changes.files, &home.older);
        assert!(outcomes.iter().all(|one| one.outcome.is_ok()));
        assert_eq!(home.all(), was);
        assert!(std::fs::read_dir(home.older.join("held")).unwrap().next().is_none());
    }

    #[test]
    fn files_named_in_a_command_are_kept_when_it_runs_in_the_home_folder() {
        let home = Home::new(&[("Docs/my plan.txt", "plan"), ("Pictures/one.jpg", "1"), ("Music/far.mp3", "far")]);
        let command = "mv \"Docs/my plan.txt\" ~/Pictures/ && rm $HOME/Pictures/*.jpg > log.txt";
        let before = home.before(command, "");
        assert!(!before.files.contains_key(&home.root.join("Music/far.mp3")));
        std::fs::rename(home.root.join("Docs/my plan.txt"), home.root.join("Pictures/my plan.txt")).unwrap();
        std::fs::remove_file(home.root.join("Pictures/one.jpg")).unwrap();
        home.write("log.txt", "done");
        let changes = before.changes();
        let mut found = kinds(&changes);
        found.sort_by_key(|(path, _)| *path);
        let expected = [
            ("Docs/my plan.txt", What::Removed),
            ("Pictures/my plan.txt", What::Made),
            ("Pictures/one.jpg", What::Removed),
            ("log.txt", What::Made),
        ];
        assert_eq!(found, expected);
        let from: Vec<&str> = changes.files.iter().filter_map(|one| one.from.as_deref()).collect();
        assert_eq!(from, ["Docs/my plan.txt"]);
    }

    #[test]
    fn a_file_that_came_from_somewhere_else_is_never_removed() {
        let home = Home::new(&[("work/a.txt", "a"), ("far/away/only.txt", "the only copy")]);
        let before = home.before("sh collect.sh", "work");
        std::fs::rename(home.root.join("far/away/only.txt"), home.root.join("work/only.txt")).unwrap();
        let changes = before.changes();
        assert!(changes.files.is_empty() && changes.left == 1);
    }

    #[test]
    fn private_and_built_folders_are_left_alone() {
        let home = Home::new(&[("work/a.txt", "a"), ("work/.git/config", "x"), ("work/target/CACHEDIR.TAG", "tag")]);
        let before = home.before("make", "work");
        home.write("work/.git/config", "y");
        home.write("work/target/out.bin", "built");
        let changes = before.changes();
        assert!(changes.files.is_empty() && changes.left == 0);
    }

    #[test]
    fn a_command_is_split_the_way_a_shell_does_it() {
        let found = pieces("cp -r 'My Files/a b.txt' --to=out/x;cat \"q r\">z.txt");
        assert_eq!(found, ["cp", "My Files/a b.txt", "out/x", "cat", "q r", "z.txt"]);
        #[cfg(not(windows))]
        assert_eq!(pieces(r"rm one\ two.txt"), ["rm", "one two.txt"]);
    }
}
