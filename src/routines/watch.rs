use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::state::{AppSettings, SharedState};

const MOST_LINES: usize = 4_000;
const MOST_CHARS: usize = 400_000;
const LINE: usize = 300;
const SHOWN: usize = 5;
const TOLD: usize = 6_000;
const FILES: &[&str] = &[
    "txt", "md", "csv", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf", "json", "xml", "yml", "yaml", "toml", "log", "html", "htm", "zip", "png", "jpg",
    "jpeg", "gif", "mp3", "mp4", "mov", "py", "js", "ts", "rs", "java", "kt", "swift", "go", "sh",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Watch {
    File(String),
    Page(String),
    Command(String),
    Service { server: String, service: String, uri: String, title: String },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change {
    pub fresh: Vec<String>,
    pub gone: usize,
}

fn clip(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

fn mark(line: &str) -> u64 {
    let digest = Sha256::digest(line.as_bytes());
    u64::from_be_bytes(std::array::from_fn(|at| digest[at]))
}

pub(super) fn marks(lines: &[String]) -> Vec<u64> {
    lines.iter().map(|line| mark(line)).collect()
}

pub(super) fn compare(seen: &[u64], now: &[String]) -> Option<Change> {
    let before: HashSet<u64> = seen.iter().copied().collect();
    let after: HashSet<u64> = marks(now).into_iter().collect();
    let mut told = HashSet::new();
    let fresh: Vec<String> = now.iter().filter(|line| !before.contains(&mark(line)) && told.insert(*line)).cloned().collect();
    let gone = before.difference(&after).count();
    (!fresh.is_empty() || gone > 0).then_some(Change { fresh, gone })
}

fn counted(count: usize) -> String {
    if count == 1 { "1 line".into() } else { format!("{count} lines") }
}

impl Change {
    pub fn short(&self) -> String {
        if self.fresh.is_empty() {
            return format!("{} removed", counted(self.gone));
        }
        let mut told: Vec<String> = self.fresh.iter().take(SHOWN).map(|line| clip(line, LINE / 2)).collect();
        if self.fresh.len() > SHOWN {
            told.push(format!("and {} more", self.fresh.len() - SHOWN));
        }
        told.join("\n")
    }

    pub fn whole(&self) -> String {
        let removed = if self.gone > 0 { format!("{} from before not there any more.\n", counted(self.gone)) } else { String::new() };
        clip(&format!("{removed}New since the last look:\n{}", self.fresh.join("\n")), TOLD)
    }
}

fn lines(text: &str) -> Vec<String> {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.map(|line| clip(line, LINE)).take(MOST_LINES).collect()
}

fn folder(path: &Path) -> Result<Vec<String>, String> {
    let found = std::fs::read_dir(path).map_err(|e| format!("Could not open that folder: {e}"))?;
    let mut names: Vec<String> = found.flatten().map(|one| one.file_name().to_string_lossy().into_owned()).filter(|name| !name.starts_with('.')).collect();
    names.sort();
    names.truncate(MOST_LINES);
    Ok(names)
}

fn file(asked: &str) -> Result<Vec<String>, String> {
    let path = crate::files::exact(asked)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    if path.is_dir() {
        return folder(&path);
    }
    if let Some(Ok((text, _))) = crate::documents::text(&path, MOST_CHARS) {
        return Ok(lines(&text));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read that file: {e}"))?;
    if bytes.contains(&0) {
        return Ok(vec![format!("{} as it is now, {}", asked, crate::device::human_bytes(bytes.len() as u64))]);
    }
    Ok(lines(&String::from_utf8_lossy(&bytes)))
}

fn page(url: &str) -> Result<Vec<String>, String> {
    let found = crate::reader::lines(url).filter(|lines| !lines.is_empty());
    Ok(lines(&found.ok_or("The page could not be opened")?.join("\n")))
}

fn served(server: &str, uri: &str, title: &str, state: Option<&SharedState>) -> Result<Vec<String>, String> {
    let state = state.ok_or("Orryn is not open")?;
    match state.read().server(server) {
        None => return Err("This service was removed".into()),
        Some(server) if !server.on => return Err(format!("{} is off", server.name)),
        Some(_) => {}
    }
    Ok(lines(&crate::mcp::shares::read(server, uri, title, state)?.lines()))
}

impl Watch {
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().trim_matches(['"', '“', '”']);
        if let Some(command) = text.strip_prefix('$').or_else(|| text.strip_prefix('`')) {
            let command = command.trim_matches('`').trim();
            return (!command.is_empty()).then(|| Self::Command(command.into()));
        }
        let ending = text.rsplit('.').next().unwrap_or_default().to_lowercase();
        let named = text.contains("://") || !FILES.contains(&ending.as_str()) && !crate::files::exact(text).is_ok_and(|path| path.exists());
        if let Some(url) = crate::browse::address(text).filter(|_| named) {
            return Some(Self::Page(url));
        }
        (!text.is_empty()).then(|| Self::File(text.into()))
    }

    pub fn settled(self) -> Result<Self, String> {
        let Self::File(asked) = self else {
            return Ok(self);
        };
        if crate::bench::inner(&asked).is_some() {
            return Err("The Workbench belongs to one chat. Pick a file or folder of your own".into());
        }
        let exact = crate::files::exact(&asked);
        if asked.contains('/') || exact.as_ref().is_ok_and(|path| path.exists()) {
            return exact.map(|path| Self::File(crate::files::spoken(&path)));
        }
        crate::files::code_place(&asked).map(|path| Self::File(crate::files::spoken(&path)))
    }

    pub fn barred(&self, settings: &AppSettings) -> bool {
        match self {
            Self::File(path) => settings.house.folder(path) == Some(false),
            Self::Page(url) => settings.house.bars_site(url),
            Self::Command(command) => settings.house.bars_command(command, ""),
            Self::Service { .. } => false,
        }
    }

    pub fn of(&self) -> &str {
        match self {
            Self::File(of) | Self::Page(of) | Self::Command(of) | Self::Service { uri: of, .. } => of,
        }
    }

    pub fn name(&self) -> String {
        match self {
            Self::File(path) => path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_string(),
            Self::Page(url) => {
                let bare = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
                clip(bare.trim_start_matches("www.").trim_end_matches('/'), 60)
            }
            Self::Command(command) => format!("the result of “{}”", clip(command, 60)),
            Self::Service { service, title, .. } => format!("{} in {service}", clip(title, 60)),
        }
    }

    pub fn pause(&self) -> i64 {
        match self {
            Self::File(_) => 2,
            Self::Command(_) | Self::Service { .. } => 10,
            Self::Page(_) => 20,
        }
    }

    #[cfg(not(target_os = "android"))]
    pub(super) fn looks_alone(&self) -> bool {
        !matches!(self, Self::Service { .. })
    }

    pub(crate) fn look(&self, settings: &AppSettings, state: Option<&SharedState>) -> Result<Vec<String>, String> {
        if self.barred(settings) {
            return Err("Your rules keep Orryn away from this".into());
        }
        match self {
            Self::File(path) => file(path),
            Self::Page(url) => page(url),
            Self::Command(command) => crate::tools::printed(command, settings).map(|text| lines(&text)),
            Self::Service { server, uri, title, .. } => served(server, uri, title, state),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(text: &str) -> Vec<u64> {
        marks(&lines(text))
    }

    #[test]
    fn only_new_lines_are_told_and_moving_them_is_not_a_change() {
        assert_eq!(compare(&seen("a\nb\nc"), &lines("c\n\n a \nb")), None);
        let change = compare(&seen("Price: 1,299\nIn stock"), &lines("Price: 999\nIn stock")).unwrap();
        assert_eq!((change.fresh.clone(), change.gone), (vec!["Price: 999".to_string()], 1));
        assert_eq!(change.short(), "Price: 999");
        assert_eq!(compare(&seen("a\nb"), &lines("a")).unwrap().short(), "1 line removed");
        let many = compare(&[], &lines("1\n2\n3\n4\n5\n6\n7")).unwrap();
        assert!(many.short().ends_with("and 2 more"));
    }

    #[test]
    fn what_to_watch_is_told_from_how_it_is_written() {
        assert_eq!(Watch::read("https://example.com/news"), Some(Watch::Page("https://example.com/news".into())));
        assert_eq!(Watch::read("$ git status"), Some(Watch::Command("git status".into())));
        assert_eq!(Watch::read("`df -h`"), Some(Watch::Command("df -h".into())));
        assert_eq!(Watch::read("example.com/jobs"), Some(Watch::Page("https://example.com/jobs".into())));
        for path in ["Downloads/report.pdf", "notes.txt", "Downloads"] {
            assert_eq!(Watch::read(path), Some(Watch::File(path.into())), "{path}");
        }
        assert_eq!(Watch::read("  "), None);
    }

    #[test]
    fn a_file_a_folder_and_one_that_is_not_there_yet_can_be_watched() {
        let _here = crate::bench::of(Some("watch-looks"), false);
        crate::files::write("@bench/list.txt", "one\ntwo").unwrap();
        let settings = AppSettings::default();
        assert_eq!(Watch::File("@bench/list.txt".into()).look(&settings, None), Ok(vec!["one".to_string(), "two".into()]));
        assert_eq!(Watch::File("@bench/soon.txt".into()).look(&settings, None), Ok(Vec::new()));
        assert!(Watch::File("@bench".into()).look(&settings, None).unwrap().contains(&"list.txt".to_string()));
        assert!(Watch::File("@bench/no/such/place.txt".into()).look(&settings, None).is_err());
        assert!(Watch::File("@bench/list.txt".into()).settled().is_err());
    }
}
