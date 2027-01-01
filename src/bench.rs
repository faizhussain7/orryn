use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::crypto::VaultKey;
use crate::files::{Copied, Entry};
use crate::paths;
use crate::storage::write_atomic;

pub const NAME: &str = "@bench";
pub const NOTES: &str = "notes.md";
const RESULTS: &str = "results";
const PHONE: bool = cfg!(target_os = "android");
const NOTES_READ: usize = if PHONE { 1_200 } else { 4_000 };
const NOTES_KEPT: usize = 60_000;
const RESULTS_KEPT: usize = 80;
const SHORT: usize = 400;
const LISTED: usize = 12;
const UNUSED: Duration = Duration::from_secs(30 * 24 * 3600);
const LOOSE: Duration = Duration::from_secs(24 * 3600);
const TAKEN: u64 = 100 << 20;
const ROOM: u64 = if PHONE { 512 << 20 } else { 4 << 30 };
const AGAIN: &str = ", read_file opens it]";
pub const HAS_FILES: &str = "There are also files in @bench. list_folder shows them.";

#[derive(Clone)]
struct Place {
    chat: String,
    far: bool,
}

thread_local! {
    static HERE: RefCell<Option<Place>> = const { RefCell::new(None) };
}

pub struct Here(Option<Place>);

impl Drop for Here {
    fn drop(&mut self) {
        HERE.set(self.0.take());
    }
}

pub fn of(chat: Option<&str>, far: bool) -> Here {
    let place = chat.map(plain).filter(|chat| !chat.is_empty()).map(|chat| Place { chat, far });
    if let Some(place) = &place {
        used(&place.chat);
    }
    Here(HERE.replace(place))
}

fn here() -> Option<Place> {
    HERE.with_borrow(Clone::clone)
}

#[derive(Default, Serialize, Deserialize)]
struct Paper {
    text: String,
    own: bool,
}

fn key() -> Result<VaultKey, String> {
    if cfg!(test) { Ok(VaultKey::from_bytes([9; 32])) } else { VaultKey::load_or_create() }
}

fn plain(chat: &str) -> String {
    chat.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

fn folder(chat: &str) -> PathBuf {
    paths::bench_dir().join(plain(chat))
}

pub(crate) fn files_of(chat: &str) -> PathBuf {
    folder(chat).join("files")
}

fn papers_of(chat: &str) -> PathBuf {
    folder(chat).join("papers")
}

fn used(chat: &str) {
    let place = folder(chat);
    if place.is_dir() {
        let _ = std::fs::write(place.join("used"), b"");
    }
}

pub fn files() -> Result<PathBuf, String> {
    let place = here().ok_or("This chat has no Workbench")?;
    let path = files_of(&place.chat);
    let made = std::fs::create_dir_all(&path).and_then(|()| path.canonicalize());
    let path = made.map_err(|e| format!("The Workbench could not be opened: {e}"))?;
    used(&place.chat);
    Ok(path)
}

pub fn inner(asked: &str) -> Option<String> {
    let asked = asked.trim().trim_matches('"').replace('\\', "/");
    let clean = |rest: &str| rest.trim_start_matches('/').trim_end_matches('/').to_string();
    if let Some(rest) = asked.get(..NAME.len()).filter(|start| start.eq_ignore_ascii_case(NAME)).map(|_| &asked[NAME.len()..])
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return Some(clean(rest));
    }
    let place = here().filter(|_| Path::new(&asked).is_absolute())?;
    let own = files_of(&place.chat);
    let own = own.canonicalize().unwrap_or(own).to_string_lossy().replace('\\', "/");
    let own = own.trim_start_matches("//?/").to_string();
    asked.strip_prefix(&own).filter(|rest| rest.is_empty() || rest.starts_with('/')).map(clean)
}

pub fn shown(path: &str) -> String {
    match path.trim().strip_prefix(NAME) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("Workbench{rest}"),
        _ => path.to_string(),
    }
}

pub fn store<T: Serialize>(chat: &str, name: &str, what: &T) -> Result<(), String> {
    let papers = papers_of(chat);
    std::fs::create_dir_all(&papers).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(what).map_err(|e| e.to_string())?;
    write_atomic(&papers.join(format!("{name}.enc")), &key()?.encrypt(&bytes)?).map_err(|e| e.to_string())
}

pub fn stored<T: DeserializeOwned>(chat: &str, name: &str) -> Option<T> {
    let bytes = std::fs::read(papers_of(chat).join(format!("{name}.enc"))).ok()?;
    serde_json::from_slice(&key().ok()?.decrypt(&bytes).ok()?).ok()
}

pub fn unstore(chat: &str, name: &str) {
    let _ = std::fs::remove_file(papers_of(chat).join(format!("{name}.enc")));
}

pub fn chat() -> Result<String, String> {
    here().map(|place| place.chat).ok_or_else(|| "This chat has no Workbench".to_string())
}

fn numbers(chat: &str) -> Vec<usize> {
    let names = std::fs::read_dir(papers_of(chat)).into_iter().flatten().flatten().map(|item| item.file_name());
    let mut all: Vec<usize> =
        names.filter_map(|name| name.to_str()?.strip_prefix("result-")?.strip_suffix(".enc")?.parse().ok()).collect();
    all.sort_unstable();
    all
}

fn named(inner: &str) -> Option<String> {
    if inner.eq_ignore_ascii_case(NOTES) {
        return Some("notes".into());
    }
    let number = inner.strip_prefix(RESULTS)?.strip_prefix('/')?.trim_end_matches(".txt");
    number.parse::<usize>().ok().map(|number| format!("result-{number}"))
}

fn paper_at(asked: &str) -> Option<(String, String, Place)> {
    let inner = inner(asked)?;
    Some((format!("{NAME}/{inner}"), named(&inner)?, here()?))
}

pub fn paper(asked: &str) -> Option<Result<(String, String), String>> {
    let (path, name, place) = paper_at(asked)?;
    let found: Option<Paper> = stored(&place.chat, &name);
    Some(match found {
        Some(paper) => Ok((path, paper.text)),
        None if name == "notes" => Err(format!("There are no notes yet. Make them with write_file and {path}")),
        None => Err(format!("{path} is no longer kept")),
    })
}

pub fn write(asked: &str, text: &str) -> Option<Result<String, String>> {
    let (path, name, place) = paper_at(asked)?;
    if name != "notes" {
        return Some(Err(format!("{path} is kept by Orryn and cannot be changed. Save to another name")));
    }
    let text: String = text.chars().take(NOTES_KEPT).collect();
    if text.trim().is_empty() {
        unstore(&place.chat, &name);
        return Some(Ok(path));
    }
    let own = !place.far || stored::<Paper>(&place.chat, &name).is_some_and(|before| before.own);
    Some(store(&place.chat, &name, &Paper { text, own }).map(|()| path))
}

pub fn private(asked: &str) -> bool {
    match paper_at(asked) {
        Some((_, name, place)) => stored::<Paper>(&place.chat, &name).is_some_and(|paper| paper.own),
        None => true,
    }
}

fn shelve(text: &str) -> Option<String> {
    static ONE: Mutex<()> = Mutex::new(());
    let place = here()?;
    let _one = ONE.lock();
    let known = numbers(&place.chat);
    let number = known.last().map_or(1, |last| last + 1);
    store(&place.chat, &format!("result-{number}"), &Paper { text: text.into(), own: !place.far }).ok()?;
    for old in known.iter().rev().skip(RESULTS_KEPT - 1) {
        unstore(&place.chat, &format!("result-{old}"));
    }
    Some(format!("{NAME}/{RESULTS}/{number}"))
}

pub fn shortened(text: &str, most: usize) -> String {
    if text.chars().count() <= most || text.ends_with(AGAIN) && text.chars().count() <= SHORT.max(most) + 80 {
        return text.to_string();
    }
    let start: String = text.chars().take(most).collect();
    let known = kept_at(text).map(str::to_string);
    match known.or_else(|| shelve(text)) {
        Some(path) => format!("{start}\n[the rest is in {path}{AGAIN}"),
        None => format!("{start}\n[the rest was left out]"),
    }
}

pub fn older(text: &str, keep: bool) -> String {
    let from_file = text.starts_with("File \"");
    if keep && !from_file {
        return shortened(text, SHORT);
    }
    if text.chars().count() <= SHORT {
        return text.to_string();
    }
    let start: String = text.chars().take(SHORT).collect();
    format!("{start}\n[{}]", if from_file { "read_file opens the rest again" } else { "the rest was left out" })
}

fn spots(command: &str) -> Vec<usize> {
    let starts = |before: &str| before.chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || "/\\._-@".contains(c)));
    let ends = |after: &str| after.chars().next().is_none_or(|c| c.is_whitespace() || "/\\'\";|&<>()".contains(c));
    let all = command.match_indices(NAME).map(|(at, _)| at);
    all.filter(|at| starts(&command[..*at]) && ends(&command[at + NAME.len()..])).collect()
}

fn whole(path: &Path) -> String {
    let path = path.to_string_lossy();
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_string()
}

pub fn held(command: &str) -> Option<PathBuf> {
    if spots(command).is_empty() { files_of(&here()?.chat).canonicalize().ok() } else { files().ok() }
}

pub fn placed(command: &str) -> Result<String, String> {
    let spots = spots(command);
    if spots.is_empty() {
        return Ok(command.to_string());
    }
    let own = whole(&files()?);
    let safe = own.replace('\'', if cfg!(target_os = "windows") { "''" } else { r"'\''" });
    let (mut out, mut quote, mut last) = (String::new(), None, 0);
    for at in spots {
        for c in command[last..at].chars() {
            quote = match quote {
                None if c == '\'' || c == '"' => Some(c),
                Some(open) if open == c => None,
                other => other,
            };
        }
        out.push_str(&command[last..at]);
        last = at + NAME.len();
        match quote {
            Some('"') => out.push_str(&own),
            Some(_) => out.push_str(&safe),
            None if cfg!(target_os = "windows") => {
                let rest = &command[last..];
                let end = rest.find(|c: char| c.is_whitespace() || "'\";|&<>()".contains(c)).unwrap_or(rest.len());
                out.push_str(&format!("'{safe}{}'", &rest[..end]));
                last += end;
            }
            None => out.push_str(&format!("'{safe}'")),
        }
    }
    out.push_str(&command[last..]);
    Ok(out)
}

pub fn brief(text: &str) -> String {
    match here().and_then(|place| files_of(&place.chat).canonicalize().ok()) {
        Some(own) => text.replace(&whole(&own), NAME),
        None => text.to_string(),
    }
}

pub fn kept_at(text: &str) -> Option<&str> {
    let (_, path) = text.strip_suffix(AGAIN)?.rsplit_once("[the rest is in ")?;
    path.starts_with(NAME).then_some(path)
}

pub fn papers() -> Vec<Entry> {
    let Some(place) = here() else {
        return Vec::new();
    };
    let entry = |name: String, file: String| {
        let meta = std::fs::metadata(papers_of(&place.chat).join(file)).ok()?;
        Some(Entry { path: format!("{NAME}/{name}"), folder: false, size: meta.len(), changed: meta.modified().ok() })
    };
    let results = numbers(&place.chat).into_iter().rev().take(LISTED).filter_map(|number| entry(format!("{RESULTS}/{number}"), format!("result-{number}.enc")));
    entry(NOTES.into(), "notes.enc".into()).into_iter().chain(results).collect()
}

fn top(chat: &str) -> Vec<(String, bool, u64)> {
    let items = std::fs::read_dir(files_of(chat)).into_iter().flatten().flatten();
    let mut all: Vec<(String, bool, u64)> = items
        .filter_map(|item| {
            let name = item.file_name().to_string_lossy().into_owned();
            let kind = item.file_type().ok().filter(|kind| !kind.is_symlink())?;
            let copies = kind.is_dir() && name == crate::files::COPIES;
            (!name.starts_with('.') && !copies).then(|| (name, kind.is_dir(), size(&item.path())))
        })
        .collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    all
}

#[derive(Default)]
pub struct Told {
    pub notes: Option<(String, bool)>,
    pub files: String,
}

pub fn told(chat: &str) -> Told {
    let paper: Option<Paper> = stored(chat, "notes");
    let copies = crate::files::copies(chat);
    let mut names: Vec<String> = top(chat).into_iter().map(|(name, folder, _)| if folder { format!("{name}/") } else { name }).collect();
    names.extend(copies.iter().map(|copy| format!("{} (a copy of {})", copy.place(), copy.from)));
    let left = names.len().saturating_sub(LISTED);
    names.truncate(LISTED);
    let notes = paper.map(|paper| {
        let mut text: String = paper.text.trim().chars().take(NOTES_READ).collect();
        if text.len() < paper.text.trim().len() {
            text.push_str("\n[the rest is in the file]");
        }
        (format!("Your notes in this chat ({NAME}/{NOTES}):\n{text}"), paper.own)
    });
    let more = if left > 0 { format!(" and {left} more") } else { String::new() };
    let real = if copies.is_empty() { "" } else { " A copy is only for what the user wants tried out. When they name the real folder, work in the real one." };
    let files = if names.is_empty() { String::new() } else { format!("In {NAME} now: {}{more}.{real}", names.join(", ")) };
    Told { notes, files }
}

fn size(path: &Path) -> u64 {
    let mut waiting = vec![path.to_path_buf()];
    let mut held = 0;
    while let Some(path) = waiting.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            waiting.extend(std::fs::read_dir(&path).into_iter().flatten().flatten().map(|item| item.path()));
        } else {
            held += meta.len();
        }
    }
    held
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shelf {
    pub notes: String,
    pub files: Vec<(String, bool, u64)>,
    pub copies: Vec<Copied>,
    pub results: usize,
    pub size: u64,
}

impl Shelf {
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.files.is_empty() && self.copies.is_empty()
    }

    pub fn count(&self) -> usize {
        self.files.len() + self.copies.len() + usize::from(!self.notes.is_empty())
    }
}

pub fn look(chat: &str) -> Shelf {
    Shelf {
        notes: stored::<Paper>(chat, "notes").map(|paper| paper.text).unwrap_or_default(),
        files: top(chat),
        copies: crate::files::copies(chat),
        results: numbers(chat).len(),
        size: size(&folder(chat)),
    }
}

pub fn take_out(chat: &str, name: &str) -> Result<String, String> {
    let inside = files_of(chat).join(name);
    let known = Path::new(name).components().count() == 1 && std::fs::symlink_metadata(&inside).is_ok_and(|meta| !meta.is_symlink());
    if !known {
        return Err("That is no longer in the Workbench".into());
    }
    crate::files::bring_home(&inside)
}

pub fn drop_file(chat: &str, name: &str) {
    if Path::new(name).components().count() == 1 && !name.starts_with('.') {
        let path = files_of(chat).join(name);
        let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    }
}

pub fn clear(chat: &str) {
    if !plain(chat).is_empty() {
        let _ = std::fs::remove_dir_all(folder(chat));
    }
}

pub fn branch(from: &str, to: &str) {
    if plain(from).is_empty() || plain(to).is_empty() {
        return;
    }
    let papers = |name: &str| !name.starts_with("copy-");
    let files = |name: &str| name != crate::files::COPIES;
    let small = top(from).iter().map(|(.., size)| size).sum::<u64>() <= TAKEN;
    let _ = carry(&papers_of(from), &papers_of(to), &papers);
    if small {
        let _ = carry(&files_of(from), &files_of(to), &files);
    }
}

fn carry(from: &Path, to: &Path, wanted: &dyn Fn(&str) -> bool) -> std::io::Result<()> {
    for item in std::fs::read_dir(from)?.flatten() {
        let (kind, name) = (item.file_type()?, item.file_name());
        if kind.is_symlink() || !wanted(&name.to_string_lossy()) {
            continue;
        }
        std::fs::create_dir_all(to)?;
        if kind.is_dir() {
            carry(&item.path(), &to.join(&name), &|_| true)?;
        } else {
            std::fs::copy(item.path(), to.join(&name))?;
        }
    }
    Ok(())
}

pub fn all_of_them() -> u64 {
    size(&paths::bench_dir())
}

pub fn tidy(chats: &HashSet<String>, everything: bool) {
    let chats: HashSet<String> = chats.iter().map(|chat| plain(chat)).collect();
    let since = |path: &Path| {
        let when = std::fs::metadata(path.join("used")).or_else(|_| std::fs::metadata(path)).and_then(|meta| meta.modified());
        when.ok().and_then(|when| SystemTime::now().duration_since(when).ok()).unwrap_or_default()
    };
    let mut left = Vec::new();
    for item in std::fs::read_dir(paths::bench_dir()).into_iter().flatten().flatten() {
        let (path, name) = (item.path(), item.file_name().to_string_lossy().into_owned());
        let age = since(&path);
        if everything || !chats.contains(&name) && age > LOOSE {
            let _ = std::fs::remove_dir_all(&path);
        } else if age > UNUSED {
            let _ = std::fs::remove_dir_all(path.join("files"));
        } else {
            left.push((age, size(&path), path));
        }
    }
    left.sort_by_key(|(age, ..)| *age);
    let mut held = 0;
    for (at, (_, size, path)) in left.into_iter().enumerate() {
        held += size;
        if at > 0 && held > ROOM {
            let _ = std::fs::remove_dir_all(path.join("files"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    #[test]
    fn a_chat_has_its_own_bench_and_others_do_not_see_it() {
        let (one, two) = (chat(), chat());
        {
            let _here = of(Some(&one), true);
            assert_eq!(inner("@bench/a/b.txt").as_deref(), Some("a/b.txt"));
            assert_eq!((inner("@Bench").as_deref(), inner("@benchmark/x"), inner("Documents/@bench")), (Some(""), None, None));
            crate::files::save("@bench/drafts/a.txt", "hello").unwrap();
            assert_eq!(crate::files::read_whole("@bench/drafts/a.txt").unwrap().body, "hello");
            let whole = files().unwrap().join("drafts/a.txt");
            assert_eq!(inner(&whole.to_string_lossy()).as_deref(), Some("drafts/a.txt"));
            for bad in ["@bench/../../x.txt", "@bench/.hidden/x.txt", "@bench/../papers/x"] {
                assert!(crate::files::save(bad, "x").is_err(), "{bad}");
            }
            let _other = of(Some(&two), true);
            assert!(crate::files::read_whole("@bench/drafts/a.txt").is_err());
        }
        assert!(crate::files::read_whole("@bench/drafts/a.txt").is_err());
        assert_eq!(look(&one).files, [("drafts".to_string(), true, 5)]);
        clear(&one);
        assert!(look(&one).is_empty());
        clear(&two);
    }

    #[test]
    fn notes_are_encrypted_and_come_back() {
        let one = chat();
        let _here = of(Some(&one), true);
        assert!(paper("@bench/notes.md").unwrap().is_err() && told(&one).notes.is_none());
        crate::files::save("@bench/notes.md", "Found: the lease ends in May").unwrap();
        let changed = crate::files::change("@bench/notes.md", "May", "June", false).unwrap();
        crate::files::save(&changed.path, &changed.text).unwrap();
        let (text, own) = told(&one).notes.unwrap();
        assert!(text.contains("ends in June") && !own);
        for item in std::fs::read_dir(papers_of(&one)).unwrap().flatten() {
            let bytes = std::fs::read(item.path()).unwrap();
            assert!(!bytes.windows(5).any(|part| part == b"lease"));
        }
        clear(&one);
    }

    #[test]
    fn a_long_result_is_shortened_but_nothing_is_lost() {
        let one = chat();
        let _here = of(Some(&one), false);
        let text: String = (0..300).map(|n| format!("row {n}\n")).collect();
        let short = older(&text, true);
        assert!(short.len() < 520 && short.starts_with("row 0"), "{short}");
        assert_eq!(older(&short, true), short);
        assert!(older(&text, false).ends_with("[the rest was left out]"));
        assert!(older(&format!("File \"a.txt\"\n{text}"), true).ends_with("[read_file opens the rest again]"));
        assert_eq!(numbers(&one).len(), 1);
        let path = kept_at(&short).unwrap().to_string();
        assert_eq!(crate::files::read_whole(&path).unwrap().body, text);
        assert!(crate::files::search("row 299", &path).unwrap().total == 1 && private(&path));
        assert!(crate::files::save(&path, "x").is_err());
        let first = shortened(&text, 1_000);
        assert_eq!(kept_at(&older(&first, true)), kept_at(&first));
        assert_eq!(numbers(&one).len(), 2);
        for _ in 0..RESULTS_KEPT {
            older(&text, true);
        }
        assert_eq!(numbers(&one).len(), RESULTS_KEPT);
        clear(&one);
        let _none = of(None, false);
        assert!(older(&text, true).ends_with("[the rest was left out]"));
    }

    #[test]
    fn a_command_can_name_the_bench() {
        let one = chat();
        let _here = of(Some(&one), true);
        assert_eq!(placed("npm i a@bench x/@bench @benches").unwrap(), "npm i a@bench x/@bench @benches");
        assert!(!files_of(&one).exists());
        let own = whole(&files().unwrap());
        assert_eq!(placed("cat \"@bench/a b.txt\"").unwrap(), format!("cat \"{own}/a b.txt\""));
        if !cfg!(target_os = "windows") {
            assert_eq!(placed("ls @bench/*.txt; ls @bench").unwrap(), format!("ls '{own}'/*.txt; ls '{own}'"));
        }
        assert_eq!(brief(&format!("in {own}/a.txt")), "in @bench/a.txt");
        clear(&one);
    }

    #[test]
    fn what_was_seen_only_here_stays_marked() {
        let one = chat();
        {
            let _here = of(Some(&one), false);
            crate::files::save("@bench/notes.md", "private").unwrap();
        }
        let _here = of(Some(&one), true);
        assert!(private("@bench/notes.md") && told(&one).notes.unwrap().1);
        crate::files::save("@bench/notes.md", "private and more").unwrap();
        assert!(private("@bench/notes.md"));
        clear(&one);
    }
}
