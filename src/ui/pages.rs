use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rune::{El, NativeView, ScrollPos, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown};

use super::theme::{Kind, Pal, button, label, pill, strong};
use super::{App, Tab, icons};
use crate::chat::{Chat, Message};
use crate::page;
use crate::reasoning;
use crate::surface::{Part, split};

pub const INLINE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

const START_HEIGHT: f32 = 420.0;
const HEIGHT: f32 = 720.0;
const LARGE_HEIGHT: f32 = 2400.0;
const LIVE: usize = 3;
const OPENED: usize = 3;
const DRAW_EVERY: Duration = Duration::from_millis(600);
const LOOK_AGAIN: Duration = Duration::from_millis(120);
const LOOKS: u32 = 25;

enum Event {
    Height(f32),
    Wheel(f32),
    Error(String),
    Send(String),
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
        "send" => text().map(Event::Send),
        _ => None,
    }
}

struct Page {
    web: Option<host::Web>,
    slot: NativeView,
    key: String,
    message: u64,
    html: String,
    document: Arc<Mutex<String>>,
    draft: bool,
    fresh: bool,
    failed: bool,
    dark: bool,
    drawn: Instant,
    height: f32,
    size: [f32; 2],
}

struct Wanted {
    key: String,
    message: u64,
    html: String,
    streaming: bool,
}

#[derive(Default)]
pub struct Pages {
    live: Vec<Page>,
    context: host::Context,
    events: Arc<Mutex<Vec<(String, String)>>>,
    errors: HashMap<String, String>,
    repairs: HashMap<String, u8>,
    opened: Vec<String>,
    code: HashSet<String>,
    large: HashSet<String>,
    seen: u64,
    looks: u32,
    scroll: Rc<Cell<f32>>,
    visible: bool,
}

impl Pages {
    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn follow_scroll(&self) -> impl Fn(ScrollPos) + 'static {
        let scroll = self.scroll.clone();
        move |at| scroll.set(at.offset[1])
    }

    fn find(&self, key: &str) -> Option<&Page> {
        self.live.iter().find(|page| page.key == key)
    }

    fn arrange(&mut self, chat: &Chat, dark: bool) -> bool {
        let mut hasher = DefaultHasher::new();
        (&chat.session_id, dark, &self.opened).hash(&mut hasher);
        for message in &chat.messages {
            (message.id, message.body.len(), message.streaming).hash(&mut hasher);
        }
        let seen = hasher.finish();
        if seen == self.seen {
            return false;
        }
        self.seen = seen;
        let all = wanted(chat);
        self.visible = !all.is_empty();
        let recent = all.len().saturating_sub(LIVE);
        let shown: Vec<Wanted> = all
            .into_iter()
            .enumerate()
            .filter(|(index, page)| *index >= recent || self.opened.contains(&page.key))
            .map(|(_, page)| page)
            .collect();
        self.live
            .retain(|page| shown.iter().any(|want| want.key == page.key));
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
                        document: Arc::default(),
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
            if want.streaming {
                if !page.draft {
                    page.draft = true;
                    page.fresh = true;
                    self.errors.remove(&page.key);
                    page.load(page::document("", dark, true));
                }
                page.html = want.html;
            } else if page.draft || page.html != want.html || page.dark != dark {
                page.draft = false;
                page.dark = dark;
                page.html = want.html;
                self.errors.remove(&page.key);
                page.load(page::document(&page.html, dark, false));
            }
        }
        true
    }

    fn open(&mut self, wake: &crate::agent::Wake, tx: &mut Tx) -> bool {
        let mut changed = false;
        let mut waiting = false;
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
                page.document.clone(),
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

impl Page {
    fn load(&self, document: String) {
        *self.document.lock() = document;
        if let Some(web) = &self.web {
            web.reload();
        }
    }
}

fn page_key(session: &str, message: u64, index: usize) -> String {
    format!("msg-{session}-{message}-page{index}")
}

fn wanted(chat: &Chat) -> Vec<Wanted> {
    let mut all = Vec::new();
    for message in chat.messages.iter().filter(|m| !m.user) {
        let answer = reasoning::answer(&message.body);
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
            if self.state.read().settings.show_cards {
                changed |= pages.arrange(&self.chat, dark);
                changed |= pages.open(&wake, tx);
            } else if !pages.live.is_empty() {
                pages.live.clear();
                pages.visible = false;
                pages.seen = 0;
                changed = true;
            }
            self.pages = pages;
        }
        for (key, message) in incoming {
            match event(&message) {
                Some(Event::Height(height)) => {
                    if let Some(page) = self.pages.live.iter_mut().find(|p| p.key == key)
                        && (page.height - height).abs() > 1.0
                        && !(page.draft && height < page.height)
                    {
                        page.height = height.clamp(60.0, LARGE_HEIGHT);
                        changed = true;
                    }
                }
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
        changed
    }

    fn page_failed(&mut self, key: String, error: String) {
        if self.pages.errors.contains_key(&key) {
            return;
        }
        let newest = self.chat.messages.last().map(|m| m.id);
        let fresh = self
            .pages
            .find(&key)
            .is_some_and(|page| page.fresh && !page.draft && Some(page.message) == newest);
        self.pages.errors.insert(key.clone(), error.clone());
        let tries = self.pages.repairs.entry(key).or_default();
        if fresh && *tries == 0 && !self.chat.pending() {
            *tries = 1;
            let wake = self.wake();
            self.chat.repair(&error, &self.state, wake);
        }
    }

    fn show_page(&mut self, key: &str, html: &str, tx: &mut Tx) {
        if INLINE {
            self.pages.opened.retain(|opened| opened != key);
            self.pages.opened.push(key.to_string());
            if self.pages.opened.len() > OPENED {
                self.pages.opened.remove(0);
            }
            tx.request_poll();
            return;
        }
        self.pages.errors.remove(key);
        let dark = self.dark();
        let title = page::title(html).unwrap_or_else(|| "Page".into());
        let document = page::document(html, dark, false);
        if crate::platform::pages::open(key, &title, &document, page::POLICY, dark, self.wake()) {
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
                if message.streaming {
                    "Building the page…".to_string()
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
        if live.is_some_and(|page| page.height > HEIGHT) && !code {
            let at = key.clone();
            let large = pages.large.contains(&key);
            head = head.child(
                pill(
                    pal,
                    format!("{key}-size"),
                    if large { "Smaller" } else { "Full height" },
                    large,
                )
                .on_press(move |app: &mut App| toggle(&mut app.pages.large, &at)),
            );
        }
        if !failed && (INLINE || super::MOBILE) {
            let at = key.clone();
            head = head.child(
                pill(pal, format!("{key}-code"), "Code", code)
                    .on_press(move |app: &mut App| toggle(&mut app.pages.code, &at)),
            );
        }
        if !super::MOBILE {
            let (source, name) = (html.to_string(), title.clone());
            head = head.child(pill(pal, format!("{key}-save"), "Save", false).on_press(
                move |app: &mut App, tx: &mut Tx| app.save_page(&name, page::file(&source), tx),
            ));
        }
    }

    let covered = app.menu.is_some()
        || app.chat_menu.is_some()
        || app.sheet.is_some()
        || app.viewer.is_some()
        || app.dropping
        || app.splash.is_some();
    let body = if code {
        col()
            .w_full()
            .px(12.0)
            .pb(12.0)
            .child(Markdown::new(format!("```html\n{}\n```", html.trim_end())).build(kit))
    } else if let Some(page) = live {
        let limit = if pages.large.contains(&key) {
            LARGE_HEIGHT
        } else {
            HEIGHT
        };
        let mut frame = el()
            .key(format!("{key}-view"))
            .w(width - 2.0)
            .h(page.height.min(limit))
            .shrink()
            .label(title.clone());
        if !covered {
            frame = frame.native_view(&page.slot);
        }
        if cfg!(target_os = "windows") {
            let at = key.clone();
            frame = frame.on_layout_tx(move |app: &mut App, [_, _, width, height], tx| {
                let Some(page) = app.pages.live.iter_mut().find(|page| page.key == at) else {
                    return;
                };
                if page.size == [width, height] {
                    tx.live_only();
                    return;
                }
                page.size = [width, height];
                if let Some(web) = &page.web {
                    web.resize(page.size);
                }
            });
        }
        frame
    } else if message.streaming {
        let lines = html.lines().count();
        row().w_full().px(14.0).pb(14.0).child(label(
            format!("{lines} lines written"),
            12.5,
            pal.muted,
        ))
    } else {
        let (at, source) = (key.clone(), html.to_string());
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
        .child(head)
        .child(body);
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
            document: Arc<Mutex<String>>,
            size: [f32; 2],
            heard: impl Fn(String) + 'static,
        ) -> Option<Self> {
            let context = context.0.get_or_insert_with(|| {
                WebContext::new(Some(crate::paths::data_dir().join("pages")))
            });
            WebViewBuilder::new_with_web_context(context)
                .with_incognito(true)
                .with_bounds(bounds(size))
                .with_focused(false)
                .with_accept_first_mouse(true)
                .with_custom_protocol(SCHEME.into(), move |_, request| {
                    let found = matches!(request.uri().path(), "/" | "");
                    let body = if found {
                        document.lock().clone().into_bytes()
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
                        .header("Content-Security-Policy", crate::page::POLICY)
                        .header("Cache-Control", "no-store")
                        .body(Cow::Owned(body))
                        .unwrap_or_default()
                })
                .with_navigation_handler(|url| ours(&url))
                .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
                .with_download_started_handler(|_, _| false)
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
            _: Arc<Mutex<String>>,
            _: [f32; 2],
            _: impl Fn(String) + 'static,
        ) -> Option<Self> {
            None
        }

        pub fn reload(&self) {}

        pub fn draw(&self, _: &str) {}

        pub fn resize(&self, _: [f32; 2]) {}
    }
}
