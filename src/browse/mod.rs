#[cfg(any(target_os = "macos", target_os = "windows"))]
#[path = "desk.rs"]
pub mod host;
#[cfg(target_os = "android")]
#[path = "phone.rs"]
pub mod host;

mod more;

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::screen::Screen;

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
pub mod host {
    use std::time::Duration;

    pub fn go(_: &str) -> Result<(), String> {
        Err("There is no built-in browser on this device".into())
    }

    pub fn run(_: &str, _: Duration) -> Result<String, String> {
        Err("There is no built-in browser on this device".into())
    }

    pub fn wipe() {}

    pub fn shot() -> Result<Vec<u8>, String> {
        Err("There is no built-in browser on this device".into())
    }

    pub fn download(_: &str) -> Result<String, String> {
        Err("There is no built-in browser on this device".into())
    }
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

#[derive(Debug, Clone, Default)]
pub struct View {
    pub live: bool,
    pub hidden: bool,
    pub busy: bool,
    pub url: String,
    pub title: String,
    pub doing: String,
}

static VIEW: Mutex<View> = Mutex::new(View {
    live: false,
    hidden: false,
    busy: false,
    url: String::new(),
    title: String::new(),
    doing: String::new(),
});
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

fn script(request: &Value) -> Result<Value, String> {
    let reply = host::run(&format!("({EXPLORE})({request})"), SCRIPT)?;
    let mut value: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    if let Some(inner) = value.as_str() {
        value = serde_json::from_str(inner).unwrap_or(Value::Null);
    }
    match value["error"].as_str() {
        Some(error) => Err(error.to_string()),
        None if value.is_object() => Ok(value),
        None => Err("The page did not answer".into()),
    }
}

fn state() -> Result<State, String> {
    let value = script(&json!({ "op": "state" }))?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn settle(leaving: bool, most: Duration) -> Option<State> {
    let started = Instant::now();
    let mut last = None;
    let mut calm = 0;
    let mut size = u64::MAX;
    while started.elapsed() < most {
        std::thread::sleep(PAUSE);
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
    let value = script(&limits(op, find))?;
    let screen: Screen = serde_json::from_value(value).map_err(|e| e.to_string())?;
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

pub fn site_in(prompt: &str) -> Option<String> {
    const SITES: &[&str] = &[
        "ae", "ai", "app", "au", "blog", "br", "ca", "ch", "cn", "co", "com", "de", "dev", "edu",
        "es", "eu", "fr", "gov", "in", "info", "io", "it", "jp", "kr", "me", "net", "news", "nl",
        "online", "org", "sa", "se", "sg", "shop", "site", "store", "tech", "tv", "uk", "us",
        "wiki", "xyz",
    ];
    prompt.split_whitespace().find_map(|word| {
        let url = address(word)?;
        let host = host_of(&url);
        let ending = host.rsplit('.').next().unwrap_or_default();
        let whole = word.contains("://") || word.to_lowercase().contains("www.");
        (whole || SITES.contains(&ending)).then_some(url)
    })
}

pub fn single_task(prompt: &str) -> bool {
    let steps = prompt
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.split_once(|c: char| !c.is_ascii_digit())
                .is_some_and(|(number, rest)| {
                    !number.is_empty() && (rest.starts_with('.') || rest.starts_with(')'))
                })
        })
        .count();
    let mut sites: Vec<String> = prompt
        .split_whitespace()
        .filter_map(address)
        .map(|url| host_of(&url))
        .collect();
    sites.sort();
    sites.dedup();
    steps < 2 && sites.len() < 2 && prompt.split_whitespace().count() <= 45
}

pub fn search_for(query: &str) -> String {
    format!("{SEARCH}{}", crate::web::url_encode(query.trim()))
}

pub fn searched(url: &str) -> Option<String> {
    let words = url.strip_prefix(SEARCH)?;
    Some(crate::web::url_decode(words.split('&').next()?))
}

pub fn open(url: &str, find: &str) -> Result<Screen, String> {
    if !crate::reader::is_public(url) {
        return Err("Only public web pages can be opened".into());
    }
    let _busy = Busy::new(&searched(url).map_or_else(
        || format!("Opening {}", host_of(url)),
        |words| format!("Searching for {words}"),
    ));
    let old = VIEW.lock().live;
    change(|view| {
        view.live = true;
        view.url = url.to_string();
        view.title.clear();
    });
    if old {
        let _ = script(&json!({ "op": "leave" }));
    }
    host::go(url)?;
    let state = settle(true, LOAD).ok_or("The page did not load")?;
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
    host::wipe();
}

pub fn look() -> Result<Screen, String> {
    read("look", "")
}

fn act(request: &Value, doing: &str) -> Result<Screen, String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    let _busy = Busy::new(doing);
    script(request)?;
    settle(false, SETTLE);
    look()
}

pub fn tap(item: usize) -> Result<Screen, String> {
    act(&json!({ "op": "tap", "item": item }), "Pressing")
}

pub fn type_text(item: usize, text: &str) -> Result<Screen, String> {
    act(
        &json!({ "op": "type", "item": item, "text": text }),
        "Typing",
    )
}

pub fn press(key: &str) -> Result<Screen, String> {
    act(
        &json!({ "op": key, "screens": 2 }),
        if key.starts_with("scroll") {
            "Scrolling"
        } else {
            "Pressing"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{address, host_of, named_in, search_for, searched, single_task, site_in};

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
    fn sites_in_a_message_and_searches_are_read() {
        assert_eq!(
            site_in("Open wikipedia.org and find the Eiffel Tower").as_deref(),
            Some("https://wikipedia.org")
        );
        assert_eq!(site_in("open main.rs and fix node.js"), None);
        assert_eq!(site_in("not this one.check it again"), None);
        let url = search_for("running shoes & socks");
        assert_eq!(searched(&url).as_deref(), Some("running shoes & socks"));
        assert_eq!(searched("https://wikipedia.org"), None);
    }

    #[test]
    fn a_long_list_of_tasks_does_not_open_a_site_first() {
        assert!(single_task("Open wikipedia.org and find the Eiffel Tower"));
        let list =
            "Do these:\n1. Make a page.\n2. Open wikipedia.org and read it.\n3. Open bbc.com";
        assert!(!single_task(list));
        assert!(!single_task("compare bbc.com and wikipedia.org news"));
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
