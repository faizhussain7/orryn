use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use crate::bench;

mod before;
mod change;
mod copy;
mod find;
mod ignored;
mod inside;
mod kept;
mod known;
mod lines;
mod names;
mod notebook;
pub(crate) mod parts;
mod pattern;
mod ways;

pub use before::{Before, Changes, named_by, reaches_beyond};
pub use change::{Change, change, preview};
pub use copy::{COPIES, Copied, Differs, bring_home, copies, copy_in, copy_named, difference, differs, forget, keep_from};
pub use find::find;
pub use inside::{Hit, Looked, search};
pub use kept::{Saved, What, comes_back, redo, save, told, told_again, undo, undone};
pub use known::unsure;
pub use lines::{Line, Mark};
pub use names::{Names, Spot, names};
pub use notebook::{Piece, is as is_notebook, neat, pieces, read as notebook};
pub use parts::Page;
pub use ways::{Ways, ways};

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

#[derive(Clone)]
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

pub(crate) struct Root {
    path: PathBuf,
    lead: &'static str,
}

impl Root {
    fn plain(path: PathBuf) -> Self {
        Self { path, lead: "" }
    }

    fn shown(&self, path: &Path) -> String {
        let inner = shown(&self.path, path);
        match (self.lead, inner.is_empty()) {
            ("", _) => inner,
            (lead, true) => lead.to_string(),
            (lead, false) => format!("{lead}/{inner}"),
        }
    }
}

fn root_of(asked: &str) -> Result<(Root, String), String> {
    let asked = asked.trim().trim_matches('"');
    Ok(match bench::inner(asked) {
        Some(inner) => (Root { path: bench::files()?, lead: bench::NAME }, inner),
        None => (Root::plain(root()?), asked.to_string()),
    })
}

fn at(asked: &str, folder: Option<bool>) -> Result<(Root, PathBuf), String> {
    let (root, asked) = root_of(asked)?;
    let path = resolve(&root, &asked, folder)?;
    Ok((root, path))
}

pub fn ends_like_a_file(text: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "txt", "md", "csv", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf", "json", "xml", "yml", "yaml", "toml", "log", "html", "htm", "zip", "png",
        "jpg", "jpeg", "gif", "mp3", "mp4", "mov", "py", "js", "ts", "rs", "java", "kt", "swift", "go", "sh",
    ];
    text.rsplit_once('.').is_some_and(|(_, ending)| ENDINGS.contains(&ending.to_lowercase().as_str()))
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

pub fn folder(asked: &str) -> Result<PathBuf, String> {
    let (_, path) = at(asked, Some(true))?;
    if path.is_dir() { Ok(path) } else { Err(format!("\"{asked}\" is not a folder")) }
}

pub fn locate(asked: &str) -> Result<PathBuf, String> {
    at(asked, Some(false)).map(|(_, path)| path)
}

fn resolve(root: &Root, asked: &str, folder: Option<bool>) -> Result<PathBuf, String> {
    let asked = asked
        .strip_prefix('~')
        .map_or(asked, |rest| rest.trim_start_matches(['/', '\\']));
    let mut path = root.path.join(asked);
    if cfg!(target_os = "android") && !path.exists() {
        let lower = asked.to_lowercase();
        if lower == "downloads" || lower.starts_with("downloads/") {
            path = root
                .path
                .join("Download")
                .join(asked[9..].trim_start_matches('/'));
        }
    }
    let path = match path.canonicalize() {
        Ok(path) => path,
        Err(_) if root.lead.is_empty() => named(&root.path, asked, folder)?,
        Err(_) => return Err(format!("There is no {}/{asked}. Call list_folder with {} to see what is there", root.lead, root.lead)),
    };
    if allowed(&root.path, &path) {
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
    let online = asked.contains('/') && crate::browse::address(asked).is_some();
    let missing = || match online {
        true => format!("\"{asked}\" is no file here. It reads like a web address, so open it with browse"),
        false => format!("\"{asked}\" was not found, or the system does not let Orryn open it"),
    };
    let name = asked.rsplit(['/', '\\']).next().unwrap_or(asked);
    if name.trim().is_empty() {
        return Err(missing());
    }
    let mut found = find(name)?;
    if let Some(folder) = folder
        && found.iter().any(|hit| hit.folder == folder)
    {
        found.retain(|hit| hit.folder == folder);
    }
    let inside = asked.rsplit(['/', '\\']).nth(1).filter(|inside| folder == Some(true) && !inside.is_empty()).map(plain);
    let fits = |hit: &Entry| {
        let whole = root.join(&hit.path);
        let parent = whole.parent().and_then(Path::file_name);
        inside.as_ref().is_none_or(|inside| parent.is_some_and(|parent| plain(&parent.to_string_lossy()) == *inside))
    };
    let exact = found.iter().find(|hit| {
        let last = hit.path.rsplit('/').next().unwrap_or(&hit.path);
        let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
        fits(hit) && [last, stem].iter().any(|last| plain(last) == plain(name))
    });
    let hit = match (exact, &found[..]) {
        (Some(hit), _) => hit,
        (None, [hit]) if fits(hit) => hit,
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

fn entry(root: &Root, item: &std::fs::DirEntry) -> Option<Entry> {
    let kind = item.file_type().ok()?;
    if private(&item.file_name().to_string_lossy()) || kind.is_symlink() {
        return None;
    }
    let meta = item.metadata().ok()?;
    Some(Entry {
        path: root.shown(&item.path()),
        folder: kind.is_dir(),
        size: meta.len(),
        changed: meta.modified().ok(),
    })
}

pub fn list(asked: &str) -> Result<(String, Vec<Entry>), String> {
    let (root, folder) = at(asked, Some(true))?;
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
    if folder == root.path && !root.lead.is_empty() {
        found.splice(0..0, bench::papers());
    }
    Ok((root.shown(&folder), found))
}

pub fn read(asked: &str, part: usize) -> Result<Page, String> {
    let Text { path, body, cut } = read_whole(asked)?;
    let (body, part, parts) = parts::chosen(&body, part, READ_CHARS)?;
    Ok(Page { path, body, part, parts, cut })
}

pub fn part_of(text: &str, part: usize) -> Result<(String, usize, usize), String> {
    parts::chosen(text, part, READ_CHARS)
}

pub fn parts_in(text: &str) -> usize {
    parts::parts(text, READ_CHARS).len()
}

pub fn read_whole(asked: &str) -> Result<Text, String> {
    let (chars, most) = (WHOLE_CHARS, WHOLE_CHARS as u64 * 4);
    if let Some(paper) = bench::paper(asked) {
        return paper.map(|(path, body)| Text { path, body, cut: false });
    }
    let (root, path) = at(asked, Some(false))?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("Could not open that file: {e}"))?;
    if !meta.is_file() {
        return Err("That is a folder. List it instead".into());
    }
    known::note(&root.shown(&path), &path);
    let written = meta.len() <= READ_CHARS as u64 && names::page(&path);
    if let Some(found) = crate::documents::text(&path, chars).filter(|_| !written) {
        let (body, cut) = found?;
        return Ok(Text {
            path: root.shown(&path),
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
        path: root.shown(&path),
        cut: body.len() < text.len() || meta.len() > most,
        body,
    })
}

fn writable(asked: &str) -> Result<(PathBuf, String), String> {
    let (root, asked) = root_of(asked)?;
    let asked = asked.replace('\\', "/");
    let (folder, name) = asked.rsplit_once('/').unwrap_or(("", &asked));
    let wanted = folder.trim_end_matches('/').rsplit('/').next();
    if !root.lead.is_empty() && !folder.split('/').any(private) {
        std::fs::create_dir_all(root.path.join(folder)).map_err(|e| format!("Could not make that folder: {e}"))?;
    }
    let folder = resolve(&root, folder, Some(true))?;
    let place = shown(&root.path, &folder);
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
            let shown = root.shown(&path);
            Ok((path, shown))
        }
    }
}

pub fn named_folder(asked: &str) -> Result<String, String> {
    let root = Root::plain(root()?);
    let shown = root.shown(&resolve(&root, asked, Some(true))?);
    if shown.is_empty() { Err("Choose a folder inside your own folder".into()) } else { Ok(shown) }
}

pub fn place(asked: &str) -> Option<String> {
    let there = at(asked, Some(false)).map(|(root, path)| root.shown(&path));
    there.or_else(|_| target(asked).map(|(shown, _)| shown)).ok()
}

pub fn target(asked: &str) -> Result<(String, bool), String> {
    writable(asked).map(|(path, shown)| (shown, path.exists()))
}

pub fn write(asked: &str, text: &str) -> Result<String, String> {
    let (path, shown) = writable(asked)?;
    std::fs::write(path, text).map_err(|e| format!("Could not save that file: {e}"))?;
    Ok(format!("Saved {shown}"))
}

pub fn code_place(asked: &str) -> Result<PathBuf, String> {
    at(asked, None).map(|(_, path)| path)
}

pub fn exact(asked: &str) -> Result<PathBuf, String> {
    let (root, asked) = root_of(asked)?;
    let asked = asked.strip_prefix('~').map_or(asked.as_str(), |rest| rest.trim_start_matches(['/', '\\'])).trim_end_matches(['/', '\\']);
    let path = root.path.join(asked);
    let above = path.parent().filter(|_| !asked.is_empty());
    let real = match (path.canonicalize(), above.map(Path::canonicalize)) {
        (Ok(path), _) => path,
        (Err(_), Some(Ok(above))) => above.join(path.file_name().unwrap_or_default()),
        _ => return Err(format!("\"{asked}\" is not there")),
    };
    if allowed(&root.path, &real) { Ok(real) } else { Err("That location is private, so Orryn does not open it".into()) }
}

pub fn spoken(path: &Path) -> String {
    match (bench::inner(&path.to_string_lossy()), root()) {
        (Some(inner), _) if inner.is_empty() => bench::NAME.into(),
        (Some(inner), _) => format!("{}/{inner}", bench::NAME),
        (None, Ok(root)) => shown(&root, path),
        (None, Err(_)) => path.display().to_string(),
    }
}

pub fn within(place: &str, path: &str) -> bool {
    if pattern::is(place) {
        return pattern::Pattern::new(place, false).anywhere().fits(path);
    }
    let (place, path) = (place.trim_end_matches('/').to_lowercase(), path.replace('\\', "/").to_lowercase());
    place.is_empty() || path.strip_prefix(&place).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn patterned(text: &str) -> bool {
    pattern::is(text)
}

pub fn picture(asked: &str) -> Result<PathBuf, String> {
    at(asked, Some(false)).map(|(_, path)| path)
}

pub fn open(asked: &str) -> Result<String, String> {
    const KINDS: &[&str] = &[
        "pdf", "txt", "md", "csv", "rtf", "doc", "docx", "odt", "pages", "xls", "xlsx", "ods",
        "numbers", "ppt", "pptx", "odp", "key", "epub", "png", "jpg", "jpeg", "gif", "webp",
        "heic", "bmp", "tif", "tiff", "mp3", "m4a", "wav", "flac", "aac", "ogg", "mp4", "mov",
        "m4v", "mkv", "avi", "webm",
    ];
    let path = outside(asked, None)?;
    let kind = path
        .extension()
        .map(|end| end.to_string_lossy().to_lowercase());
    let safe = match kind {
        Some(kind) => path.is_file() && KINDS.contains(&kind.as_str()),
        None => path.is_dir(),
    };
    if !safe {
        return Err(
            "Orryn opens documents, pictures, sound, video and folders. This is something else"
                .into(),
        );
    }
    show(&path)
}

pub fn open_folder(asked: &str) -> Result<String, String> {
    let path = outside(asked, None)?;
    let folder = if path.is_dir() { path } else { path.parent().ok_or("That file has no folder")?.to_path_buf() };
    show(&folder)
}

fn outside(asked: &str, folder: Option<bool>) -> Result<PathBuf, String> {
    let (root, path) = at(asked, folder)?;
    if cfg!(target_os = "android") && !root.lead.is_empty() {
        return Ok(home().unwrap_or_default().join(bring_home(&path)?));
    }
    Ok(path)
}

fn show(path: &Path) -> Result<String, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let place = path.to_string_lossy();
        let (shown, thing) = if path.is_dir() {
            (crate::platform::intents::open_folder(&place), "folder")
        } else {
            (crate::platform::intents::open_file(&place), "file")
        };
        if !shown {
            return Err(format!("No app on this phone can open that {thing}"));
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    open::that_detached(path).map_err(|e| format!("Could not open that file: {e}"))?;
    Ok(path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn send(asked: &str) -> Result<String, String> {
    let path = outside(asked, Some(false))?;
    if crate::platform::intents::share_file(&path.to_string_lossy()) {
        Ok("Choose where to send it".into())
    } else {
        Err("No app on this phone can send that file".into())
    }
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
