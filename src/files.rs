use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;

const SEARCH_TIME: Duration = Duration::from_secs(5);
const MAX_VISITED: usize = 250_000;
pub const MAX_FOUND: usize = 20;
pub const MAX_LISTED: usize = 60;
const READ_BYTES: u64 = 256 * 1024;
const WHOLE_CHARS: usize = 1_000_000;
const READ_CHARS: usize = if cfg!(target_os = "android") {
    8_000
} else {
    24_000
};
const PRIVATE: &[&str] = &[
    "library",
    "appdata",
    "application data",
    "$recycle.bin",
    "node_modules",
    "lost.dir",
];

#[cfg(target_os = "macos")]
const ASKED: &[&str] = &["Desktop", "Documents", "Downloads"];
#[cfg(not(target_os = "macos"))]
const ASKED: &[&str] = &[];

pub fn blocked() -> Vec<&'static str> {
    let Some(home) = home() else {
        return Vec::new();
    };
    ASKED
        .iter()
        .copied()
        .filter(|name| {
            std::fs::read_dir(home.join(name))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
        })
        .collect()
}

pub struct Entry {
    pub path: String,
    pub folder: bool,
    pub size: u64,
    pub changed: Option<SystemTime>,
}

pub struct Text {
    pub path: String,
    pub body: String,
    pub cut: bool,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn home() -> Option<PathBuf> {
    Some(PathBuf::from("/storage/emulated/0"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

fn root() -> Result<PathBuf, String> {
    home()
        .and_then(|path| path.canonicalize().ok())
        .ok_or_else(|| "Files on this device could not be opened".to_string())
}

fn private(name: &str) -> bool {
    name.starts_with('.') || PRIVATE.contains(&name.to_lowercase().as_str())
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn allowed(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|inner| {
        inner.components().all(
            |part| matches!(part, Component::Normal(name) if !private(&name.to_string_lossy())),
        )
    })
}

pub fn locate(asked: &str) -> Result<PathBuf, String> {
    resolve(&root()?, asked, Some(false))
}

fn resolve(root: &Path, asked: &str, folder: Option<bool>) -> Result<PathBuf, String> {
    let asked = asked.trim().trim_matches('"');
    let asked = asked
        .strip_prefix('~')
        .map_or(asked, |rest| rest.trim_start_matches(['/', '\\']));
    let mut path = root.join(asked);
    if cfg!(target_os = "android") && !path.exists() {
        let lower = asked.to_lowercase();
        if lower == "downloads" || lower.starts_with("downloads/") {
            path = root
                .join("Download")
                .join(asked[9..].trim_start_matches('/'));
        }
    }
    let path = match path.canonicalize() {
        Ok(path) => path,
        Err(_) => named(root, asked, folder)?,
    };
    if allowed(root, &path) {
        Ok(path)
    } else {
        Err("That location is private, so Orryn does not open it".into())
    }
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let slack = match a.len().min(b.len()) {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    };
    if a.len().abs_diff(b.len()) > slack {
        return false;
    }
    if slack == 0 {
        return a == b;
    }
    let mut before: Vec<usize> = (0..=b.len()).collect();
    for (row, left) in a.iter().enumerate() {
        let mut now = vec![row + 1];
        for (column, right) in b.iter().enumerate() {
            let swap = before[column] + usize::from(left != right);
            now.push(swap.min(before[column + 1] + 1).min(now[column] + 1));
        }
        before = now;
    }
    before[b.len()] <= slack
}

fn named(root: &Path, asked: &str, folder: Option<bool>) -> Result<PathBuf, String> {
    let missing = || format!("\"{asked}\" was not found, or the system does not let Orryn open it");
    let name = asked.rsplit(['/', '\\']).next().unwrap_or(asked);
    if name.trim().is_empty() {
        return Err(missing());
    }
    let mut found = find(name, MAX_FOUND)?;
    if let Some(folder) = folder
        && found.iter().any(|hit| hit.folder == folder)
    {
        found.retain(|hit| hit.folder == folder);
    }
    let exact = found.iter().find(|hit| {
        let last = hit.path.rsplit('/').next().unwrap_or(&hit.path);
        let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
        [last, stem].iter().any(|last| plain(last) == plain(name))
    });
    let hit = match (exact, &found[..]) {
        (Some(hit), _) | (None, [hit]) => hit,
        (None, []) => return Err(missing()),
        (None, several) => {
            let paths: Vec<&str> = several
                .iter()
                .take(6)
                .map(|hit| hit.path.as_str())
                .collect();
            return Err(format!(
                "\"{asked}\" was not found. These are close, so use one of these paths: {}",
                paths.join(", ")
            ));
        }
    };
    root.join(&hit.path).canonicalize().map_err(|_| missing())
}

fn entry(root: &Path, item: &std::fs::DirEntry) -> Option<Entry> {
    let kind = item.file_type().ok()?;
    if private(&item.file_name().to_string_lossy()) || kind.is_symlink() {
        return None;
    }
    let meta = item.metadata().ok()?;
    Some(Entry {
        path: shown(root, &item.path()),
        folder: kind.is_dir(),
        size: meta.len(),
        changed: meta.modified().ok(),
    })
}

pub fn list(asked: &str, most: usize) -> Result<(String, Vec<Entry>, usize), String> {
    let root = root()?;
    let folder = resolve(&root, asked, Some(true))?;
    let mut found: Vec<Entry> = std::fs::read_dir(&folder)
        .map_err(|e| format!("Could not open that folder: {e}"))?
        .flatten()
        .filter_map(|item| entry(&root, &item))
        .collect();
    found.sort_by(|a, b| {
        b.folder
            .cmp(&a.folder)
            .then_with(|| b.changed.cmp(&a.changed))
    });
    let total = found.len();
    found.truncate(most);
    Ok((shown(&root, &folder), found, total))
}

pub fn find(query: &str, most: usize) -> Result<Vec<Entry>, String> {
    let root = root()?;
    std::fs::read_dir(&root).map_err(|e| format!("Could not open your files: {e}"))?;
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let parts: Vec<&str> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut similar = Vec::new();
    let started = Instant::now();
    let mut folders = VecDeque::from([root.clone()]);
    let mut found = Vec::new();
    let mut visited = 0usize;
    while let Some(folder) = folders.pop_front() {
        if visited > MAX_VISITED || started.elapsed() > SEARCH_TIME {
            break;
        }
        let Ok(items) = std::fs::read_dir(&folder) else {
            continue;
        };
        for item in items.flatten() {
            visited += 1;
            let name = item.file_name().to_string_lossy().to_lowercase();
            let Ok(kind) = item.file_type() else {
                continue;
            };
            if private(&name) || kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                folders.push_back(item.path());
            }
            let fits = if words.is_empty() {
                kind.is_file()
            } else {
                words.iter().all(|word| name.contains(word))
            };
            if fits {
                found.extend(entry(&root, &item));
            } else if found.is_empty()
                && similar.len() < MAX_FOUND
                && !parts.is_empty()
                && parts.iter().all(|part| {
                    name.split(|c: char| !c.is_alphanumeric())
                        .any(|word| near(part, word))
                })
            {
                similar.extend(entry(&root, &item));
            }
        }
    }
    if found.is_empty() {
        found = similar;
    }
    found.sort_by_key(|hit| std::cmp::Reverse(hit.changed));
    found.truncate(most);
    Ok(found)
}

pub fn read(asked: &str) -> Result<Text, String> {
    read_up_to(asked, READ_CHARS, READ_BYTES)
}

pub fn read_whole(asked: &str) -> Result<Text, String> {
    read_up_to(asked, WHOLE_CHARS, WHOLE_CHARS as u64 * 4)
}

fn read_up_to(asked: &str, chars: usize, most: u64) -> Result<Text, String> {
    let root = root()?;
    let path = resolve(&root, asked, Some(false))?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("Could not open that file: {e}"))?;
    if !meta.is_file() {
        return Err("That is a folder. List it instead".into());
    }
    if let Some(found) = crate::documents::text(&path, chars) {
        let (body, cut) = found?;
        return Ok(Text {
            path: shown(&root, &path),
            cut,
            body,
        });
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(most).read_to_end(&mut bytes))
        .map_err(|e| format!("Could not read that file: {e}"))?;
    if bytes.contains(&0) {
        return Err(
            "This kind of file has no text to read. Text, PDF, Word, Excel and PowerPoint files can be read"
                .into(),
        );
    }
    let text = String::from_utf8_lossy(&bytes);
    let body: String = text.chars().take(chars).collect();
    Ok(Text {
        path: shown(&root, &path),
        cut: body.len() < text.len() || meta.len() > most,
        body,
    })
}

fn writable(asked: &str) -> Result<(PathBuf, String), String> {
    let root = root()?;
    let asked = asked.trim().trim_matches('"').replace('\\', "/");
    let (folder, name) = asked.rsplit_once('/').unwrap_or(("", &asked));
    let wanted = folder.trim_end_matches('/').rsplit('/').next();
    let folder = resolve(&root, folder, Some(true))?;
    let place = shown(&root, &folder);
    if !asked.contains(&place) && place.matches('/').count() > 1 {
        return Err(format!(
            "There is no \"{}\" folder there. Save to Documents/{name}, or use the whole path {place}/{name} if the user means that folder",
            wanted.unwrap_or_default()
        ));
    }
    let bad = |c: char| c.is_control() || ":*?\"<>|".contains(c);
    if name.is_empty() || name.contains(bad) || private(name) || !folder.is_dir() {
        return Err(format!("\"{asked}\" is not a place Orryn can save to"));
    }
    let path = folder.join(name);
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if !meta.is_file() => Err(format!("\"{asked}\" is not a file")),
        _ => {
            let shown = shown(&root, &path);
            Ok((path, shown))
        }
    }
}

pub fn target(asked: &str) -> Result<(String, bool), String> {
    writable(asked).map(|(path, shown)| (shown, path.exists()))
}

pub fn write(asked: &str, text: &str) -> Result<String, String> {
    let (path, shown) = writable(asked)?;
    std::fs::write(path, text).map_err(|e| format!("Could not save that file: {e}"))?;
    Ok(format!("Saved {shown}"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub path: String,
    pub written: String,
    pub before: Option<String>,
}

fn mark(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn older() -> PathBuf {
    crate::paths::data_dir().join("older")
}

fn keep(path: &Path, folder: &Path) -> Result<Option<String>, String> {
    const MOST: usize = 50;
    if !path.exists() {
        return Ok(None);
    }
    let failed = |e| format!("Could not keep the old version, so nothing was changed: {e}");
    std::fs::create_dir_all(folder).map_err(failed)?;
    let name = uuid::Uuid::new_v4().to_string();
    std::fs::copy(path, folder.join(&name)).map_err(failed)?;
    let mut kept: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(folder)
        .map_err(failed)?
        .flatten()
        .filter(|item| item.file_name().to_string_lossy() != name)
        .filter_map(|item| Some((item.metadata().ok()?.modified().ok()?, item.path())))
        .collect();
    kept.sort();
    let extra = (kept.len() + 1).saturating_sub(MOST);
    for (_, path) in kept.into_iter().take(extra) {
        let _ = std::fs::remove_file(path);
    }
    Ok(Some(name))
}

pub fn save(asked: &str, text: &str) -> Result<Saved, String> {
    let (path, shown) = writable(asked)?;
    let before = keep(&path, &older())?;
    std::fs::write(path, text).map_err(|e| format!("Could not save that file: {e}"))?;
    Ok(Saved {
        path: shown,
        written: mark(text.as_bytes()),
        before,
    })
}

fn put_back(path: &Path, shown: &str, written: &str, old: Option<&Path>) -> Result<String, String> {
    let now = std::fs::read(path).map_err(|_| format!("{shown} is not there any more"))?;
    if mark(&now) != written {
        return Err(format!(
            "{shown} was changed after Orryn saved it, so it was left as it is"
        ));
    }
    match old {
        Some(old) => {
            let bytes = std::fs::read(old)
                .map_err(|_| format!("The old version of {shown} is no longer kept"))?;
            std::fs::write(path, bytes).map_err(|e| format!("Could not undo that: {e}"))?;
            Ok(format!("Put the old {shown} back"))
        }
        None => {
            std::fs::remove_file(path).map_err(|e| format!("Could not undo that: {e}"))?;
            Ok(format!("Removed {shown}"))
        }
    }
}

static UNDONE: LazyLock<Mutex<HashSet<(String, String)>>> = LazyLock::new(Mutex::default);

pub fn undone(asked: &str, written: &str) -> bool {
    UNDONE.lock().contains(&(asked.to_string(), written.to_string()))
}

pub fn undo(asked: &str, written: &str, before: Option<&str>) -> Result<String, String> {
    let (path, shown) = writable(asked)?;
    let old = match before {
        Some(name) if uuid::Uuid::parse_str(name).is_ok() => Some(older().join(name)),
        Some(_) => return Err("The old version is no longer kept".into()),
        None => None,
    };
    let said = put_back(&path, &shown, written, old.as_deref())?;
    UNDONE.lock().insert((asked.to_string(), written.to_string()));
    Ok(said)
}

pub fn picture(asked: &str) -> Result<PathBuf, String> {
    resolve(&root()?, asked, Some(false))
}

pub fn open(asked: &str) -> Result<String, String> {
    const KINDS: &[&str] = &[
        "pdf", "txt", "md", "csv", "rtf", "doc", "docx", "odt", "pages", "xls", "xlsx", "ods",
        "numbers", "ppt", "pptx", "odp", "key", "epub", "png", "jpg", "jpeg", "gif", "webp",
        "heic", "bmp", "tif", "tiff", "mp3", "m4a", "wav", "flac", "aac", "ogg", "mp4", "mov",
        "m4v", "mkv", "avi", "webm",
    ];
    let path = resolve(&root()?, asked, None)?;
    let kind = path
        .extension()
        .map(|end| end.to_string_lossy().to_lowercase());
    let safe = match kind {
        Some(kind) => path.is_file() && KINDS.contains(&kind.as_str()),
        None => path.is_dir() && !cfg!(target_os = "android"),
    };
    if !safe {
        return Err(
            "Orryn opens documents, pictures, sound, video and folders. This is something else"
                .into(),
        );
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if !crate::platform::intents::open_file(&path.to_string_lossy()) {
        return Err("No app on this phone can open that file".into());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    open::that_detached(&path).map_err(|e| format!("Could not open that file: {e}"))?;
    Ok(path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned())
}

pub fn wanted(prompt: &str) -> bool {
    const THINGS: &[&str] = &[
        "file",
        "files",
        "folder",
        "folders",
        "document",
        "documents",
        "download",
        "downloads",
        "pdf",
        "pdfs",
        "desktop",
        "storage",
        "screenshot",
        "screenshots",
    ];
    const DEVICES: &[&str] = &[
        "system", "computer", "phone", "mobile", "mac", "macbook", "pc", "laptop", "device",
        "storage", "disk",
    ];
    const ACTIONS: &[&str] = &[
        "my", "find", "open", "read", "list", "show", "search", "access", "check", "look",
        "recent", "latest",
    ];
    let lower = prompt.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|word| list.contains(word));
    let teaching = words
        .windows(2)
        .any(|pair| matches!(pair, ["how", "to" | "do" | "can"]))
        || has(&[
            "code",
            "function",
            "script",
            "python",
            "rust",
            "javascript",
            "java",
        ]);
    !teaching
        && (has(THINGS) && has(ACTIONS)
            || has(DEVICES) && has(&["access", "browse", "explore", "search"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_restores_the_old_file_but_never_newer_edits() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let folder = root.join("older");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("a.txt");
        assert_eq!(keep(&path, &folder).unwrap(), None);
        std::fs::write(&path, "old").unwrap();
        let name = keep(&path, &folder).unwrap().unwrap();
        std::fs::write(&path, "new").unwrap();
        let (old, written) = (folder.join(name), mark(b"new"));
        assert!(put_back(&path, "a.txt", &mark(b"other"), Some(&old)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        put_back(&path, "a.txt", &written, Some(&old)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        put_back(&path, "a.txt", &mark(b"old"), None).unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
