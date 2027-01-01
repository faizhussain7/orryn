#[cfg(any(target_os = "macos", target_os = "windows"))]
#[path = "desk.rs"]
pub mod host;
#[cfg(target_os = "android")]
#[path = "phone.rs"]
pub mod host;

pub mod asked;
mod collect;
mod fill;
mod hand;
mod marks;
mod more;
mod offered;
mod paper;
mod parts;
mod tabs;
pub mod control;

use std::sync::atomic::{AtomicUsize, Ordering};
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
const EXPLORE: &str = concat!(
    "(request => {\n",
    include_str!("page/watch.js"),
    "  const kept = window.__orryn;\n",
    include_str!("page/read.js"),
    include_str!("page/sections.js"),
    include_str!("page/reach.js"),
    include_str!("page/jobs.js"),
    include_str!("page/acts.js"),
    "})"
);
pub const GUARD: &str = concat!(include_str!("page/guard.js"), include_str!("page/watch.js"));
const LOAD: Duration = Duration::from_secs(if PHONE { 20 } else { 15 });
const SETTLE: Duration = Duration::from_secs(if PHONE { 8 } else { 6 });
const SCRIPT: Duration = Duration::from_secs(4);
const SEARCH: &str = "https://duckduckgo.com/?q=";
const PAUSE: Duration = Duration::from_millis(90);
const CALM: u64 = 300;
const CALM_AT_FIRST: u64 = 380;
const CALM_WHILE_THIN: u64 = 1_500;
const STEADY: usize = 12;
const QUICK: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    pub live: bool,
    pub held: bool,
    pub yours: bool,
    pub tabs: Vec<String>,
    pub tab: usize,
    pub shown: Option<bool>,
    pub busy: bool,
    pub url: String,
    pub title: String,
    pub doing: String,
}

static VIEW: Mutex<View> = Mutex::new(View {
    live: false,
    held: false,
    yours: false,
    tabs: Vec::new(),
    tab: 0,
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
    #[serde(default)]
    thin: bool,
    #[serde(default)]
    busy: u32,
    #[serde(default = "long_ago")]
    quiet: u64,
    #[serde(default)]
    going: bool,
    #[serde(default)]
    user: Option<u64>,
}

fn long_ago() -> u64 {
    u64::MAX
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

#[derive(Default)]
struct Calm {
    size: Option<u64>,
    steady: usize,
}

impl Calm {
    fn reached(&mut self, now: &State, leaving: bool, waited: Duration, most: Duration) -> bool {
        let usable = now.ready == "complete" || now.ready == "interactive" && waited > Duration::from_secs(3);
        let here = now.url.starts_with("http") && !(leaving && now.left) && !now.going;
        if !usable || !here {
            *self = Self::default();
            return false;
        }
        self.steady = if self.size == Some(now.size) { self.steady + 1 } else { 0 };
        self.size = Some(now.size);
        let need = match leaving {
            true if now.thin => CALM_WHILE_THIN,
            true => CALM_AT_FIRST,
            false => CALM,
        };
        let quiet = self.steady > 0 && now.busy == 0 && now.quiet >= need;
        quiet || self.steady >= STEADY || now.busy == 0 && waited > most / 3
    }
}

fn settle(leaving: bool, most: Duration) -> Option<State> {
    let started = Instant::now();
    let mut last = None;
    let mut calm = Calm::default();
    let mut going = false;
    while started.elapsed() < if going { LOAD } else { most } {
        std::thread::sleep(PAUSE);
        if let Some(url) = host::paper() {
            *PAPER.lock() = Some(url);
            break;
        }
        let Ok(now) = state() else {
            calm = Calm::default();
            continue;
        };
        going = now.going;
        change(|view| {
            view.url.clone_from(&now.url);
            view.title.clone_from(&now.title);
        });
        let over = calm.reached(&now, leaving, started.elapsed(), most) || more::file_came();
        last = Some(now);
        if over {
            break;
        }
    }
    last
}

static ROOM: AtomicUsize = AtomicUsize::new(0);

pub fn room(letters: usize) {
    ROOM.store(letters, Ordering::Relaxed);
}

fn letters() -> usize {
    let (least, usual, most) = if PHONE { (2_200, 2_200, 8_000) } else { (4_000, 6_000, 20_000) };
    match ROOM.load(Ordering::Relaxed) {
        0 => usual,
        room => (room / 5).clamp(least, most),
    }
}

fn limits(op: &str, find: &str) -> Value {
    json!({
        "op": op,
        "find": find,
        "most": (letters() / 50).max(40),
        "chars": letters(),
        "longest": if PHONE { 260 } else { 600 },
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

struct Busy {
    named: bool,
}

impl Busy {
    fn new(doing: &str) -> Self {
        let named = VIEW.lock().doing.is_empty();
        change(|view| {
            view.busy = true;
            if named {
                view.doing = doing.to_string();
            }
        });
        Self { named }
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        change(|view| {
            view.busy = false;
            if self.named {
                view.doing.clear();
            }
        });
    }
}

pub fn say(doing: &str) {
    change(|view| view.doing = doing.to_string());
}

pub fn turn(at: usize) {
    std::thread::spawn(move || tabs::turn(at));
}

pub fn drop_tab(at: usize) {
    std::thread::spawn(move || tabs::leave(at));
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

pub fn site_named(text: &str) -> Option<&str> {
    let uncased = |letter: char| letter.is_alphabetic() && !letter.is_lowercase() && !letter.is_uppercase();
    let text = text.trim_matches(|letter: char| !letter.is_alphanumeric() || uncased(letter));
    let host = text.split(['/', '?', '#', ':']).next()?;
    let ending = host.rsplit('.').next()?;
    let written = !text.contains("://") && !ending.contains(char::is_uppercase) && !crate::files::ends_like_a_file(host);
    (written && address(text).is_some()).then_some(text)
}

pub fn sites_named(text: &str) -> Option<String> {
    let mut sites: Vec<&str> = Vec::new();
    for site in text.split_whitespace().filter_map(site_named) {
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    let each = match sites.as_slice() {
        [] => return None,
        [site] => format!("{site} is a website. If it is needed"),
        sites => format!("{} are websites. If one is needed", sites.join(" and ")),
    };
    Some(format!("\n\n({each}, open it with browse.)"))
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

pub fn site_of(url: &str) -> String {
    let host = host_of(url);
    let parts: Vec<&str> = host.split('.').collect();
    let two = parts.len() >= 3 && parts[parts.len() - 1].len() == 2 && parts[parts.len() - 2].len() <= 3;
    let from = parts.len().saturating_sub(if two { 3 } else { 2 });
    parts[from..].join(".")
}

pub fn named_in(prompt: &str, url: &str) -> bool {
    let whole = site_of(url);
    let Some((site, _)) = whole.split_once('.') else {
        return false;
    };
    let prompt = prompt.to_lowercase();
    let words: Vec<&str> = prompt.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|word| !word.is_empty()).collect();
    let plain = site.replace('-', "");
    let spelled = |together: usize| words.windows(together).any(|words| words.concat().replace('-', "") == plain);
    site.len() >= 2 && (words.contains(&site) || (1..=3).any(spelled))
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

pub fn open_beside(url: &str, find: &str) -> Result<(Screen, String), String> {
    if !crate::reader::is_public(url) {
        return Err("Only public web pages can be opened".into());
    }
    tabs::open(url, find)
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

pub use more::{ACTIONS, Request, asks_first, reads_only, run as extra, take_notes, take_shot, uses_item};
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use more::{downloaded, downloading};

pub fn wipe() {
    tabs::rest();
    host::wipe();
}

pub fn look() -> Result<Screen, String> {
    read("look", "")
}

pub fn look_for(words: &str) -> Result<Screen, String> {
    read("look", words)
}

fn first_item(part: u64, request: &Value) -> Result<Option<crate::screen::Item>, String> {
    Ok(parts::told(part, request)?.into_iter().next())
}

pub fn recall(number: usize) -> Option<crate::screen::Item> {
    let mark = marks::find(number).ok()?;
    let item = first_item(mark.part, &json!({ "op": "tell", "item": mark.id })).ok()??;
    (item.no == number).then_some(item)
}

pub fn link_of(number: usize) -> Option<String> {
    let mark = marks::find(number).ok()?;
    let told = ask(mark.part, &json!({ "op": "link", "item": mark.id })).ok()?;
    told["url"].as_str().filter(|url| url.starts_with("http")).map(str::to_string)
}

pub fn seek(name: &str) -> Result<Vec<crate::screen::Item>, String> {
    parts::told(0, &json!({ "op": "seek", "name": name }))
}

pub fn focused() -> Option<crate::screen::Item> {
    first_item(0, &json!({ "op": "focused" })).ok()?.filter(|item| item.edit)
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
    act("Typing", if more { Duration::ZERO } else { SETTLE }, || hand::write(&mark, text).map(|_| ()))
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
    act(doing, SETTLE, || script(&json!({ "op": key })).map(|_| ()))
}

#[cfg(test)]
mod tests {
    use super::{Search, Since, address, host_of, named_in, search_for, searched, site_of, sites_named};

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
    fn parts_of_one_site_belong_together() {
        for (url, site) in [
            ("https://www.shop.example/a", "shop.example"),
            ("https://pay.shop.example", "shop.example"),
            ("https://news.site.co.uk/x", "site.co.uk"),
            ("https://user@evil.example/shop.example", "evil.example"),
        ] {
            assert_eq!(site_of(url), site);
        }
    }

    #[test]
    fn a_page_is_ready_when_it_has_settled_and_not_while_it_moves() {
        use super::{Calm, State};
        use std::time::Duration;
        let page = |size: u64, busy: u32, quiet: u64| State {
            url: "https://a.example".into(),
            title: String::new(),
            ready: "complete".into(),
            left: false,
            size,
            thin: false,
            busy,
            quiet,
            going: false,
            user: None,
        };
        let most = Duration::from_secs(20);
        let mut calm = Calm::default();
        let mut reached = |state: State| calm.reached(&state, true, Duration::from_millis(400), most);
        assert!(!reached(page(10, 1, 50)), "it still loads");
        assert!(!reached(page(20, 0, 900)), "it just grew");
        assert!(!reached(page(20, 0, 100)), "it moved a moment ago");
        assert!(reached(page(20, 0, 900)));
        assert!(!reached(State { going: true, ..page(20, 0, 900) }), "another page is on its way");
    }

    #[test]
    fn websites_are_told_from_files_and_words() {
        let told = |text: &str| sites_named(text).unwrap_or_default();
        assert!(told("On help.example/returns, how long do I have?").contains("help.example/returns is a website"));
        assert!(told("Compare shop-a.example, (shop-b.example) and shop-a.example").contains("shop-a.example and shop-b.example are websites"));
        assert!(told("打开help.example看看").contains("(help.example is"));
        for plain in [
            "Read report.pdf and app.py",
            "I am sara@example.com",
            "Explain ASP.NET and Node.js",
            "That is the end.Then start",
            "Version 3.5 costs 4.20",
            "See https://help.example/returns",
            "Good morning",
        ] {
            assert_eq!(told(plain), "", "{plain}");
        }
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
