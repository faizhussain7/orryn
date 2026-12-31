#[cfg(any(target_os = "macos", target_os = "windows"))]
#[path = "desk.rs"]
pub mod host;
#[cfg(target_os = "android")]
#[path = "phone.rs"]
pub mod host;

pub mod asked;
mod hand;
mod marks;
mod more;
mod paper;
mod parts;
mod tabs;

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::screen::Screen;
use crate::web::{Search, Since};

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
pub mod host {
    use std::time::Duration;

    use super::Touch;

    const NONE: &str = "There is no built-in browser on this device";

    pub fn go(_: &str) -> Result<(), String> {
        Err(NONE.into())
    }

    pub fn run(_: &str, _: Duration) -> Result<String, String> {
        Err(NONE.into())
    }

    pub fn ask(_: u64, _: &serde_json::Value, _: Duration) -> Result<String, String> {
        Err(NONE.into())
    }

    pub fn ask_parts(_: &serde_json::Value) -> Vec<(u64, String)> {
        Vec::new()
    }

    pub fn touch(_: &Touch) -> bool {
        false
    }

    pub fn tab(_: u64) {}

    pub fn drop_tab(_: u64) {}

    pub fn paper() -> Option<String> {
        None
    }

    pub fn wipe() {}

    pub fn shot() -> Result<Vec<u8>, String> {
        Err(NONE.into())
    }

    pub fn download(_: &str) -> Result<String, String> {
        Err(NONE.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Click(hand::Spot),
    Move(hand::Spot),
    Drag(hand::Spot, hand::Spot),
    Enter,
}

pub const READY: bool = cfg!(any(
    target_os = "android",
    target_os = "macos",
    target_os = "windows"
));
pub const ID: &str = "web";
const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));
const EXPLORE: &str = include_str!("explore.js");
const LOAD: Duration = Duration::from_secs(if PHONE { 20 } else { 15 });
const SETTLE: Duration = Duration::from_secs(if PHONE { 8 } else { 6 });
const SCRIPT: Duration = Duration::from_secs(4);
const SEARCH: &str = "https://duckduckgo.com/?q=";
const PAUSE: Duration = Duration::from_millis(250);
const QUICK: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Default)]
pub struct View {
    pub live: bool,
    pub shown: Option<bool>,
    pub busy: bool,
    pub url: String,
    pub title: String,
    pub doing: String,
}

static VIEW: Mutex<View> = Mutex::new(View {
    live: false,
    shown: None,
    busy: false,
    url: String::new(),
    title: String::new(),
    doing: String::new(),
});
static PAPER: Mutex<Option<String>> = Mutex::new(None);
static WAKE: Mutex<Option<crate::agent::Wake>> = Mutex::new(None);

pub fn view() -> View {
    VIEW.lock().clone()
}

pub fn change(change: impl FnOnce(&mut View)) {
    change(&mut VIEW.lock());
    wake();
}

pub fn listen(wake: crate::agent::Wake) {
    *WAKE.lock() = Some(wake);
}

pub fn wake() {
    let wake = WAKE.lock().clone();
    if let Some(wake) = wake {
        wake();
    }
}

#[derive(Deserialize)]
struct State {
    url: String,
    title: String,
    ready: String,
    left: bool,
    size: u64,
}

pub fn page_script(request: &Value) -> String {
    format!("({EXPLORE})({request})")
}

fn parsed(reply: &str) -> Result<Value, String> {
    let mut value: Value = serde_json::from_str(reply).unwrap_or(Value::Null);
    if let Some(inner) = value.as_str() {
        value = serde_json::from_str(inner).unwrap_or(Value::Null);
    }
    match value["error"].as_str() {
        Some(error) => Err(error.to_string()),
        None if value.is_object() => Ok(value),
        None => Err("The page did not answer".into()),
    }
}

fn ask(part: u64, request: &Value) -> Result<Value, String> {
    parsed(&host::ask(part, request, SCRIPT)?)
}

fn script(request: &Value) -> Result<Value, String> {
    ask(0, request)
}

fn state() -> Result<State, String> {
    let value = script(&json!({ "op": "state" }))?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > most {
        format!("{}…", line.chars().take(most).collect::<String>())
    } else {
        line
    }
}

fn settle(leaving: bool, most: Duration) -> Option<State> {
    let started = Instant::now();
    let mut last = None;
    let mut calm = 0;
    let mut size = u64::MAX;
    while started.elapsed() < most {
        std::thread::sleep(PAUSE);
        if let Some(url) = host::paper() {
            *PAPER.lock() = Some(url);
            break;
        }
        let Ok(now) = state() else {
            calm = 0;
            continue;
        };
        let usable = now.ready == "complete"
            || now.ready == "interactive" && started.elapsed() > Duration::from_secs(3);
        let moved = now.url.starts_with("http") && !(leaving && now.left);
        calm = if usable && moved && now.size == size {
            calm + 1
        } else {
            0
        };
        size = now.size;
        change(|view| {
            view.url.clone_from(&now.url);
            view.title.clone_from(&now.title);
        });
        last = Some(now);
        if calm >= 2 {
            break;
        }
    }
    last
}

fn limits(op: &str, find: &str) -> Value {
    json!({
        "op": op,
        "find": find,
        "most": if PHONE { 40 } else { 70 },
        "chars": if PHONE { 2200 } else { 6000 },
        "longest": if PHONE { 260 } else { 600 },
        "screens": 2,
    })
}

fn read(op: &str, find: &str) -> Result<Screen, String> {
    let paper = PAPER.lock().take();
    let screen = match paper {
        Some(url) => paper::read(&url, find)?,
        None => parts::read(op, find)?,
    };
    change(|view| {
        view.url.clone_from(&screen.url);
        view.title.clone_from(&screen.title);
    });
    Ok(screen)
}

struct Busy;

impl Busy {
    fn new(doing: &str) -> Self {
        change(|view| {
            view.busy = true;
            view.doing = doing.to_string();
        });
        Self
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        change(|view| {
            view.busy = false;
            view.doing.clear();
        });
    }
}

pub fn address(text: &str) -> Option<String> {
    let text = text
        .trim()
        .trim_matches(|c: char| "()<>[]\"'`".contains(c))
        .trim_end_matches(['.', ',', '!', '?', ';']);
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let url = if lower.starts_with("https://") || lower.starts_with("http://") {
        text.to_string()
    } else if lower.contains("://") || text.contains('@') {
        return None;
    } else {
        let host = lower.split(['/', '?', '#', ':']).next().unwrap_or_default();
        let ending = host.rsplit('.').next().unwrap_or_default();
        let site = host.contains('.')
            && ending.len() >= 2
            && ending.chars().all(|c| c.is_ascii_alphabetic())
            && !host.split('.').any(str::is_empty);
        if !site {
            return None;
        }
        format!("https://{text}")
    };
    crate::reader::is_public(&url).then_some(url)
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

pub fn named_in(prompt: &str, url: &str) -> bool {
    let host = host_of(url);
    let parts: Vec<&str> = host.split('.').collect();
    let two =
        parts.len() >= 3 && parts[parts.len() - 1].len() == 2 && parts[parts.len() - 2].len() <= 3;
    let Some(site) = parts
        .len()
        .checked_sub(if two { 3 } else { 2 })
        .map(|at| parts[at])
    else {
        return false;
    };
    site.len() >= 2
        && prompt
            .to_lowercase()
            .split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .any(|word| word == site)
}

pub fn search_for(search: &Search) -> String {
    let date = search.since.letter().map(|letter| format!("&df={letter}")).unwrap_or_default();
    format!("{SEARCH}{}{date}", crate::web::url_encode(search.words.trim()))
}

pub fn searched(url: &str) -> Option<Search> {
    let mut asked = url.strip_prefix(SEARCH)?.split('&');
    let words = crate::web::url_decode(asked.next()?);
    let since = asked.find_map(|part| part.strip_prefix("df=")).map(Since::named).unwrap_or_default();
    Some(Search { words, since })
}

pub fn open(url: &str, find: &str) -> Result<Screen, String> {
    if !crate::reader::is_public(url) {
        return Err("Only public web pages can be opened".into());
    }
    let _busy = Busy::new(&searched(url).map_or_else(
        || format!("Opening {}", host_of(url)),
        |search| format!("Searching for {}", search.words),
    ));
    if VIEW.lock().live {
        let _ = script(&json!({ "op": "leave" }));
    } else {
        tabs::forget();
    }
    load(url, find)
}

fn open_fresh(url: &str, find: &str) -> Result<Screen, String> {
    let _busy = Busy::new(&format!("Opening {}", host_of(url)));
    load(url, find)
}

fn load(url: &str, find: &str) -> Result<Screen, String> {
    change(|view| {
        view.live = true;
        view.url = url.to_string();
        view.title.clear();
    });
    asked::forget();
    hand::forget();
    host::go(url)?;
    let state = settle(true, LOAD);
    if PAPER.lock().is_some() {
        return read("open", find);
    }
    let state = state.ok_or("The page did not load")?;
    let same = state.url.split('#').next() == url.split('#').next();
    if !state.url.starts_with("http") || state.left && !same {
        return Err("The page did not load".into());
    }
    read("open", find)
}

pub use more::{ACTIONS, Request, asks_first, reads_only, run as extra, take_shot};
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use more::{downloaded, downloading};

pub fn wipe() {
    tabs::rest();
    host::wipe();
}

pub fn look() -> Result<Screen, String> {
    read("look", "")
}

fn act(doing: &str, most: Duration, work: impl FnOnce() -> Result<(), String>) -> Result<Screen, String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    let _busy = Busy::new(doing);
    work()?;
    if most.is_zero() {
        std::thread::sleep(QUICK);
    } else {
        settle(false, most);
    }
    look()
}

pub fn tap(item: usize) -> Result<Screen, String> {
    let mark = marks::find(item)?;
    act("Pressing", SETTLE, || hand::press(&mark))
}

pub fn tap_at(x: u16, y: u16) -> Result<Screen, String> {
    act("Pressing", SETTLE, || hand::press_at(x, y))
}

pub fn type_text(item: usize, text: &str, more: bool) -> Result<Screen, String> {
    let mark = marks::find(item)?;
    act("Typing", if more { Duration::ZERO } else { SETTLE }, || hand::write(&mark, text))
}

pub fn drag(from: usize, to: usize) -> Result<Screen, String> {
    let (from, to) = (marks::find(from)?, marks::find(to)?);
    act("Dragging", SETTLE, || hand::drag(&from, &to))
}

pub fn press(key: &str) -> Result<Screen, String> {
    if key == "enter" {
        return act("Pressing", SETTLE, hand::enter);
    }
    let doing = if key.starts_with("scroll") { "Scrolling" } else { "Pressing" };
    act(doing, SETTLE, || script(&json!({ "op": key, "screens": 2 })).map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::{Search, Since, address, host_of, named_in, search_for, searched};

    #[test]
    fn addresses_are_told_from_words() {
        assert_eq!(
            address("youtube.com").as_deref(),
            Some("https://youtube.com")
        );
        assert_eq!(
            address("https://a.example/x?y=1").as_deref(),
            Some("https://a.example/x?y=1")
        );
        assert_eq!(address("best phones 2026"), None);
        assert_eq!(address("node"), None);
        assert_eq!(address("3.5"), None);
        assert_eq!(address("me@mail.com"), None);
        assert_eq!(address("http://192.168.1.1/admin"), None);
        assert_eq!(address("localhost:3000"), None);
        assert_eq!(address("file:///etc/passwd"), None);
    }

    #[test]
    fn searches_are_read_back() {
        for since in [Since::Any, Since::Week] {
            let search = Search { words: "running shoes & socks".into(), since };
            assert_eq!(searched(&search_for(&search)), Some(search));
        }
        assert_eq!(searched("https://wikipedia.org"), None);
    }

    #[test]
    fn a_site_the_user_named_is_known() {
        assert_eq!(host_of("https://www.Amazon.in/s?k=x"), "amazon.in");
        assert!(named_in(
            "find shoes on amazon",
            "https://www.amazon.in/s?k=shoes"
        ));
        assert!(named_in("open bbc news", "https://www.bbc.co.uk/news"));
        assert!(!named_in(
            "find shoes on amazon",
            "https://amazon.evil.com/x"
        ));
        assert!(!named_in("find shoes", "https://shop.example/x"));
    }
}
