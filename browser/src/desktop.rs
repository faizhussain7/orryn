use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Theme, Window, WindowId};
use wry::dpi::{LogicalPosition, LogicalSize as Area};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

use crate::native::Native;
use crate::store::{Page, Store, web};

const UI: &str = include_str!("../web/ui.html");
const FIND: &str = include_str!("find.js");
const FAVICON: &str = r#"(document.querySelector('link[rel~="icon"]') || {}).href || """#;
const BLANK: &str = "about:blank";
const COMPACT_BELOW: f64 = 700.0;
const WIDE_BAR: f64 = 92.0;
const COMPACT_BAR: f64 = 64.0;
const ICONS_KEPT: usize = 40;
const POLL: Duration = Duration::from_millis(250);
const GRACE: Duration = Duration::from_millis(600);

pub enum Signal {
    Command(String),
    Loading(u64, bool),
    Ready(u64, String),
    Title(u64, String),
    Popup(String),
    External(String),
    Icon(String, String),
    Found(String),
    Shortcut(String),
    #[cfg(windows)]
    Fullscreen(bool),
    #[cfg(target_os = "macos")]
    Blocker,
}

struct Tab {
    id: u64,
    view: WebView,
    url: String,
    title: String,
    loading: bool,
    committed: bool,
    since: Instant,
}

impl Tab {
    fn blank(&self) -> bool {
        self.url.is_empty() || self.url == BLANK
    }
}

struct Browser {
    chrome: WebView,
    tabs: Vec<Tab>,
    native: Native,
    context: WebContext,
    window: Window,
    proxy: EventLoopProxy<Signal>,
    store: Store,
    private: bool,
    active: usize,
    next: u64,
    panel: String,
    icons: HashMap<String, String>,
    full: bool,
    closing: bool,
}

fn area(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: Area::new(width.max(1.0), height.max(1.0)).into(),
    }
}

fn host_name(url: &str) -> Option<String> {
    let host = Url::parse(url).ok()?.host_str()?.to_string();
    Some(host.strip_prefix("www.").map(String::from).unwrap_or(host))
}

impl Browser {
    fn new(
        window: Window,
        proxy: EventLoopProxy<Signal>,
        url: &str,
        private: bool,
    ) -> Option<Self> {
        let data = dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("Orryn")
            .join("browser");
        let _ = std::fs::create_dir_all(&data);
        let mut store = Store::open(&data, private);
        let forget = !private && store.data.settings.clear_on_exit;
        if forget {
            store.data.history.clear();
            store.data.tabs.clear();
            store.save();
        }
        let mut context = WebContext::new(Some(data.join("webview")));
        let commands = proxy.clone();
        let chrome = WebViewBuilder::new_with_web_context(&mut context)
            .with_incognito(private)
            .with_html(UI)
            .with_ipc_handler(move |request| {
                let _ = commands.send_event(Signal::Command(request.into_body()));
            })
            .build_as_child(&window)
            .ok()?;
        let native = Native::new(proxy.clone());
        native.attach(&chrome);
        if forget {
            native.clear(&chrome, false);
            native.clear(&chrome, true);
        }
        let restored = if store.data.settings.restore_tabs {
            store.data.tabs.clone()
        } else {
            Vec::new()
        };
        let mut browser = Self {
            chrome,
            tabs: Vec::new(),
            native,
            context,
            window,
            proxy,
            store,
            private,
            active: 0,
            next: 0,
            panel: String::new(),
            icons: HashMap::new(),
            full: false,
            closing: false,
        };
        let reopened = !restored.is_empty();
        for tab in restored {
            browser.new_tab(&tab);
        }
        if !url.is_empty() {
            let start = browser.store.address(url);
            browser.new_tab(start.as_str());
        } else if !reopened {
            browser.new_tab(BLANK);
        }
        if browser.tabs.is_empty() {
            return None;
        }
        browser.apply_theme();
        Some(browser)
    }

    fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn on_start(&self) -> bool {
        self.tab().is_none_or(Tab::blank)
    }

    fn covered(&self) -> bool {
        !self.panel.is_empty() || self.on_start()
    }

    fn new_tab(&mut self, url: &str) {
        let id = self.next;
        self.next += 1;
        let navigation = self.proxy.clone();
        let popups = self.proxy.clone();
        let titles = self.proxy.clone();
        let loads = self.proxy.clone();
        let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_incognito(self.private)
            .with_visible(false)
            .with_back_forward_navigation_gestures(true)
            .with_navigation_handler(move |url| {
                let lower = url.to_ascii_lowercase();
                if web(&lower)
                    || ["about:", "data:", "blob:"]
                        .iter()
                        .any(|scheme| lower.starts_with(scheme))
                {
                    return true;
                }
                if ["mailto:", "tel:", "sms:", "geo:"]
                    .iter()
                    .any(|scheme| lower.starts_with(scheme))
                {
                    let _ = navigation.send_event(Signal::External(url));
                }
                false
            })
            .with_new_window_req_handler(move |url, _| {
                if web(&url) {
                    let _ = popups.send_event(Signal::Popup(url));
                }
                NewWindowResponse::Deny
            })
            .with_document_title_changed_handler(move |title| {
                let _ = titles.send_event(Signal::Title(id, title));
            })
            .with_on_page_load_handler(move |event, _| {
                let started = matches!(event, PageLoadEvent::Started);
                let _ = loads.send_event(Signal::Loading(id, started));
            })
            .with_download_started_handler(|_, _| true);
        if url != BLANK {
            builder = builder.with_url(url);
        }
        let Ok(view) = builder.build_as_child(&self.window) else {
            return;
        };
        self.native.attach(&view);
        self.native
            .block(&view, self.store.data.settings.block_trackers);
        let _ = view.zoom(f64::from(self.store.data.settings.zoom) / 100.0);
        self.tabs.push(Tab {
            id,
            view,
            url: url.to_string(),
            title: String::new(),
            loading: url != BLANK,
            committed: false,
            since: Instant::now(),
        });
        self.apply_theme();
        self.select(self.tabs.len() - 1);
    }

    fn select(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        self.leave_fullscreen();
        self.set_panel("");
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.closing = true;
            return;
        }
        let next = if index < self.active {
            self.active - 1
        } else {
            self.active
        };
        let listing = self.panel == "tabs";
        self.select(next.min(self.tabs.len() - 1));
        if listing {
            self.set_panel("tabs");
        }
    }

    fn leave_fullscreen(&mut self) {
        if self.full {
            self.full = false;
            self.window.set_fullscreen(None);
        }
    }

    fn layout(&self) {
        let size: LogicalSize<f64> = self
            .window
            .inner_size()
            .to_logical(self.window.scale_factor());
        let (width, height) = (size.width, size.height);
        let covered = self.covered();
        let compact = width < COMPACT_BELOW;
        let bar = if compact { COMPACT_BAR } else { WIDE_BAR };
        let (chrome, page) = if self.full {
            (area(0.0, 0.0, width, bar), area(0.0, 0.0, width, height))
        } else if covered {
            (area(0.0, 0.0, width, height), area(0.0, 0.0, width, height))
        } else if compact {
            (
                area(0.0, height - bar, width, bar),
                area(0.0, 0.0, width, height - bar),
            )
        } else {
            (
                area(0.0, 0.0, width, bar),
                area(0.0, bar, width, height - bar),
            )
        };
        let _ = self.chrome.set_visible(!self.full);
        let _ = self.chrome.set_bounds(chrome);
        for (index, tab) in self.tabs.iter().enumerate() {
            let shown = index == self.active && (self.full || !covered);
            if shown {
                let _ = tab.view.set_bounds(page);
            }
            let _ = tab.view.set_visible(shown);
        }
    }

    fn focus(&self) {
        match self.tab() {
            Some(tab) if !self.covered() => {
                let _ = tab.view.focus();
            }
            _ => {
                let _ = self.chrome.focus();
            }
        }
    }

    fn set_panel(&mut self, name: &str) {
        self.panel = name.to_string();
        self.layout();
        self.focus();
        self.update();
    }

    fn load(&mut self, url: &str) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.url = url.to_string();
            tab.title.clear();
            tab.loading = url != BLANK;
            tab.committed = false;
            tab.since = Instant::now();
            let _ = tab.view.load_url(url);
        }
        self.set_panel("");
    }

    fn home(&self) -> String {
        let home = &self.store.data.settings.home;
        if home.is_empty() {
            BLANK.to_string()
        } else {
            self.store.address(home).to_string()
        }
    }

    fn current(&self) -> Option<Page> {
        let tab = self.tab().filter(|tab| !tab.blank())?;
        let title = if tab.title.is_empty() {
            tab.url.clone()
        } else {
            tab.title.clone()
        };
        Some(Page {
            title,
            url: tab.url.clone(),
        })
    }

    fn remember_tabs(&mut self) {
        let urls: Vec<String> = self
            .tabs
            .iter()
            .map(|tab| tab.url.clone())
            .filter(|url| web(url))
            .collect();
        if !urls.is_empty() && self.store.data.tabs != urls {
            self.store.data.tabs = urls;
            self.store.save();
        }
    }

    fn update(&mut self) {
        self.remember_tabs();
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let title = if tab.title.is_empty() {
                    "New tab"
                } else {
                    &tab.title
                };
                json!({"title": title, "url": tab.url, "active": index == self.active})
            })
            .collect();
        let tab = self.tab();
        let url = self.current().map(|page| page.url).unwrap_or_default();
        let start = self.on_start();
        let listing = start || self.panel == "suggest";
        let data = &self.store.data;
        let state = json!({
            "tabs": tabs,
            "icons": self.icons,
            "url": url,
            "loading": tab.is_some_and(|tab| tab.loading),
            "back": tab.is_some_and(|tab| tab.view.can_go_back().unwrap_or(false)),
            "forward": tab.is_some_and(|tab| tab.view.can_go_forward().unwrap_or(false)),
            "bookmarked": self.store.bookmarked(&url),
            "panel": self.panel,
            "start": start,
            "mobile": false,
            "private": self.private,
            "bookmarks": if listing || self.panel == "bookmarks" { json!(data.bookmarks) } else { json!([]) },
            "history": if listing || self.panel == "history" { json!(data.history) } else { json!([]) },
            "settings": data.settings,
            "dialog": Value::Null,
        });
        let title = tab.map(|tab| tab.title.as_str()).unwrap_or_default();
        self.window.set_title(if title.is_empty() {
            "Orryn Browser"
        } else {
            title
        });
        let _ = self
            .chrome
            .evaluate_script(&format!("window.update && update({state})"));
    }

    fn apply_theme(&self) {
        let theme = match self.store.data.settings.theme.as_str() {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        };
        self.window.set_theme(theme);
        self.native.theme(&self.chrome, theme);
        for tab in &self.tabs {
            self.native.theme(&tab.view, theme);
        }
    }

    fn apply_settings(&self) {
        let settings = &self.store.data.settings;
        for tab in &self.tabs {
            let _ = tab.view.zoom(f64::from(settings.zoom) / 100.0);
            self.native.block(&tab.view, settings.block_trackers);
        }
        self.apply_theme();
    }

    fn zoom_by(&mut self, steps: i32) {
        let zoom = self.store.data.settings.zoom as i32;
        let next = if steps == 0 { 100 } else { zoom + steps * 10 };
        self.store.set("zoom", &next.clamp(50, 250).to_string());
        self.apply_settings();
        self.update();
    }

    fn back(&mut self) {
        if let Some(tab) = self.tab() {
            let _ = tab.view.go_back();
        }
        self.set_panel("");
    }

    fn forward(&mut self) {
        if let Some(tab) = self.tab() {
            let _ = tab.view.go_forward();
        }
        self.set_panel("");
    }

    fn reload(&mut self) {
        if let Some(tab) = self.tab() {
            let _ = tab.view.reload();
        }
        self.set_panel("");
    }

    fn bookmark(&mut self) {
        if let Some(page) = self.current() {
            self.store.toggle_bookmark(page);
            self.update();
        }
    }

    fn open_tab(&mut self) {
        let home = self.home();
        self.new_tab(&home);
    }

    fn find(&self, needle: &str, step: i64) {
        let Some(tab) = self.tab() else {
            return;
        };
        let script = format!("{}({}, {step})", FIND.trim(), json!(needle.to_lowercase()));
        let found = self.proxy.clone();
        let _ = tab
            .view
            .evaluate_script_with_callback(&script, move |result| {
                let _ = found.send_event(Signal::Found(result));
            });
    }

    fn command(&mut self, message: &str) {
        let Ok(command) = serde_json::from_str::<Value>(message) else {
            return;
        };
        let value = command["value"].as_str().unwrap_or_default();
        let index = command["index"].as_u64().map_or(0, |index| index as usize);
        match command["do"].as_str().unwrap_or_default() {
            "ready" => self.set_panel(""),
            "go" | "open" if !value.trim().is_empty() => {
                let url = self.store.address(value);
                self.load(url.as_str());
            }
            "back" => self.back(),
            "forward" => self.forward(),
            "reload" => self.reload(),
            "home" => {
                let home = self.home();
                self.load(&home);
            }
            "unvisit" => {
                self.store.unvisit(value);
                self.update();
            }
            "copy" | "share" => {
                if let Some(page) = self.current() {
                    crate::native::copy(&page.url);
                }
                self.set_panel("");
            }
            "findopen" => {
                self.set_panel("");
                let _ = self.chrome.focus();
            }
            "find" => self.find(value, command["step"].as_i64().unwrap_or(0)),
            "newtab" => self.open_tab(),
            "tab" => self.select(index),
            "close" => self.close_tab(index),
            "panel" => self.set_panel(value),
            "bookmark" => self.bookmark(),
            "forget" => {
                self.store.toggle_bookmark(Page {
                    title: String::new(),
                    url: value.to_string(),
                });
                self.update();
            }
            "set" => {
                let key = command["key"].as_str().unwrap_or_default();
                self.store.set(key, value);
                self.apply_settings();
                self.update();
            }
            "clear" => {
                match value {
                    "history" => {
                        self.store.data.history.clear();
                        self.store.save();
                    }
                    "cookies" => self.native.clear(&self.chrome, false),
                    "cache" => self.native.clear(&self.chrome, true),
                    _ => {}
                }
                self.update();
            }
            "external" => {
                if let Some(page) = self.current() {
                    let _ = open::that_detached(page.url);
                }
                self.set_panel("");
            }
            "private" => {
                if let Ok(program) = std::env::current_exe() {
                    let _ = std::process::Command::new(program).arg("--private").spawn();
                }
                self.set_panel("");
            }
            "quit" => self.closing = true,
            _ => {}
        }
    }

    fn shortcut(&mut self, key: &str) {
        match key {
            "t" => self.open_tab(),
            "w" => self.close_tab(self.active),
            "l" => {
                let _ = self.chrome.focus();
                let _ = self
                    .chrome
                    .evaluate_script("window.focusAddress && focusAddress()");
            }
            "r" => self.reload(),
            "d" => self.bookmark(),
            "y" => self.toggle_panel("history"),
            "b" => self.toggle_panel("bookmarks"),
            "," => self.toggle_panel("settings"),
            "[" => self.back(),
            "]" => self.forward(),
            "=" => self.zoom_by(1),
            "-" => self.zoom_by(-1),
            "0" => self.zoom_by(0),
            _ => {}
        }
    }

    fn toggle_panel(&mut self, name: &str) {
        let next = if self.panel == name { "" } else { name };
        self.set_panel(next);
    }

    fn settle(&mut self, id: u64) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        let visited = tab.loading && !tab.blank();
        tab.loading = false;
        if visited {
            let title = if tab.title.is_empty() {
                tab.url.clone()
            } else {
                tab.title.clone()
            };
            let page = Page {
                title,
                url: tab.url.clone(),
            };
            if let Some(host) = host_name(&tab.url) {
                let icons = self.proxy.clone();
                let _ = tab
                    .view
                    .evaluate_script_with_callback(FAVICON, move |result| {
                        let _ = icons.send_event(Signal::Icon(host.clone(), result));
                    });
            }
            self.store.visit(page);
        }
        self.layout();
        self.update();
    }

    fn signal(&mut self, signal: Signal) {
        match signal {
            Signal::Command(message) => self.command(&message),
            Signal::Loading(id, started) => {
                let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                if let Ok(url) = tab.view.url()
                    && !url.is_empty()
                {
                    tab.url = url;
                }
                if started {
                    tab.loading = true;
                    tab.committed = true;
                    tab.since = Instant::now();
                    self.layout();
                    self.update();
                } else {
                    self.settle(id);
                }
            }
            Signal::Ready(id, state) => {
                let parsed = state.contains("interactive") || state.contains("complete");
                if parsed
                    && self
                        .tabs
                        .iter()
                        .any(|tab| tab.id == id && tab.loading && tab.committed)
                {
                    self.settle(id);
                }
            }
            Signal::Title(id, title) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.title = title;
                    self.update();
                }
            }
            Signal::Popup(url) => self.new_tab(&url),
            Signal::External(url) => {
                let _ = open::that_detached(url);
            }
            Signal::Icon(host, result) => {
                if let Ok(icon) = serde_json::from_str::<String>(&result)
                    && web(&icon)
                {
                    if self.icons.len() >= ICONS_KEPT && !self.icons.contains_key(&host) {
                        self.icons.clear();
                    }
                    self.icons.insert(host, icon);
                    self.update();
                }
            }
            Signal::Found(result) => {
                if let Ok(count) = serde_json::from_str::<String>(&result) {
                    let _ = self
                        .chrome
                        .evaluate_script(&format!("found({})", json!(count)));
                }
            }
            Signal::Shortcut(key) => self.shortcut(&key),
            #[cfg(windows)]
            Signal::Fullscreen(on) => {
                self.full = on;
                self.window
                    .set_fullscreen(on.then_some(winit::window::Fullscreen::Borderless(None)));
                self.layout();
            }
            #[cfg(target_os = "macos")]
            Signal::Blocker => self.apply_settings(),
        }
    }

    fn poll(&mut self) {
        let mut moved = false;
        for tab in &mut self.tabs {
            if let Ok(url) = tab.view.url()
                && !url.is_empty()
                && url != tab.url
                && !(url == BLANK && tab.loading)
            {
                tab.url = url;
                moved = true;
            }
        }
        if moved {
            self.layout();
            self.update();
        }
        let mut stopped = Vec::new();
        for tab in self.tabs.iter().filter(|tab| tab.loading) {
            if tab.since.elapsed() >= GRACE && !self.native.busy(&tab.view) {
                stopped.push(tab.id);
            } else if tab.committed {
                let (id, states) = (tab.id, self.proxy.clone());
                let _ =
                    tab.view
                        .evaluate_script_with_callback("document.readyState", move |state| {
                            let _ = states.send_event(Signal::Ready(id, state));
                        });
            }
        }
        for id in stopped {
            self.settle(id);
        }
    }
}

struct App {
    url: String,
    private: bool,
    proxy: EventLoopProxy<Signal>,
    browser: Option<Browser>,
    due: Instant,
}

impl ApplicationHandler<Signal> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.browser.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Orryn Browser")
            .with_inner_size(LogicalSize::new(1180.0, 800.0))
            .with_min_inner_size(LogicalSize::new(360.0, 480.0));
        self.browser = event_loop
            .create_window(attributes)
            .ok()
            .and_then(|window| Browser::new(window, self.proxy.clone(), &self.url, self.private));
        if self.browser.is_none() {
            if web(&self.url) {
                let _ = open::that_detached(&self.url);
            }
            event_loop.exit();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, signal: Signal) {
        if let Some(browser) = &mut self.browser {
            browser.signal(signal);
            if browser.closing {
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(browser) = &mut self.browser else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => browser.layout(),
            WindowEvent::ThemeChanged(_) => browser.update(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(browser) = &mut self.browser
            && Instant::now() >= self.due
        {
            browser.poll();
            self.due = Instant::now() + POLL;
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.due));
    }
}

pub fn run(url: &str, private: bool) {
    let mut builder = EventLoop::<Signal>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        builder.with_default_menu(false);
    }
    let Ok(event_loop) = builder.build() else {
        return;
    };
    let mut app = App {
        url: url.to_string(),
        private,
        proxy: event_loop.create_proxy(),
        browser: None,
        due: Instant::now(),
    };
    let _ = event_loop.run_app(&mut app);
}
