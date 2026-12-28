use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rune::{El, Key, KeyEvent, NativeView, ScrollPos, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown};

use super::theme::{Kind, Pal, button, label, pill, strong};
use super::{App, Tab, icons};
use crate::chat::{Chat, Message};
use crate::genui::UiBlock;
use crate::mcp::view::{self as view, View};
use crate::page;
use crate::reasoning;
use crate::surface::{LiveLink, Part, live_links, split};

pub const INLINE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

pub(super) const START_HEIGHT: f32 = 420.0;
pub(super) const HEIGHT: f32 = 720.0;
const LIVE: usize = 3;
const OPENED: usize = 3;
const DRAW_EVERY: Duration = Duration::from_millis(600);
const LOOK_AGAIN: Duration = Duration::from_millis(120);
const LOOKS: u32 = 25;
const REPAIRS: u8 = if super::MOBILE { 1 } else { 2 };
const GOODBYE: Duration = Duration::from_millis(400);
const STAGES: [&str; 4] = ["Style", "Layout", "Actions", "Check"];

enum Event {
    App(String),
    Height(f32),
    Wheel(f32),
    Error(String),
    Ready,
    Send(String),
    Save(String),
    Tool(String),
    Improve(String),
    Undo,
    Close,
    Tweak(String),
    Keep,
}

fn event(message: &str) -> Option<Event> {
    let message: serde_json::Value = serde_json::from_str(message).ok()?;
    let value = &message["v"];
    let number = || value.as_f64().map(|v| v as f32).filter(|v| v.is_finite());
    let text = || {
        value
            .as_str()
            .map(|text| text.trim().chars().take(2000).collect::<String>())
            .filter(|text| !text.is_empty())
    };
    match message["t"].as_str()? {
        "height" => number().map(Event::Height),
        "wheel" => number().map(Event::Wheel),
        "error" => text().map(Event::Error),
        "ready" => Some(Event::Ready),
        "send" => text().map(Event::Send),
        "save" => value
            .as_str()
            .filter(|data| data.len() <= 65536)
            .map(|data| Event::Save(data.to_string())),
        "tool" => value
            .as_str()
            .filter(|data| data.len() <= 2048)
            .map(|data| Event::Tool(data.to_string())),
        "improve" => value
            .as_str()
            .filter(|data| data.len() <= 4096)
            .map(|data| Event::Improve(data.to_string())),
        "tweak" => value
            .as_str()
            .filter(|data| data.len() <= 1024)
            .map(|data| Event::Tweak(data.to_string())),
        "app" => value.as_str().map(|data| Event::App(data.to_string())),
        "keep" => Some(Event::Keep),
        "undo" => Some(Event::Undo),
        "close" => Some(Event::Close),
        _ => None,
    }
}

#[derive(Clone, Default)]
enum Source {
    #[default]
    Made,
    Link,
    App(Arc<View>, String),
}

impl Source {
    fn made(&self) -> bool {
        matches!(self, Self::Made)
    }

    fn app(&self) -> bool {
        matches!(self, Self::App(..))
    }
}

#[derive(Default)]
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
struct Paper {
    html: String,
    policy: String,
    app: Option<Arc<View>>,
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
impl Paper {
    fn lets(&self, url: &str) -> bool {
        self.app.as_ref().is_some_and(|view| url == "about:srcdoc" || view.reach.frames_from(url))
    }
}

pub(super) struct Page {
    web: Option<host::Web>,
    slot: NativeView,
    key: String,
    message: u64,
    html: String,
    paper: Arc<Mutex<Paper>>,
    source: Source,
    draft: bool,
    fresh: bool,
    failed: bool,
    dark: bool,
    drawn: Instant,
    pub(super) height: f32,
    pub(super) size: [f32; 2],
}

struct Wanted {
    key: String,
    message: u64,
    html: String,
    streaming: bool,
    source: Source,
    auto: bool,
}

struct Shot {
    mark: u64,
    bytes: Option<Arc<[u8]>>,
}

#[derive(Default)]
pub struct Pages {
    shots: HashMap<String, Shot>,
    queue: Vec<(String, u64, String)>,
    drafted: HashSet<String>,
    live: Vec<Page>,
    leaving: Vec<(Page, Instant)>,
    pub(super) desks: HashMap<String, super::apps::Desk>,
    context: host::Context,
    events: Arc<Mutex<Vec<(String, String)>>>,
    pub(super) replies: Arc<Mutex<Vec<(String, String)>>>,
    asked: HashMap<String, u32>,
    errors: HashMap<String, String>,
    checked: HashSet<String>,
    repairs: HashMap<String, u8>,
    opened: Vec<String>,
    code: HashSet<String>,
    pub(super) full: Option<String>,
    trail: Vec<String>,
    follow: Option<String>,
    insets: Rc<Cell<[f32; 4]>>,
    moded: Option<String>,
    pub(super) showing: Option<String>,
    pub(super) awaiting: Option<String>,
    noted: bool,
    tweaks: HashMap<String, Vec<(String, String)>>,
    seen: u64,
    looks: u32,
    scroll: Rc<Cell<f32>>,
    visible: bool,
}

impl Pages {
    pub fn full_screen(&self) -> bool {
        self.full.is_some()
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn follow_scroll(&self) -> impl Fn(ScrollPos) + 'static {
        let scroll = self.scroll.clone();
        move |at| scroll.set(at.offset[1])
    }

    pub(super) fn find(&self, key: &str) -> Option<&Page> {
        self.live.iter().find(|page| page.key == key)
    }

    pub(super) fn grow(&mut self, key: &str, height: f32) -> bool {
        let page = self.live.iter_mut().find(|page| page.key == key);
        let Some(page) = page.filter(|page| (page.height - height).abs() > 1.0 && !(page.draft && height < page.height)) else {
            return false;
        };
        page.height = height.clamp(60.0, HEIGHT);
        true
    }

    fn unchanged(&mut self, chat: &Chat, dark: bool, web: bool) -> bool {
        let mut hasher = DefaultHasher::new();
        (&chat.session_id, dark, web, &self.opened).hash(&mut hasher);
        for message in &chat.messages {
            (message.id, message.body.len(), message.streaming, message.blocks.len()).hash(&mut hasher);
            for shown in super::apps::shown(message) {
                crate::mcp::view::ready(&shown.server, &shown.uri).is_some().hash(&mut hasher);
            }
        }
        let seen = hasher.finish();
        std::mem::replace(&mut self.seen, seen) == seen
    }

    fn picture(&mut self, chat: &Chat, dark: bool, wake: &crate::agent::Wake) -> bool {
        if !self.unchanged(chat, dark, false) {
            let all: Vec<Wanted> = wanted(chat, false)
                .into_iter()
                .filter(|page| page.source.made())
                .collect();
            self.queue.clear();
            for page in all.into_iter().rev().take(LIVE) {
                if page.streaming {
                    self.drafted.insert(page.key);
                    continue;
                }
                let mut hasher = DefaultHasher::new();
                (&page.html, dark).hash(&mut hasher);
                let mark = hasher.finish();
                if self
                    .shots
                    .get(&page.key)
                    .is_none_or(|shot| shot.mark != mark)
                {
                    self.queue.push((page.key, mark, page.html));
                }
            }
        }
        if self.shots.values().any(|shot| shot.bytes.is_none()) {
            return false;
        }
        let Some((key, mark, html)) = self.queue.first() else {
            return false;
        };
        let document = page::document(html, dark, false, "{}");
        if !crate::platform::pages::preview(key, &document, page::POLICY, dark, wake.clone()) {
            return false;
        }
        self.errors.remove(key);
        self.checked.remove(key);
        self.shots.insert(
            key.clone(),
            Shot {
                mark: *mark,
                bytes: None,
            },
        );
        self.queue.remove(0);
        true
    }

    fn arrange(&mut self, chat: &Chat, dark: bool, web: bool) -> bool {
        if self.unchanged(chat, dark, web) {
            return false;
        }
        let all = wanted(chat, web);
        self.visible = !all.is_empty();
        if let Some(from) = self.follow.clone() {
            let newest = all
                .iter()
                .rev()
                .find(|page| page.source.made() && !page.streaming)
                .map(|page| (page.key.clone(), page.html.clone()));
            match newest {
                Some((key, html)) if key != from && !chat.pending() => {
                    self.opened.retain(|opened| opened != &key);
                    self.opened.push(key.clone());
                    if INLINE {
                        if let Some(old) = self.full.replace(key) {
                            self.trail.push(old);
                        }
                    } else if let Some(old) = self.showing.replace(key.clone()) {
                        self.trail.push(old);
                        let title = page::title(&html).unwrap_or_else(|| "Page".into());
                        let document =
                            page::document(&html, dark, false, &crate::pagedata::get(&key));
                        crate::platform::pages::swap(&title, &document);
                        self.tweaks.clear();
                    }
                    self.noted = true;
                    self.follow = None;
                }
                _ if !chat.pending() => {
                    match self.find(&from).and_then(|page| page.web.as_ref()) {
                        Some(web) => web.run(STATUS_CLEAR),
                        None => crate::platform::pages::reply(STATUS_CLEAR),
                    }
                    self.follow = None;
                }
                _ => {}
            }
        }
        let recent = all.len().saturating_sub(LIVE);
        let shown: Vec<Wanted> = all
            .into_iter()
            .enumerate()
            .filter(|(index, page)| {
                page.auto && *index >= recent || self.opened.contains(&page.key)
            })
            .map(|(_, page)| page)
            .collect();
        let (live, gone) = std::mem::take(&mut self.live).into_iter().partition(|page| shown.iter().any(|want| want.key == page.key));
        self.live = live;
        for page in gone {
            self.desks.remove(&page.key);
            if let Some(web) = page.web.as_ref().filter(|_| page.source.app()) {
                web.run(&view::script(&view::goodbye()));
                self.leaving.push((page, Instant::now()));
            }
        }
        for want in shown {
            let at = match self.live.iter().position(|page| page.key == want.key) {
                Some(at) => at,
                None => {
                    self.looks = 0;
                    self.live.push(Page {
                        web: None,
                        slot: NativeView::new(),
                        key: want.key.clone(),
                        message: want.message,
                        html: String::new(),
                        source: want.source.clone(),
                        paper: Arc::default(),
                        draft: false,
                        fresh: false,
                        failed: false,
                        dark,
                        drawn: Instant::now(),
                        height: START_HEIGHT,
                        size: [0.0, 0.0],
                    });
                    self.live.len() - 1
                }
            };
            let page = &mut self.live[at];
            if let Source::App(view, title) = &want.source {
                if page.paper.lock().app.as_ref().is_none_or(|known| !Arc::ptr_eq(known, view)) {
                    page.dark = dark;
                    page.load(Paper {
                        html: view.document(title, dark, false),
                        policy: view.reach.policy(),
                        app: Some(view.clone()),
                    });
                } else if page.dark != dark {
                    page.dark = dark;
                    if let Some(web) = &page.web {
                        web.run(&view::script(&page.look(self.full.as_deref() == Some(&page.key)).changed()));
                    }
                }
            } else if matches!(want.source, Source::Link) {
                page.html = want.html;
            } else if want.streaming {
                if !page.draft {
                    page.draft = true;
                    page.fresh = true;
                    self.errors.remove(&page.key);
                    page.load(Paper::made(page::document("", dark, true, "{}")));
                }
                page.html = want.html;
            } else if page.draft || page.html != want.html || page.dark != dark {
                page.draft = false;
                page.dark = dark;
                page.html = want.html;
                self.errors.remove(&page.key);
                self.checked.remove(&page.key);
                page.load(Paper::made(page::document(
                    &page.html,
                    dark,
                    false,
                    &crate::pagedata::get(&page.key),
                )));
            }
        }
        true
    }

    fn open(&mut self, wake: &crate::agent::Wake, tx: &mut Tx) -> bool {
        let mut changed = false;
        let mut waiting = false;
        self.leaving.retain(|(_, since)| since.elapsed() < GOODBYE);
        if !self.leaving.is_empty() {
            tx.wake_after(GOODBYE);
        }
        for page in &mut self.live {
            if page.web.is_some() {
                if page.draft && page.drawn.elapsed() >= DRAW_EVERY {
                    page.drawn = Instant::now();
                    if let Some(web) = &page.web {
                        web.draw(&page.html);
                    }
                }
                continue;
            }
            if page.failed {
                continue;
            }
            if !page.slot.in_window() {
                waiting = true;
                continue;
            }
            let (key, events, wake) = (page.key.clone(), self.events.clone(), wake.clone());
            page.web = host::Web::open(
                &page.slot,
                &mut self.context,
                page.paper.clone(),
                matches!(page.source, Source::Link).then(|| page.html.clone()),
                page.size,
                move |message| {
                    events.lock().push((key.clone(), message));
                    wake();
                },
            );
            page.failed = page.web.is_none();
            changed = true;
        }
        if waiting && self.looks < LOOKS {
            self.looks += 1;
            tx.wake_after(LOOK_AGAIN);
        }
        changed
    }
}

impl Paper {
    fn made(html: String) -> Self {
        Self { html, policy: page::POLICY.into(), app: None }
    }
}

impl Page {
    pub(super) fn look(&self, full: bool) -> view::Look {
        let [width, height] = self.size;
        view::Look { dark: self.dark, full, width, tallest: if full { height } else { HEIGHT }, phone: false }
    }

    pub(super) fn run(&self, script: &str) {
        if let Some(web) = &self.web {
            web.run(script);
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.failed
    }

    fn load(&self, paper: Paper) {
        *self.paper.lock() = paper;
        if let Some(web) = &self.web {
            web.reload();
        }
    }
}

fn page_key(session: &str, message: u64, index: usize) -> String {
    format!("msg-{session}-{message}-page{index}")
}

fn link_key(session: &str, message: u64, index: usize) -> String {
    format!("msg-{session}-{message}-link{index}")
}

fn wanted(chat: &Chat, web: bool) -> Vec<Wanted> {
    let mut all = Vec::new();
    for message in chat.messages.iter().filter(|m| !m.user) {
        for (index, block) in message.blocks.iter().enumerate() {
            if let UiBlock::App(shown) = block
                && let Some(view) = view::ready(&shown.server, &shown.uri)
            {
                all.push(Wanted {
                    key: super::apps::key(&chat.session_id, message.id, index),
                    message: message.id,
                    html: String::new(),
                    streaming: false,
                    source: Source::App(view, shown.title.clone()),
                    auto: !message.guarded,
                });
            }
        }
        let answer = reasoning::answer(&message.body);
        if !message.streaming {
            for (index, link) in live_links(answer).into_iter().enumerate() {
                all.push(Wanted {
                    key: link_key(&chat.session_id, message.id, index),
                    message: message.id,
                    html: link.url,
                    streaming: false,
                    source: Source::Link,
                    auto: web && !message.guarded,
                });
            }
        }
        if !answer.contains('<') {
            continue;
        }
        for (index, part) in split(answer).into_iter().enumerate() {
            if let Part::Page(html) = part {
                all.push(Wanted {
                    key: page_key(&chat.session_id, message.id, index),
                    message: message.id,
                    html,
                    streaming: message.streaming,
                    source: Source::Made,
                    auto: true,
                });
            }
        }
    }
    all
}

impl App {
    pub(super) fn sync_pages(&mut self, tx: &mut Tx) -> bool {
        if self.frozen {
            return false;
        }
        let mut incoming = std::mem::take(&mut *self.pages.events.lock());
        incoming.extend(crate::platform::pages::events());
        let mut changed = false;
        if INLINE && self.tab == Tab::Chat {
            let (dark, wake) = (self.dark(), self.wake());
            let mut pages = std::mem::take(&mut self.pages);
            let (cards, web) = {
                let state = self.state.read();
                (state.settings.show_cards, state.settings.web_search)
            };
            if cards {
                changed |= pages.arrange(&self.chat, dark, web);
                changed |= pages.open(&wake, tx);
            } else if !pages.live.is_empty() {
                pages.live.clear();
                pages.visible = false;
                pages.seen = 0;
                changed = true;
            }
            self.pages = pages;
        } else if super::MOBILE && self.tab == Tab::Chat && self.state.read().settings.show_cards {
            for (key, bytes) in crate::platform::pages::previews() {
                if let Some(shot) = self.pages.shots.get_mut(&key) {
                    shot.bytes = Some(bytes.into());
                    changed = true;
                }
            }
            let (dark, wake) = (self.dark(), self.wake());
            let mut pages = std::mem::take(&mut self.pages);
            changed |= pages.picture(&self.chat, dark, &wake);
            self.pages = pages;
        }
        self.app_arrived(tx);
        let replies = std::mem::take(&mut *self.pages.replies.lock());
        for (key, script) in replies {
            match self.pages.find(&key).and_then(|page| page.web.as_ref()) {
                Some(web) => web.run(&script),
                None => crate::platform::pages::reply(&script),
            }
        }
        for (key, message) in incoming {
            let heard = event(&message);
            if super::apps::is(&key) && !matches!(heard, Some(Event::App(_) | Event::Height(_) | Event::Wheel(_) | Event::Ready | Event::Close)) {
                continue;
            }
            match heard {
                Some(Event::App(said)) => changed |= super::apps::is(&key) && self.app_said(&key, &said, tx),
                Some(Event::Ready) if super::apps::is(&key) => {}
                Some(Event::Tool(request)) => {
                    self.page_tool(key, &request);
                }
                Some(Event::Height(height)) => changed |= self.pages.grow(&key, height),
                Some(Event::Wheel(by)) => {
                    let to = (self.pages.scroll.get() + by).max(0.0);
                    self.pages.scroll.set(to);
                    tx.scroll_to_y("transcript", to);
                    changed = true;
                }
                Some(Event::Error(error)) => {
                    self.page_failed(key, error);
                    changed = true;
                }
                Some(Event::Improve(data)) => {
                    self.improve(key, &data, tx);
                    changed = true;
                }
                Some(Event::Tweak(data)) => {
                    if let Ok(part) = serde_json::from_str::<serde_json::Value>(&data)
                        && let (Some(selector), Some(op)) =
                            (part["selector"].as_str(), part["op"].as_str())
                        && !selector.contains(['{', '}', ';', '<', '>', '\\'])
                        && matches!(op, "bigger" | "smaller" | "space" | "hide")
                    {
                        let list = self.pages.tweaks.entry(key.clone()).or_default();
                        list.push((selector.to_string(), op.to_string()));
                        list.truncate(40);
                        self.apply_tweaks(&key);
                    }
                }
                Some(Event::Undo)
                    if self
                        .pages
                        .tweaks
                        .get(&key)
                        .is_some_and(|list| !list.is_empty()) =>
                {
                    if let Some(list) = self.pages.tweaks.get_mut(&key) {
                        list.pop();
                    }
                    self.apply_tweaks(&key);
                }
                Some(Event::Undo) => {
                    if let Some(back) = self.pages.trail.pop() {
                        self.pages.opened.retain(|opened| opened != &back);
                        self.pages.opened.push(back.clone());
                        if INLINE {
                            self.pages.full = Some(back);
                        } else if let Some(html) = wanted(&self.chat, false)
                            .into_iter()
                            .find(|page| page.key == back)
                            .map(|page| page.html)
                        {
                            let title = page::title(&html).unwrap_or_else(|| "Page".into());
                            let document = page::document(
                                &html,
                                self.dark(),
                                false,
                                &crate::pagedata::get(&back),
                            );
                            crate::platform::pages::swap(&title, &document);
                            self.pages.tweaks.clear();
                            self.pages.showing = Some(back);
                        }
                        changed = true;
                    } else {
                        let script = "window.__orrynStatus && window.__orrynStatus('Nothing to undo')";
                        match self.pages.find(&key).and_then(|page| page.web.as_ref()) {
                            Some(web) => web.run(script),
                            None => crate::platform::pages::reply(script),
                        }
                    }
                }
                Some(Event::Keep) => {
                    let at = self
                        .pages
                        .full
                        .clone()
                        .or_else(|| self.pages.showing.clone())
                        .unwrap_or_else(|| key.clone());
                    self.keep_page(&at, &key, tx);
                }
                Some(Event::Close) => {
                    self.pages.full = None;
                    if let Some(shown) = self.pages.showing.take() {
                        self.pages.desks.remove(&shown);
                    }
                    self.pages.trail.clear();
                    self.pages.follow = None;
                    changed = true;
                }
                Some(Event::Ready) => {
                    if self.pages.tweaks.get(&key).is_some_and(|list| !list.is_empty()) {
                        self.apply_tweaks(&key);
                    }
                    if std::mem::take(&mut self.pages.noted) {
                        let script = "window.__orrynStatus && window.__orrynStatus('Changed. Undo goes back, Keep saves it')";
                        match self.pages.find(&key).and_then(|page| page.web.as_ref()) {
                            Some(web) => web.run(script),
                            None => crate::platform::pages::reply(script),
                        }
                    }
                    if self.pages.full.as_deref() == Some(key.as_str())
                        && let Some(web) = self.pages.find(&key).and_then(|p| p.web.as_ref())
                    {
                        web.run(&mode_script(true, self.pages.insets.get()));
                    }
                    changed |=
                        !self.pages.errors.contains_key(&key) && self.pages.checked.insert(key);
                }
                Some(Event::Save(data)) => {
                    crate::pagedata::put(&key, &data);
                }
                Some(Event::Send(text)) => {
                    if self.chat.pending() {
                        self.say("Wait for this reply to finish", tx);
                    } else {
                        self.send(text, tx);
                    }
                    changed = true;
                }
                None => {}
            }
        }
        changed |= self.app_questions(tx);
        if self.pages.moded != self.pages.full {
            if let Some(web) = self
                .pages
                .moded
                .as_deref()
                .and_then(|key| self.pages.find(key))
                .and_then(|page| page.web.as_ref())
            {
                web.run(&mode_script(false, [0.0; 4]));
            }
            for (key, full) in [(&self.pages.moded, false), (&self.pages.full, true)] {
                if let Some(page) = key.as_deref().and_then(|key| self.pages.find(key)).filter(|page| page.source.app()) {
                    page.run(&view::script(&page.look(full).changed()));
                }
            }
            self.pages.moded = self.pages.full.clone();
            changed = true;
        }
        changed
    }

    pub(super) fn keep_page(&mut self, at: &str, tweaks: &str, tx: &mut Tx) {
        let Some(mut html) = wanted(&self.chat, false)
            .into_iter()
            .find(|page| page.key == at)
            .map(|page| page.html)
        else {
            self.say("This page could not be kept", tx);
            return;
        };
        if let Some(list) = self.pages.tweaks.get(tweaks).filter(|list| !list.is_empty()) {
            html.push_str(&format!("\n<style>{}</style>", tweak_css(list)));
        }
        let title = page::title(&html).unwrap_or_else(|| "Page".into());
        match crate::pagelib::keep(&title, &html) {
            Ok(()) => self.say("Page kept in Saved pages", tx),
            Err(error) => self.say(error, tx),
        }
    }

    pub(super) fn open_saved(&mut self, id: &str, tx: &mut Tx) {
        let Some(saved) = crate::pagelib::find(id) else {
            return;
        };
        self.chat.add_page(&saved.html, &self.state);
        self.sheet = None;
        self.go(Tab::Chat, tx);
        tx.request_poll();
    }

    fn apply_tweaks(&self, key: &str) {
        let css = tweak_css(self.pages.tweaks.get(key).map_or(&[][..], |list| list));
        let Ok(css) = serde_json::to_string(&css) else {
            return;
        };
        let script = format!("window.__orrynTweak && window.__orrynTweak({css})");
        match self.pages.find(key).and_then(|page| page.web.as_ref()) {
            Some(web) => web.run(&script),
            None => crate::platform::pages::reply(&script),
        }
    }

    fn improve(&mut self, key: String, data: &str, tx: &mut Tx) {
        let Ok(part) = serde_json::from_str::<serde_json::Value>(data) else {
            return;
        };
        let field = |name: &str, most: usize| {
            part[name]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(most)
                .collect::<String>()
        };
        let (ask, selector, html, text) = (
            field("ask", 600),
            field("selector", 300),
            field("html", 1500),
            field("text", 200),
        );
        if ask.trim().is_empty() {
            return;
        }
        let tell = |app: &App, note: &str| {
            let script = format!("window.__orrynStatus && window.__orrynStatus('{note}')");
            match app.pages.find(&key).and_then(|page| page.web.as_ref()) {
                Some(web) => web.run(&script),
                None => crate::platform::pages::reply(&script),
            }
        };
        if self.chat.pending() {
            tell(self, "Wait for the last reply to finish");
            return;
        }
        tell(self, "Changing this part...");
        self.pages.follow = wanted(&self.chat, false)
            .into_iter()
            .rev()
            .find(|page| page.source.made() && !page.streaming)
            .map(|page| page.key)
            .or(Some(key.clone()));
        let shown = if text.is_empty() {
            String::new()
        } else {
            format!(" It shows \"{text}\".")
        };
        let prompt = format!(
            "Change this part of the page: {ask}\nThe part is {selector}.{shown} Its HTML is:\n```html\n{html}\n```\nChange only this part and keep everything else exactly as it is."
        );
        self.send(prompt, tx);
    }

    fn page_tool(&mut self, key: String, request: &str) {
        let Ok(request) = serde_json::from_str::<serde_json::Value>(request) else {
            return;
        };
        let Some(id) = request["id"].as_u64() else {
            return;
        };
        let answer = move |ok: bool, text: &str| {
            let text = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
            format!("window.__orrynReply && window.__orrynReply({id},{ok},{text})")
        };
        let asked = self.pages.asked.entry(key.clone()).or_default();
        *asked += 1;
        let call = request["tool"]
            .as_str()
            .and_then(|tool| crate::tools::page_tool(tool, &request["args"]));
        let (Some(call), true) = (call, *asked <= 40) else {
            self.pages
                .replies
                .lock()
                .push((key, answer(false, "That tool is not available to pages")));
            return;
        };
        let (state, replies, wake) = (self.state.clone(), self.pages.replies.clone(), self.wake());
        std::thread::spawn(move || {
            let output = crate::tools::run_tool(&call, &state, "");
            let text: String = output.llm_context.chars().take(8000).collect();
            replies.lock().push((key, answer(output.ok, &text)));
            wake();
        });
    }

    fn page_failed(&mut self, key: String, error: String) {
        if self.pages.errors.contains_key(&key) {
            return;
        }
        let newest = self.chat.messages.last().map(|m| m.id);
        let fresh = self
            .pages
            .find(&key)
            .is_some_and(|page| page.fresh && !page.draft && Some(page.message) == newest)
            || self.pages.drafted.contains(&key)
                && newest.is_some_and(|id| {
                    key.starts_with(&format!("msg-{}-{id}-page", self.chat.session_id))
                });
        self.pages.checked.remove(&key);
        self.pages.errors.insert(key.clone(), error.clone());
        let tries = self.pages.repairs.entry(key).or_default();
        if fresh && *tries < REPAIRS && !self.chat.pending() {
            *tries += 1;
            let wake = self.wake();
            self.chat.repair(&error, &self.state, wake);
        }
    }

    pub(super) fn keep_open(&mut self, key: &str, tx: &mut Tx) {
        self.pages.opened.retain(|opened| opened != key);
        self.pages.opened.push(key.to_string());
        if self.pages.opened.len() > OPENED {
            self.pages.opened.remove(0);
        }
        tx.request_poll();
    }

    fn show_page(&mut self, key: &str, html: &str, tx: &mut Tx) {
        if INLINE {
            self.keep_open(key, tx);
            return;
        }
        self.pages.errors.remove(key);
        let dark = self.dark();
        let title = page::title(html).unwrap_or_else(|| "Page".into());
        let document = page::document(html, dark, false, &crate::pagedata::get(key));
        if crate::platform::pages::open(key, &title, &document, page::POLICY, false, dark, self.wake()) {
            self.pages.trail.clear();
            self.pages.follow = None;
            self.pages.showing = Some(key.to_string());
            self.tap(tx);
        } else {
            self.say("This page could not be opened", tx);
        }
    }
}

fn toggle(set: &mut HashSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.to_string());
    }
}

const STATUS_CLEAR: &str = "window.__orrynStatus && window.__orrynStatus('')";

fn tweak_css(list: &[(String, String)]) -> String {
    let mut order: Vec<&str> = Vec::new();
    let mut state: HashMap<&str, (i32, i32, bool)> = HashMap::new();
    for (selector, op) in list {
        if !state.contains_key(selector.as_str()) {
            order.push(selector);
        }
        let entry = state.entry(selector).or_default();
        match op.as_str() {
            "bigger" => entry.0 = (entry.0 + 1).min(6),
            "smaller" => entry.0 = (entry.0 - 1).max(-6),
            "space" => entry.1 = (entry.1 + 1).min(8),
            _ => entry.2 = true,
        }
    }
    let mut css = String::new();
    for selector in order {
        let (scale, space, hide) = state[selector];
        let mut rules = String::new();
        if scale != 0 {
            rules.push_str(&format!("zoom:{:.3}!important;", 1.15f32.powi(scale)));
        }
        if space > 0 {
            rules.push_str(&format!("padding:{}px!important;", space * 8));
        }
        if hide {
            rules.push_str("display:none!important;");
        }
        if !rules.is_empty() {
            css.push_str(&format!("{selector}{{{rules}}}\n"));
        }
    }
    css
}

fn mode_script(full: bool, [top, right, bottom, left]: [f32; 4]) -> String {
    format!(
        "window.__orrynMode && window.__orrynMode({full}, [{top}, {right}, {bottom}, {left}])"
    )
}

pub fn library(app: &App, pal: &Pal) -> El {
    let saved = crate::pagelib::list();
    let mut list = col().w_full().gap(6.0);
    if saved.is_empty() {
        return list.child(
            col()
                .w_full()
                .items_center()
                .py(28.0)
                .gap(8.0)
                .child(icon(&icons::SPARK, 24.0).color(pal.muted))
                .child(label(
                    "Pages you keep will appear here.",
                    13.0,
                    pal.muted,
                )),
        );
    }
    let _ = app;
    for page in saved {
        let (open, forget) = (page.id.clone(), page.id.clone());
        let when = chrono::DateTime::from_timestamp(page.at, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%e %b %H:%M").to_string())
            .unwrap_or_default();
        list = list.child(
            row()
                .key(format!("saved-{}", page.id))
                .w_full()
                .min_h(56.0)
                .gap(6.0)
                .center_y()
                .fill(pal.card)
                .child(
                    col()
                        .key(format!("saved-open-{}", page.id))
                        .role("button")
                        .label(format!("Open {}", page.title))
                        .focusable(true)
                        .grow(1.0)
                        .min_w(0.0)
                        .px(14.0)
                        .py(10.0)
                        .gap(3.0)
                        .on_press(move |app: &mut App, tx: &mut Tx| app.open_saved(&open, tx))
                        .child(label(page.title.clone(), 14.0, pal.text).w_full().truncate())
                        .child(label(when, 11.5, pal.muted).w_full().truncate()),
                )
                .child(
                    pill(pal, format!("saved-del-{}", page.id), "Remove", false).on_press(
                        move |_: &mut App| {
                            crate::pagelib::forget(&forget);
                        },
                    ),
                ),
        );
    }
    list
}

pub fn fullscreen(
    app: &App,
    pal: &Pal,
    window: [f32; 2],
    [top, right, bottom, left]: [f32; 4],
) -> Option<El> {
    let key = app.pages.full.as_ref()?;
    let page = app.pages.find(key)?;
    app.pages.insets.set([0.0, right, bottom, left]);
    let width = window[0];
    let height = (window[1] - top).max(1.0);
    let at = key.clone();
    let (bar, height) = match super::apps::bar(app, pal, key) {
        Some((bar, tall)) => (Some(bar), (height - tall).max(1.0)),
        None => (None, height),
    };
    let inner = frame(app, page, "Page", width + 2.0, height, true);
    Some(
        col()
            .key("page-full")
            .role("dialog")
            .label("Page, full screen")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(pal.bg)
            .pt(top)
            .focusable(true)
            .no_focus_ring()
            .on_key(move |app: &mut App, event: &KeyEvent, tx: &mut Tx| {
                if matches!(event.key, Key::Escape) && app.pages.full.as_deref() == Some(&at) {
                    app.pages.full = None;
                    app.pages.trail.clear();
                    tx.request_poll();
                    return true;
                }
                false
            })
            .children(bar)
            .child(inner),
    )
}

pub(super) fn frame(app: &App, page: &Page, title: &str, width: f32, height: f32, full: bool) -> El {
    let covered = if full {
        super::browse::blocked(app)
    } else {
        super::browse::covered(app)
    };
    let mut frame = el()
        .key(format!("{}-view", page.key))
        .w(width - 2.0)
        .h(height)
        .shrink()
        .label(title.to_string());
    if !covered {
        frame = frame.native_view(&page.slot);
    }
    if full {
        let at = page.key.clone();
        frame = frame.on_layout_tx(move |app: &mut App, [_, _, width, height], tx| {
            let insets = app.pages.insets.get();
            let Some(page) = app.pages.live.iter_mut().find(|page| page.key == at) else {
                return;
            };
            if page.size == [width, height] {
                tx.live_only();
                return;
            }
            page.size = [width, height];
            if let Some(web) = &page.web {
                if cfg!(target_os = "windows") {
                    web.resize(page.size);
                }
                web.run(&mode_script(true, insets));
                if page.source.app() {
                    web.run(&view::script(&page.look(true).changed()));
                }
            }
        });
    } else if cfg!(target_os = "windows") || page.source.app() {
        let at = page.key.clone();
        frame = frame.on_layout_tx(move |app: &mut App, [_, _, width, height], tx| {
            let Some(page) = app.pages.live.iter_mut().find(|page| page.key == at) else {
                return;
            };
            if page.size == [width, height] {
                tx.live_only();
                return;
            }
            let wider = page.size[0] != width;
            page.size = [width, height];
            if let Some(web) = &page.web {
                if cfg!(target_os = "windows") {
                    web.resize(page.size);
                }
                if page.source.app() && wider {
                    web.run(&view::script(&page.look(false).changed()));
                }
            }
        });
    }
    frame
}

pub fn link(
    app: &App,
    pal: &Pal,
    message: &Message,
    index: usize,
    link: &LiveLink,
    width: f32,
) -> El {
    let key = link_key(&app.chat.session_id, message.id, index);
    let live = app.pages.find(&key).filter(|page| !page.failed);
    let failed = live.is_none() && app.pages.find(&key).is_some();
    let url = link.url.clone();
    let mut head = row()
        .w_full()
        .min_h(46.0)
        .pl(14.0)
        .pr(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .shrink()
        .child(icon(&icons::WEB, 15.0).color(pal.accent).shrink())
        .child(
            strong(link.title.clone(), 13.0, pal.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if INLINE && !failed && live.is_none() {
        let at = key.clone();
        head = head.child(
            pill(pal, format!("{key}-show"), "Show here", true)
                .on_press(move |app: &mut App, tx: &mut Tx| app.keep_open(&at, tx)),
        );
    }
    head = head.child(
        pill(pal, format!("{key}-open"), "Open", !INLINE || failed).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.card_action(crate::genui::GenUiAction::OpenUrl(url.clone()), tx)
            },
        ),
    );
    let mut card = col()
        .key(key)
        .w_full()
        .shrink()
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .child(head);
    if let Some(page) = live {
        card = card.child(frame(app, page, &link.title, width, START_HEIGHT, false));
    }
    card
}

pub fn changing(pal: &Pal, kit: &Kit, count: usize) -> El {
    let note = match count {
        0 | 1 => "Only the part that changes is rewritten".to_string(),
        _ => format!("{count} parts so far. The rest stays as it is"),
    };
    row()
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .shrink()
        .radius(18.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .role("status")
        .child(
            rune_kit::Spinner::new()
                .fps(super::motion::LOOP)
                .build(kit)
                .size(15.0, 15.0)
                .shrink(),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong("Changing the page", 13.0, pal.text))
                .child(label(note, 11.5, pal.muted).w_full().wrap()),
        )
}

fn stage(html: &str) -> usize {
    let lower = html.to_ascii_lowercase();
    if lower.contains("<script") {
        2
    } else if lower.contains("</style>") || lower.contains("<body") && !lower.contains("<style") {
        1
    } else {
        0
    }
}

fn stages(pal: &Pal, at: usize, note: String, failed: bool) -> El {
    let mut bars = row().w_full().gap(6.0);
    for (index, name) in STAGES.into_iter().enumerate() {
        let color = if index < at {
            pal.accent
        } else if index == at && failed {
            pal.danger
        } else if index == at {
            pal.accent.alpha(0.5)
        } else {
            pal.border_strong.alpha(0.6)
        };
        bars = bars.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(el().w_full().h(4.0).radius(2.0).fill(color))
                .child(label(
                    name,
                    11.0,
                    if index == at { pal.text } else { pal.muted },
                )),
        );
    }
    col()
        .w_full()
        .px(14.0)
        .pb(12.0)
        .gap(8.0)
        .shrink()
        .child(bars)
        .child(label(note, 11.5, pal.muted).role("status"))
}

fn snapshot(app: &App, key: &str, shot: &Shot, title: &str, html: &str, width: f32) -> Option<El> {
    let bytes = shot.bytes.as_ref().filter(|bytes| !bytes.is_empty())?;
    let image = app.picture(&format!("{key}-shot{}", shot.mark), bytes)?;
    let [w, h] = image.size()?;
    let wide = width - 2.0;
    let (at, source) = (key.to_string(), html.to_string());
    Some(
        el().key(format!("{key}-shot"))
            .role("button")
            .label(format!("Open {title}"))
            .focusable(true)
            .pixels(image.pixels())
            .size(wide, wide * h as f32 / w.max(1) as f32)
            .transition(rune::Transition::opacity())
            .on_press(move |app: &mut App, tx: &mut Tx| app.show_page(&at, &source, tx)),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn view(
    app: &App,
    pal: &Pal,
    kit: &Kit,
    message: &Message,
    index: usize,
    html: &str,
    width: f32,
    last: bool,
) -> El {
    let key = page_key(&app.chat.session_id, message.id, index);
    let pages = &app.pages;
    let live = pages.find(&key);
    let failed = live.is_some_and(|page| page.failed);
    let shot = pages.shots.get(&key);
    let checking = live.is_some() || shot.is_some_and(|shot| shot.bytes.is_none());
    let code = pages.code.contains(&key) || failed || (!INLINE && !super::MOBILE);
    let title = page::title(html).unwrap_or_else(|| "Page".into());

    let mut head = row()
        .w_full()
        .min_h(46.0)
        .pl(14.0)
        .pr(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .shrink()
        .child(icon(&icons::SPARK, 15.0).color(pal.accent).shrink())
        .child(
            strong(
                if message.streaming && title == "Page" {
                    "Building the page".to_string()
                } else {
                    title.clone()
                },
                13.0,
                pal.text,
            )
            .truncate()
            .grow(1.0)
            .min_w(0.0),
        );
    if !message.streaming {
        if pages.checked.contains(&key) {
            head = head.child(
                row()
                    .gap(4.0)
                    .center_y()
                    .shrink()
                    .child(icon(&icons::CHECK, 13.0).color(pal.success))
                    .child(label("Runs", 11.5, pal.success)),
            );
        }
        if INLINE && live.is_some() && !code && !failed {
            let at = key.clone();
            head = head.child(
                pill(pal, format!("{key}-full"), "Full screen", false).on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        app.pages.trail.clear();
                        app.pages.full = Some(at.clone());
                        tx.request_poll();
                    },
                ),
            );
        }
        if !failed && (INLINE || super::MOBILE) {
            let at = key.clone();
            head = head.child(
                pill(pal, format!("{key}-code"), "Code", code)
                    .on_press(move |app: &mut App| toggle(&mut app.pages.code, &at)),
            );
        }
        if !failed {
            let at = key.clone();
            head = head.child(pill(pal, format!("{key}-keep"), "Keep", false).on_press(
                move |app: &mut App, tx: &mut Tx| app.keep_page(&at, &at, tx),
            ));
        }
        if super::MOBILE {
            let (source, name) = (html.to_string(), title.clone());
            head = head.child(
                pill(pal, format!("{key}-save"), "Save", false).on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        let clean: String = name
                            .chars()
                            .map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c })
                            .take(60)
                            .collect();
                        let file = format!("Documents/{}.html", clean.trim());
                        match crate::files::save(&file, &page::file(&source)) {
                            Ok(saved) => app.say(format!("Saved {}", saved.path), tx),
                            Err(error) => app.say(error, tx),
                        }
                    },
                ),
            );
        } else {
            let (source, name) = (html.to_string(), title.clone());
            head = head.child(pill(pal, format!("{key}-save"), "Save", false).on_press(
                move |app: &mut App, tx: &mut Tx| app.save_page(&name, page::file(&source), tx),
            ));
        }
    }

    let body = if code {
        col()
            .w_full()
            .px(12.0)
            .pb(12.0)
            .child(Markdown::new(format!("```html\n{}\n```", html.trim_end())).build(kit))
    } else if let Some(page) = live {
        if pages.full.as_deref() == Some(key.as_str()) {
            col()
                .w_full()
                .h(START_HEIGHT.min(page.height))
                .center()
                .child(label("Showing full screen", 13.0, pal.muted))
        } else {
            frame(app, page, &title, width, page.height.min(HEIGHT), false)
        }
    } else if message.streaming {
        el()
    } else {
        let (at, source) = (key.clone(), html.to_string());
        let mut body = col().w_full().gap(12.0);
        if let Some(picture) = shot.and_then(|shot| snapshot(app, &key, shot, &title, html, width))
        {
            body = body.child(picture);
        }
        body.child(
            row().w_full().px(14.0).pb(14.0).child(
                button(
                    pal,
                    format!("{key}-open"),
                    if super::MOBILE {
                        "Open page"
                    } else {
                        "Show page"
                    },
                    Kind::Primary,
                )
                .on_press(move |app: &mut App, tx: &mut Tx| app.show_page(&at, &source, tx)),
            ),
        )
    };

    let mut card = col()
        .key(key.clone())
        .w_full()
        .shrink()
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .child(head);
    let broken = pages.errors.contains_key(&key);
    if message.streaming {
        let at = stage(html);
        let doing = [
            "Writing the style",
            "Writing the layout",
            "Writing what it does",
        ][at];
        let note = format!("{doing} · {} lines", html.lines().count());
        card = card.child(stages(pal, at, note, false));
    } else if (live.is_some() || shot.is_some()) && broken {
        card = card.child(stages(pal, 3, "A problem was found".into(), true));
    } else if checking && !failed && !pages.checked.contains(&key) {
        card = card.child(stages(
            pal,
            3,
            "Running it to check that it works".into(),
            false,
        ));
    }
    card = card.child(body);
    if failed {
        card = card.child(
            label(
                "This computer could not start its web view, so only the code is shown.",
                12.0,
                pal.muted,
            )
            .wrap()
            .px(14.0)
            .pb(12.0),
        );
    }
    if let Some(error) = pages.errors.get(&key).filter(|_| !message.streaming) {
        let mut line = row()
            .w_full()
            .px(14.0)
            .py(10.0)
            .gap(10.0)
            .center_y()
            .shrink()
            .child(
                label(error.clone(), 12.0, pal.danger)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            );
        if last && !app.chat.pending() {
            let (at, problem) = (key.clone(), error.clone());
            line = line.child(pill(pal, format!("{key}-fix"), "Fix it", true).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    let wake = app.wake();
                    if app.chat.repair(&problem, &app.state, wake) {
                        app.pages.errors.remove(&at);
                        app.tap(tx);
                        tx.request_poll();
                    }
                },
            ));
        }
        card = card.child(line);
    }
    card
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod host {
    use std::borrow::Cow;
    use std::sync::Arc;

    use parking_lot::Mutex;
    use rune::NativeView;
    use wry::dpi::{LogicalPosition, LogicalSize};
    use wry::http::{Response, StatusCode};
    use wry::{NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder};

    use super::Paper;

    const SCHEME: &str = "orryn-page";

    #[derive(Default)]
    pub struct Context(Option<WebContext>);

    pub struct Web(WebView);

    fn bounds([width, height]: [f32; 2]) -> Rect {
        Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(width.max(1.0), height.max(1.0)).into(),
        }
    }

    fn ours(url: &str) -> bool {
        url == "about:blank"
            || ["orryn-page://", "http://orryn-page.", "https://orryn-page."]
                .iter()
                .any(|start| url.starts_with(start))
    }

    impl Web {
        pub fn open(
            slot: &NativeView,
            context: &mut Context,
            paper: Arc<Mutex<Paper>>,
            link: Option<String>,
            size: [f32; 2],
            heard: impl Fn(String) + 'static,
        ) -> Option<Self> {
            let context = context.0.get_or_insert_with(|| {
                WebContext::new(Some(crate::paths::data_dir().join("pages")))
            });
            let view = WebViewBuilder::new_with_web_context(context)
                .with_incognito(true)
                .with_bounds(bounds(size))
                .with_focused(false)
                .with_accept_first_mouse(true)
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_download_started_handler(|_, _| false);
            if let Some(link) = link {
                return view
                    .with_navigation_handler(|url| {
                        url.starts_with("https://") || url.starts_with("about:")
                    })
                    .with_url(link)
                    .build_as_child(slot)
                    .ok()
                    .map(Self);
            }
            let lets = paper.clone();
            view.with_custom_protocol(SCHEME.into(), move |_, request| {
                let paper = paper.lock();
                let found = matches!(request.uri().path(), "/" | "");
                let body = if found {
                    paper.html.clone().into_bytes()
                } else {
                    Vec::new()
                };
                Response::builder()
                    .status(if found {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    })
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Content-Security-Policy", &paper.policy)
                    .header("Cache-Control", "no-store")
                    .body(Cow::Owned(body))
                    .unwrap_or_default()
            })
            .with_navigation_handler(move |url| ours(&url) || lets.lock().lets(&url))
            .with_ipc_handler(move |request| heard(request.into_body()))
            .with_url(format!("{SCHEME}://localhost/"))
            .build_as_child(slot)
            .ok()
            .map(Self)
        }

        pub fn reload(&self) {
            let _ = self.0.reload();
        }

        pub fn draw(&self, html: &str) {
            if let Ok(html) = serde_json::to_string(html) {
                let _ = self.0.evaluate_script(&format!(
                    "window.orryn && window.orryn.draft && window.orryn.draft({html})"
                ));
            }
        }

        pub fn resize(&self, size: [f32; 2]) {
            let _ = self.0.set_bounds(bounds(size));
        }

        pub fn run(&self, script: &str) {
            let _ = self.0.evaluate_script(script);
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod host {
    use std::sync::Arc;

    use parking_lot::Mutex;
    use rune::NativeView;

    #[derive(Default)]
    pub struct Context;

    pub struct Web;

    impl Web {
        pub fn open(
            _: &NativeView,
            _: &mut Context,
            _: Arc<Mutex<super::Paper>>,
            _: Option<String>,
            _: [f32; 2],
            _: impl Fn(String) + 'static,
        ) -> Option<Self> {
            None
        }

        pub fn reload(&self) {}

        pub fn draw(&self, _: &str) {}

        pub fn resize(&self, _: [f32; 2]) {}

        pub fn run(&self, _: &str) {}
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, event, tweak_css};

    fn kind(message: &str) -> &'static str {
        match event(message) {
            None => "none",
            Some(Event::Height(_)) => "height",
            Some(Event::Wheel(_)) => "wheel",
            Some(Event::Error(_)) => "error",
            Some(Event::Ready) => "ready",
            Some(Event::Send(_)) => "send",
            Some(Event::Save(_)) => "save",
            Some(Event::Tool(_)) => "tool",
            Some(Event::Improve(_)) => "improve",
            Some(Event::Undo) => "undo",
            Some(Event::Close) => "close",
            Some(Event::Tweak(_)) => "tweak",
            Some(Event::Keep) => "keep",
            Some(Event::App(_)) => "app",
        }
    }

    #[test]
    fn every_message_a_page_can_send_is_understood() {
        for (message, expected) in [
            (r#"{"t":"height","v":300}"#, "height"),
            (r#"{"t":"wheel","v":-12.5}"#, "wheel"),
            (r#"{"t":"error","v":"boom"}"#, "error"),
            (r#"{"t":"ready","v":1}"#, "ready"),
            (r#"{"t":"send","v":"hello"}"#, "send"),
            (r#"{"t":"save","v":"{}"}"#, "save"),
            (r#"{"t":"tool","v":"{}"}"#, "tool"),
            (r#"{"t":"improve","v":"{}"}"#, "improve"),
            (r#"{"t":"tweak","v":"{}"}"#, "tweak"),
            (r#"{"t":"undo","v":1}"#, "undo"),
            (r#"{"t":"keep","v":1}"#, "keep"),
            (r#"{"t":"close","v":1}"#, "close"),
            (r#"{"t":"app","v":"{}"}"#, "app"),
        ] {
            assert_eq!(kind(message), expected, "{message}");
        }
    }

    #[test]
    fn a_broken_or_hostile_message_is_ignored() {
        let long = format!(r#"{{"t":"tool","v":"{}"}}"#, "x".repeat(5000));
        let huge = format!(r#"{{"t":"save","v":"{}"}}"#, "x".repeat(70000));
        for message in [
            "",
            "not json",
            r#"{"v":1}"#,
            r#"{"t":"nothing","v":1}"#,
            r#"{"t":"height","v":"tall"}"#,
            r#"{"t":"send","v":""}"#,
            r#"{"t":"send","v":5}"#,
            long.as_str(),
            huge.as_str(),
        ] {
            assert_eq!(kind(message), "none", "{message:.60}");
        }
    }

    #[test]
    fn quick_edits_stack_per_part() {
        let list = [
            ("h1".to_string(), "bigger".to_string()),
            ("h1".to_string(), "bigger".to_string()),
            ("p".to_string(), "hide".to_string()),
            ("h1".to_string(), "space".to_string()),
        ];
        let css = tweak_css(&list);
        assert!(css.starts_with("h1{zoom:1.32") && css.contains("!important;padding:8px!important;}"));
        assert!(css.contains("p{display:none!important;}"));
        assert_eq!(tweak_css(&list[..0]), "");
    }
}
