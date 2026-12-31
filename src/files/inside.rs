use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Entry, resolve, root, shown};

pub const FILES: usize = 20;
const LINES: usize = 3;
const LINES_IN_ONE: usize = 40;
const LETTERS: usize = 220;
const PLAIN_BYTES: u64 = 4 * 1024 * 1024;
const PLAIN_TIME: Duration = Duration::from_secs(8);
const PAPER_TIME: Duration = Duration::from_secs(15);
const PAPER_CHARS: usize = 400_000;
const VISITED: usize = 250_000;

pub struct Line {
    pub number: usize,
    pub text: String,
}

pub struct Hit {
    pub entry: Entry,
    pub lines: Vec<Line>,
    pub more: usize,
    exact: bool,
}

pub struct Looked {
    pub place: String,
    pub hits: Vec<Hit>,
    pub total: usize,
    pub left: usize,
}

struct Wanted {
    whole: String,
    words: Vec<String>,
}

impl Wanted {
    fn new(text: &str) -> Option<Self> {
        let whole = text.trim().to_lowercase();
        let words: Vec<String> = whole.split_whitespace().map(str::to_string).collect();
        (!words.is_empty()).then_some(Self { whole, words })
    }

    fn lines(&self, text: &str, most: usize) -> Option<(Vec<Line>, usize, bool)> {
        let lower = text.to_lowercase();
        if !self.words.iter().all(|word| lower.contains(word)) {
            return None;
        }
        let exact = lower.contains(&self.whole);
        let longest = self.words.iter().max_by_key(|word| word.len())?;
        let tiers: [&dyn Fn(&str) -> bool; 3] = [
            &|line| line.contains(&self.whole),
            &|line| self.words.iter().all(|word| line.contains(word)),
            &|line| line.contains(longest),
        ];
        let found = tiers.iter().find_map(|fits| {
            let mut total = 0;
            let mut lines = Vec::new();
            for (at, line) in text.lines().enumerate() {
                if fits(&line.to_lowercase()) {
                    total += 1;
                    if lines.len() < most {
                        lines.push(Line { number: at + 1, text: excerpt(line, longest) });
                    }
                }
            }
            (total > 0).then_some((lines, total))
        });
        let (lines, total) = found?;
        let more = total - lines.len();
        Some((lines, more, exact))
    }
}

fn excerpt(line: &str, word: &str) -> String {
    let line = line.trim();
    let count = line.chars().count();
    if count <= LETTERS {
        return line.to_string();
    }
    let at = line.to_lowercase().find(word).map_or(0, |at| line.char_indices().take_while(|(byte, _)| *byte < at).count());
    let from = at.saturating_sub(LETTERS / 3).min(count - LETTERS);
    let part: String = line.chars().skip(from).take(LETTERS).collect();
    let (before, after) = (if from > 0 { "…" } else { "" }, if from + LETTERS < count { "…" } else { "" });
    format!("{before}{}{after}", part.trim())
}

#[cfg(target_os = "macos")]
pub(super) fn away(meta: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const DATALESS: u32 = 0x4000_0000;
    meta.st_flags() & DATALESS != 0
}

#[cfg(windows)]
pub(super) fn away(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL: u32 = 0x0040_0000;
    meta.file_attributes() & (OFFLINE | RECALL) != 0
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn away(_: &std::fs::Metadata) -> bool {
    false
}

fn plain(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = vec![0; 1024];
    let size = file.read(&mut bytes).ok()?;
    bytes.truncate(size);
    if bytes.contains(&0) {
        return None;
    }
    file.take(PLAIN_BYTES).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn paper(path: &Path) -> Option<String> {
    crate::documents::text(path, PAPER_CHARS)?.ok().map(|(text, _)| text)
}

fn entry(root: &Path, path: &Path, meta: &std::fs::Metadata) -> Entry {
    Entry { path: shown(root, path), folder: false, size: meta.len(), changed: meta.modified().ok() }
}

pub fn search(asked: &str, place: &str) -> Result<Looked, String> {
    let wanted = Wanted::new(asked).ok_or("Say which words to look for")?;
    let root = root()?;
    let start = resolve(&root, place, None)?;
    let shown_place = shown(&root, &start);
    if start.is_file() {
        let meta = start.metadata().map_err(|e| format!("Could not open that file: {e}"))?;
        let text = if crate::documents::paper(&start) { paper(&start) } else { plain(&start) };
        let text = text.ok_or("That file has no text to look through")?;
        let hits: Vec<Hit> = wanted
            .lines(&text, LINES_IN_ONE)
            .map(|(lines, more, exact)| Hit { entry: entry(&root, &start, &meta), lines, more, exact })
            .into_iter()
            .collect();
        return Ok(Looked { place: shown_place, total: hits.len(), hits, left: 0 });
    }
    std::fs::read_dir(&start).map_err(|e| format!("Could not open that folder: {e}"))?;
    Ok(look_through(&root, start, &wanted, shown_place))
}

fn look_through(root: &Path, start: PathBuf, wanted: &Wanted, place: String) -> Looked {
    let started = Instant::now();
    let mut folders = VecDeque::from([start]);
    let mut papers = Vec::new();
    let (mut hits, mut left, mut visited) = (Vec::new(), 0, 0);
    while let Some(folder) = folders.pop_front() {
        for item in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            visited += 1;
            let late = visited > VISITED || started.elapsed() > PLAIN_TIME;
            let Ok(kind) = item.file_type() else {
                continue;
            };
            if super::private(&item.file_name().to_string_lossy()) || kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if late { left += 1 } else { folders.push_back(item.path()) }
                continue;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            let path = item.path();
            if crate::documents::paper(&path) {
                papers.push((path, meta));
            } else if late || meta.len() > PLAIN_BYTES || away(&meta) {
                left += usize::from(late || away(&meta));
            } else if let Some((lines, more, exact)) = plain(&path).and_then(|text| wanted.lines(&text, LINES)) {
                hits.push(Hit { entry: entry(root, &path, &meta), lines, more, exact });
            }
        }
    }
    papers.sort_by_key(|(_, meta)| std::cmp::Reverse(meta.modified().ok()));
    for (path, meta) in papers {
        if started.elapsed() > PAPER_TIME || away(&meta) {
            left += 1;
        } else if let Some((lines, more, exact)) = paper(&path).and_then(|text| wanted.lines(&text, LINES)) {
            hits.push(Hit { entry: entry(root, &path, &meta), lines, more, exact });
        }
    }
    hits.sort_by_key(|hit| std::cmp::Reverse((hit.exact, hit.entry.changed)));
    let total = hits.len();
    hits.truncate(FILES);
    Looked { place, hits, total, left }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn found(folder: &Path, words: &str) -> Vec<(String, usize)> {
        let root = folder.canonicalize().unwrap();
        let looked = look_through(&root, root.clone(), &Wanted::new(words).unwrap(), String::new());
        looked.hits.into_iter().map(|hit| (hit.entry.path, hit.lines[0].number)).collect()
    }

    #[test]
    fn files_are_found_by_what_is_inside_them() {
        let folder = TempDir::new();
        let write = |name: &str, text: &[u8]| {
            let path = folder.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("lease.txt", b"Flat 4\nThe Notice Period is ninety days\n");
        write("old/plan.md", b"notice the long\nperiod of rain\n");
        write("photo.bin", b"notice period\0\x01\x02");
        write(".secret/notes.txt", b"notice period");
        write("list.txt", b"milk\neggs\n");
        assert_eq!(found(folder.path(), "notice period"), [("lease.txt".into(), 2), ("old/plan.md".into(), 2)]);
        assert_eq!(found(folder.path(), "EGGS"), [("list.txt".into(), 2)]);
        assert!(found(folder.path(), "bread").is_empty());
    }

    #[test]
    fn a_very_long_line_is_shown_around_the_word() {
        let line = format!("{}the deposit is 900{}", "a ".repeat(400), " b".repeat(400));
        let shown = excerpt(&line, "deposit");
        assert!(shown.contains("deposit is 900") && shown.chars().count() <= LETTERS + 2, "{shown}");
        assert!(shown.starts_with('…') && shown.ends_with('…'));
        assert_eq!(excerpt("  short  ", "short"), "short");
    }

    #[test]
    fn many_lines_are_counted_but_only_a_few_are_shown() {
        let text = "rent\n".repeat(10);
        let (lines, more, exact) = Wanted::new("rent").unwrap().lines(&text, LINES).unwrap();
        assert_eq!((lines.len(), more, exact), (3, 7, true));
        assert!(Wanted::new("  ").is_none());
    }
}
