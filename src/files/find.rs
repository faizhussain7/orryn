use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::ignored::Ignored;
use super::pattern::{self, Pattern};
use super::{Entry, Root, entry, near, private, resolve, root_of};

const SEARCH_TIME: Duration = Duration::from_secs(5);
const MAX_VISITED: usize = 250_000;

enum Wanted {
    Newest,
    Words { words: Vec<String>, parts: Vec<String> },
    Pattern(Pattern),
}

#[derive(PartialEq, PartialOrd)]
enum Fit {
    No,
    Near,
    Yes,
}

impl Wanted {
    fn new(text: &str) -> Self {
        let text = text.to_lowercase();
        let cut = |text: &str, ends: fn(char) -> bool| text.split(ends).filter(|word| !word.is_empty()).map(str::to_string).collect::<Vec<_>>();
        let words = cut(&text, char::is_whitespace);
        if words.is_empty() { Self::Newest } else { Self::Words { words, parts: cut(&text, |c| !c.is_alphanumeric()) } }
    }

    fn fits(&self, start: &Path, item: &std::fs::DirEntry, folder: bool) -> Fit {
        let name = item.file_name().to_string_lossy().to_lowercase();
        let near = |parts: &[String]| {
            !parts.is_empty() && parts.iter().all(|part| name.split(|c: char| !c.is_alphanumeric()).any(|word| near(part, word)))
        };
        let yes = match self {
            Self::Newest => !folder,
            Self::Words { words, .. } => words.iter().all(|word| name.contains(word)),
            Self::Pattern(pattern) => !folder && pattern.fits(&super::shown(start, &item.path())),
        };
        match self {
            _ if yes => Fit::Yes,
            Self::Words { parts, .. } if near(parts) => Fit::Near,
            _ => Fit::No,
        }
    }
}

fn look(root: &Root, start: PathBuf, wanted: &Wanted, most: usize) -> Vec<Entry> {
    let started = Instant::now();
    let rules = Ignored::above(start.parent().unwrap_or(&start), &root.path);
    let mut folders = VecDeque::from([(start.clone(), rules, false)]);
    let mut aside = VecDeque::new();
    let (mut found, mut similar, mut visited) = (Vec::new(), Vec::new(), 0);
    loop {
        let next = folders.pop_front().or_else(|| if found.is_empty() { aside.pop_front() } else { None });
        let Some((folder, rules, left_out)) = next else {
            break;
        };
        if visited > MAX_VISITED || started.elapsed() > SEARCH_TIME {
            break;
        }
        let rules = if left_out || folder == root.path { rules } else { rules.inside(&folder) };
        for item in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            visited += 1;
            let Ok(kind) = item.file_type() else {
                continue;
            };
            if private(&item.file_name().to_string_lossy()) || kind.is_symlink() {
                continue;
            }
            let ignored = !left_out && rules.holds(&item.path(), kind.is_dir());
            if kind.is_dir() {
                let line = if ignored || left_out { &mut aside } else { &mut folders };
                line.push_back((item.path(), rules.clone(), ignored || left_out));
            }
            match wanted.fits(&start, &item, kind.is_dir()) {
                Fit::Yes if !ignored => found.extend(entry(root, &item)),
                Fit::Yes | Fit::Near if similar.len() < super::MAX_FOUND => similar.extend(entry(root, &item)),
                _ => {}
            }
        }
    }
    if found.is_empty() {
        found = similar;
    }
    found.sort_by_key(|hit| std::cmp::Reverse(hit.changed));
    found.truncate(most);
    found
}

pub fn find(query: &str, most: usize) -> Result<Vec<Entry>, String> {
    let (start, wanted) = if pattern::is(query) {
        let (folder, rest) = pattern::split(query.trim());
        (folder, Wanted::Pattern(Pattern::new(&rest, false).anywhere()))
    } else {
        (String::new(), Wanted::new(query))
    };
    let (root, rest) = root_of(&start)?;
    let start = if rest.is_empty() { root.path.clone() } else { resolve(&root, &rest, Some(true))? };
    std::fs::read_dir(&start).map_err(|e| format!("Could not open your files: {e}"))?;
    Ok(look(&root, start, &wanted, most))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn found(folder: &Path, query: &str) -> Vec<String> {
        let root = Root::plain(folder.canonicalize().unwrap());
        let wanted = if pattern::is(query) { Wanted::Pattern(Pattern::new(query, false).anywhere()) } else { Wanted::new(query) };
        let mut names: Vec<String> = look(&root, root.path.clone(), &wanted, 20).into_iter().map(|hit| hit.path).collect();
        names.sort();
        names
    }

    #[test]
    fn files_are_found_by_words_and_by_pattern_and_made_ones_come_last() {
        let folder = TempDir::new();
        for name in ["app/src/main.rs", "app/src/ui/card.rs", "app/target/debug/card.rs", "app/target/only.rs", "Lease 2026.pdf", ".hidden/lease.pdf"] {
            let path = folder.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        std::fs::write(folder.path().join("app/.gitignore"), "target/\n").unwrap();
        assert_eq!(found(folder.path(), "*.rs"), ["app/src/main.rs", "app/src/ui/card.rs"]);
        assert_eq!(found(folder.path(), "app/src/*.rs"), ["app/src/main.rs"]);
        assert_eq!(found(folder.path(), "card"), ["app/src/ui/card.rs"]);
        assert_eq!(found(folder.path(), "only.rs"), ["app/target/only.rs"]);
        assert_eq!(found(folder.path(), "lease"), ["Lease 2026.pdf"]);
        assert_eq!(found(folder.path(), "leese"), ["Lease 2026.pdf"]);
    }
}
