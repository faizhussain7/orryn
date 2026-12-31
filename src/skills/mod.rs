#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod command;
pub mod get;
pub mod lesson;
pub mod limits;
mod page;
pub mod served;
#[cfg(test)]
mod tests;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use page::{Head, name_of, read, written};
use served::Source;

use crate::state::SharedState;

pub const PAGE: &str = "SKILL.md";

const MARK: &str = ".orryn";
const FILES: usize = 200;
const DEPTH: usize = 6;
const LARGEST_PAGE: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Own,
    Added,
    Other,
    Service,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skill {
    pub name: String,
    pub about: String,
    pub folder: PathBuf,
    pub origin: Origin,
    pub source: String,
    pub from: Option<Arc<Source>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Mark {
    #[serde(default)]
    own: bool,
    #[serde(default)]
    source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub name: String,
    pub about: String,
    pub source: String,
    pub own: bool,
    pub warnings: Vec<String>,
    pub files: Vec<(String, Vec<u8>)>,
}

impl Draft {
    pub fn write(name: &str, about: &str, body: &str) -> Result<Self, String> {
        let name = name_of(name);
        let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
        match (name.is_empty(), about.is_empty(), body.trim().is_empty()) {
            (true, ..) => Err("Give the skill a name".into()),
            (_, true, _) => Err("Say when Orryn should use this skill".into()),
            (.., true) => Err("Write what Orryn should do".into()),
            _ => Ok(Self {
                files: vec![(PAGE.into(), written(&name, &about, body).into_bytes())],
                name,
                about,
                source: String::new(),
                own: true,
                warnings: Vec::new(),
            }),
        }
    }

    pub fn text(&self) -> String {
        let page = self.files.iter().find(|(path, _)| path == PAGE);
        page.map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default()
    }

    pub fn install(&self) -> Result<(), String> {
        self.install_in(&home())
    }

    pub fn install_in(&self, home: &Path) -> Result<(), String> {
        let told = |error: std::io::Error| format!("The skill could not be saved: {error}");
        std::fs::create_dir_all(home).map_err(told)?;
        let fresh = home.join(format!(".new-{}", uuid::Uuid::new_v4()));
        let outcome = self.fill(&fresh).and_then(|()| {
            let place = home.join(&self.name);
            let old = home.join(format!(".old-{}", uuid::Uuid::new_v4()));
            let replaced = place.exists();
            if replaced {
                std::fs::rename(&place, &old)?;
            }
            let moved = std::fs::rename(&fresh, &place);
            if replaced {
                match moved {
                    Ok(()) => std::fs::remove_dir_all(&old)?,
                    Err(_) => std::fs::rename(&old, &place)?,
                }
            }
            moved
        });
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&fresh);
        }
        outcome.map_err(told)
    }

    fn fill(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder)?;
        for (path, bytes) in &self.files {
            let Some(path) = inside(path) else {
                return Err(std::io::ErrorKind::InvalidInput.into());
            };
            let place = folder.join(path);
            if let Some(parent) = place.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(place, bytes)?;
        }
        let mark = Mark { own: self.own, source: self.source.clone() };
        std::fs::write(folder.join(MARK), serde_json::to_vec(&mark)?)
    }
}

impl Skill {
    pub fn callable(&self) -> bool {
        !TAKEN.contains(&self.name.as_str())
    }

    pub fn body(&self, state: &SharedState) -> Result<String, String> {
        let text = match &self.from {
            Some(from) => from.page(state),
            None => page_in(&self.folder),
        };
        text.and_then(|text| read(&text)).map(|head| head.body)
    }

    pub fn files(&self) -> Vec<String> {
        if let Some(from) = &self.from {
            return from.skill.files();
        }
        let mut found = Vec::new();
        gather(&self.folder, &self.folder, FILES, &mut found);
        found.retain(|path| !path.eq_ignore_ascii_case(PAGE));
        found.sort();
        found
    }

    pub fn file(&self, path: &str, state: &SharedState) -> Result<String, String> {
        let path = path.trim().trim_start_matches("./");
        let known = self.files();
        let found = known.iter().find(|known| *known == path).or_else(|| {
            let mut same = known.iter().filter(|known| known.rsplit('/').next() == path.rsplit('/').next());
            same.next().filter(|_| same.next().is_none())
        });
        let Some(found) = found else {
            let list = if known.is_empty() { "no other files".into() } else { known.join(", ") };
            return Err(format!("The skill has no file \"{path}\". It has: {list}"));
        };
        if let Some(from) = &self.from {
            return from.file(found, state).map(|text| text.to_string());
        }
        let place = self.folder.join(found);
        if std::fs::metadata(&place).is_ok_and(|about| about.len() > LARGEST_PAGE) {
            return Err("This file is too big to read".into());
        }
        let bytes = std::fs::read(place).map_err(|error| error.to_string())?;
        String::from_utf8(bytes).map_err(|_| "This file is not text".into())
    }

    pub fn draft(&self) -> Result<Draft, String> {
        if self.from.is_some() {
            return Err("This skill belongs to a service".into());
        }
        let mut files = vec![(PAGE.to_string(), page_in(&self.folder)?.into_bytes())];
        for path in self.files() {
            let bytes = std::fs::read(self.folder.join(&path)).map_err(|error| error.to_string())?;
            files.push((path, bytes));
        }
        Ok(Draft {
            name: self.name.clone(),
            about: self.about.clone(),
            source: self.source.clone(),
            own: self.origin == Origin::Own,
            warnings: Vec::new(),
            files,
        })
    }

    pub fn remove(&self) -> Result<(), String> {
        if !matches!(self.origin, Origin::Own | Origin::Added) || self.folder.parent() != Some(&home()) {
            return Err("This skill belongs to another app".into());
        }
        std::fs::remove_dir_all(&self.folder).map_err(|error| format!("The skill could not be removed: {error}"))
    }
}

const TAKEN: &[&str] = &[
    "tools", "help", "files", "device", "battery", "permissions", "perms", "contacts", "contact", "calendar", "schedule",
    "event", "location", "gps", "photos", "gallery", "bluetooth", "bt", "phone", "sim", "sensors", "hardware", "camera",
    "mic", "clipboard", "maps", "remind", "remember", "memories", "vault", "web",
];

pub fn called<'a>(skills: &'a [Skill], prompt: &'a str) -> Option<(&'a Skill, &'a str)> {
    let rest = prompt.trim_start().strip_prefix('/')?;
    let (word, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let name = word.to_lowercase();
    let skill = skills.iter().find(|skill| skill.name == name && skill.callable())?;
    Some((skill, rest.trim()))
}

pub fn home() -> PathBuf {
    crate::paths::app_root().join("skills")
}

fn inside(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let plain = path.components().all(|part| matches!(part, Component::Normal(_)));
    let bare = path.to_str()?;
    (plain && path.components().count() <= DEPTH && !bare.contains(['\\', ':', '\0'])).then(|| path.to_path_buf())
}

fn gather(root: &Path, folder: &Path, most: usize, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let Ok(kind) = entry.file_type() else { continue };
        if found.len() >= most || skipped(&name.to_string_lossy()) {
            continue;
        }
        let place = entry.path();
        let Ok(path) = place.strip_prefix(root) else { continue };
        if kind.is_dir() && path.components().count() < DEPTH {
            gather(root, &place, most, found);
        } else if kind.is_file() {
            found.push(path.components().filter_map(|part| part.as_os_str().to_str()).collect::<Vec<_>>().join("/"));
        }
    }
}

fn skipped(name: &str) -> bool {
    name.starts_with('.') || ["node_modules", "__pycache__", "__MACOSX", "target"].contains(&name)
}

fn page_in(folder: &Path) -> Result<String, String> {
    let page = [PAGE, "skill.md"].map(|name| folder.join(name)).into_iter().find(|page| page.is_file());
    let page = page.ok_or("There is no SKILL.md in this folder")?;
    if std::fs::metadata(&page).is_ok_and(|about| about.len() > LARGEST_PAGE) {
        return Err("SKILL.md is too big".into());
    }
    let bytes = std::fs::read(&page).map_err(|error| format!("SKILL.md could not be read: {error}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn in_folder(folder: &Path, other: bool) -> Vec<Skill> {
    let mut found: Vec<Skill> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !skipped(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| {
            let folder = entry.path();
            let head = read(&page_in(&folder).ok()?).ok()?;
            let mark: Mark = std::fs::read(folder.join(MARK))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let origin = match (other, mark.own) {
                (true, _) => Origin::Other,
                (_, true) => Origin::Own,
                _ => Origin::Added,
            };
            let named = name_of(&entry.file_name().to_string_lossy());
            let name = if head.name.is_empty() || !other { named } else { head.name };
            let source = if other { folder.parent()?.display().to_string() } else { mark.source };
            (!name.is_empty()).then_some(Skill { name, about: head.about, folder, origin, source, from: None })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn elsewhere() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn elsewhere() -> Vec<PathBuf> {
    let homes = [".agents/skills", ".claude/skills", ".codex/skills", ".gemini/skills", ".cursor/skills"];
    dirs::home_dir().into_iter().flat_map(|home| homes.map(|part| home.join(part))).collect()
}

pub fn all() -> Vec<Skill> {
    collect(&home(), &elsewhere())
}

fn collect(home: &Path, others: &[PathBuf]) -> Vec<Skill> {
    let mut known = std::collections::HashSet::new();
    let mut found = in_folder(home, false);
    found.extend(others.iter().flat_map(|folder| in_folder(folder, true)));
    found.retain(|skill| known.insert(skill.name.clone()));
    found
}
