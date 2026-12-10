use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};

use base64::Engine;
use dpi::PhysicalSize;
use euclid::{Point2D, Rect, Scale, Size2D};
use serde_json::{Value, json};
use servo::{
    AlertDialog, AuthenticationRequest, ClipboardDelegate, Code, ColorPicker, ConfirmDialog,
    ContextMenu, ContextMenuItem, CreateNewWebViewRequest, Cursor, DevicePoint, EmbedderControl,
    EmbedderControlId, EventLoopWaker, Image, InputEvent, JSValue, Key, KeyState, KeyboardEvent,
    LoadStatus, Location, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent,
    MouseMoveEvent, NavigationRequest, Opts, PixelFormat, PrefValue, Preferences, PromptDialog,
    RenderingContext, RgbColor, SelectElement, SelectElementOptionOrOptgroup, Servo, ServoBuilder,
    SimpleDialog, StorageType, StringRequest, Theme, TouchEvent, TouchEventType, TouchId,
    TouchPointerType, UserAgentPlatform, UserContentManager, UserScript, WebResourceLoad,
    WebResourceResponse, WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent,
    WheelMode, WindowRenderingContext,
};
use url::Url;

use crate::store::{Page, Store, web};

const UI: &str = include_str!("ui.html");
const FIND: &str = include_str!("find.js");
const ICONS: &str = include_str!("icons.js");
const BLANK: &str = "about:blank";
const COMPACT_BELOW: f32 = 700.0;
const WIDE_BAR: f32 = 92.0;
const COMPACT_BAR: f32 = 64.0;
const ICON_SIDE: usize = 64;
const ICONS_KEPT: usize = 40;
const TRACKERS: &[&str] = &[
    "adnxs.com",
    "adservice.google.com",
    "ads-twitter.com",
    "adsrvr.org",
    "amazon-adsystem.com",
    "analytics.tiktok.com",
    "clarity.ms",
    "connect.facebook.net",
    "criteo.com",
    "criteo.net",
    "doubleclick.net",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "googletagservices.com",
    "hotjar.com",
    "mixpanel.com",
    "moatads.com",
    "outbrain.com",
    "pubmatic.com",
    "quantserve.com",
    "rubiconproject.com",
    "scorecardresearch.com",
    "segment.io",
    "taboola.com",
];

pub trait Host {
    fn redraw(&self);
    fn title(&self, title: &str);
    fn keyboard(&self, visible: bool);
    fn external(&self, url: &str);
    fn share(&self, url: &str);
    fn copy(&self, text: &str);
    fn paste(&self) -> String;
    fn fullscreen(&self, on: bool);
    fn private_window(&self);
    fn close(&self);
    fn cursor(&self, _cursor: Cursor) {}
}

enum Ask {
    Alert(AlertDialog),
    Confirm(ConfirmDialog),
    Prompt(PromptDialog),
    Select(SelectElement),
    Menu(ContextMenu),
    Color(ColorPicker),
    Login(AuthenticationRequest),
    Crashed(WebView),
}

pub struct Setup<'a> {
    pub window: Rc<WindowRenderingContext>,
    pub size: PhysicalSize<u32>,
    pub scale: f32,
    pub dark: bool,
    pub data: &'a Path,
    pub url: &'a str,
    pub waker: Box<dyn EventLoopWaker>,
    pub host: Rc<dyn Host>,
    pub private: bool,
}

pub struct Browser {
    private: bool,
    full: Cell<bool>,
    me: Weak<Browser>,
    servo: Servo,
    window: Rc<WindowRenderingContext>,
    bar: Rc<dyn RenderingContext>,
    page: Rc<dyn RenderingContext>,
    blit_bar: Box<dyn Fn(Rect<i32, euclid::UnknownUnit>)>,
    blit_page: Box<dyn Fn(Rect<i32, euclid::UnknownUnit>)>,
    chrome: RefCell<Option<WebView>>,
    tabs: RefCell<Vec<WebView>>,
    active: Cell<usize>,
    content: Rc<UserContentManager>,
    icons: RefCell<HashMap<String, String>>,
    panel: RefCell<String>,
    ask: RefCell<Option<(Option<EmbedderControlId>, String, Ask)>>,
    ime: Cell<Option<EmbedderControlId>>,
    store: RefCell<Store>,
    host: Rc<dyn Host>,
    size: Cell<PhysicalSize<u32>>,
    scale: Cell<f32>,
    dark: Cell<bool>,
    typing_in_chrome: Cell<bool>,
    touching_chrome: Cell<bool>,
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn web_platform() -> Preferences {
    Preferences {
        dom_adoptedstylesheet_enabled: true,
        dom_composition_event_enabled: true,
        dom_cookiestore_enabled: true,
        dom_fontface_enabled: true,
        dom_indexeddb_enabled: true,
        dom_intersection_observer_enabled: true,
        dom_offscreen_canvas_enabled: true,
        dom_permissions_enabled: true,
        dom_visual_viewport_enabled: true,
        dom_web_animations_enabled: true,
        dom_webgl2_enabled: true,
        layout_css_backdrop_filter_enabled: true,
        layout_css_columns_enabled: true,
        layout_css_container_queries_enabled: true,
        layout_css_font_variations_enabled: true,
        layout_css_writing_mode_enabled: true,
        ..Preferences::default()
    }
}

fn data_uri(image: &Image) -> Option<String> {
    let channels = match image.format {
        PixelFormat::K8 => 1,
        PixelFormat::KA8 => 2,
        PixelFormat::RGB8 => 3,
        PixelFormat::RGBA8 | PixelFormat::BGRA8 => 4,
    };
    let (width, height) = (image.width as usize, image.height as usize);
    let data = image.data();
    if width == 0 || height == 0 || data.len() < width * height * channels {
        return None;
    }
    let step = width.max(height).div_ceil(ICON_SIDE);
    let mut pixels = Vec::new();
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let p = &data[(y * width + x) * channels..][..channels];
            pixels.extend_from_slice(&match image.format {
                PixelFormat::K8 => [p[0], p[0], p[0], 255],
                PixelFormat::KA8 => [p[0], p[0], p[0], p[1]],
                PixelFormat::RGB8 => [p[0], p[1], p[2], 255],
                PixelFormat::RGBA8 => [p[0], p[1], p[2], p[3]],
                PixelFormat::BGRA8 => [p[2], p[1], p[0], p[3]],
            });
        }
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut file,
        width.div_ceil(step) as u32,
        height.div_ceil(step) as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&pixels)
        .ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(file);
    Some(format!("data:image/png;base64,{encoded}"))
}

fn tracker(host: &str) -> bool {
    TRACKERS.iter().any(|domain| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

fn rgb(value: &str) -> Option<RgbColor> {
    let hex = value.trim().trim_start_matches('#');
    let number = u32::from_str_radix(hex, 16)
        .ok()
        .filter(|_| hex.len() == 6)?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some(RgbColor { red, green, blue })
}

fn compact(size: PhysicalSize<u32>, scale: f32) -> bool {
    (size.width as f32 / scale) < COMPACT_BELOW
}

fn bar_height(size: PhysicalSize<u32>, scale: f32) -> u32 {
    let css = if compact(size, scale) {
        COMPACT_BAR
    } else {
        WIDE_BAR
    };
    ((css * scale).round() as u32)
        .min(size.height.saturating_sub(1))
        .max(1)
}

fn page_size(size: PhysicalSize<u32>, scale: f32) -> PhysicalSize<u32> {
    PhysicalSize::new(
        size.width.max(1),
        size.height.saturating_sub(bar_height(size, scale)).max(1),
    )
}

impl Browser {
    pub fn new(setup: Setup) -> Rc<Self> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let _ = std::fs::create_dir_all(setup.data);
        let _ = setup.window.make_current();
        let mut store = Store::open(setup.data, setup.private);
        let engine = setup.data.join(if setup.private {
            "private-engine"
        } else {
            "engine"
        });
        let forget = !setup.private && store.data.settings.clear_on_exit;
        if setup.private || forget {
            let _ = std::fs::remove_dir_all(&engine);
        }
        if forget {
            store.data.history.clear();
            store.data.tabs.clear();
            store.save();
        }
        let opts = Opts {
            config_dir: Some(engine),
            temporary_storage: setup.private,
            ..Opts::default()
        };
        let servo = ServoBuilder::default()
            .opts(opts)
            .preferences(web_platform())
            .event_loop_waker(setup.waker)
            .build();

        let bar_size =
            PhysicalSize::new(setup.size.width.max(1), bar_height(setup.size, setup.scale));
        let bar = Rc::new(setup.window.offscreen_context(bar_size));
        let page = Rc::new(
            setup
                .window
                .offscreen_context(page_size(setup.size, setup.scale)),
        );
        let blit = |context: Rc<servo::OffscreenRenderingContext>,
                    window: Rc<WindowRenderingContext>|
         -> Box<dyn Fn(Rect<i32, euclid::UnknownUnit>)> {
            Box::new(move |target| {
                if let Some(copy) = context.render_to_parent_callback() {
                    copy(&window.glow_gl_api(), target);
                }
            })
        };
        let blit_bar = blit(bar.clone(), setup.window.clone());
        let blit_page = blit(page.clone(), setup.window.clone());
        let restored: Vec<Url> = if store.data.settings.restore_tabs {
            store
                .data
                .tabs
                .iter()
                .filter_map(|url| Url::parse(url).ok())
                .collect()
        } else {
            Vec::new()
        };
        let start = if setup.url.is_empty() {
            Url::parse(BLANK).expect("blank address")
        } else {
            store.address(setup.url)
        };

        let content = Rc::new(UserContentManager::new(&servo));
        content.add_script(Rc::new(UserScript::new(ICONS.into(), None)));

        let blank = setup.url.is_empty();
        let browser = Rc::new_cyclic(|me| Self {
            private: setup.private,
            full: Cell::new(false),
            me: me.clone(),
            servo,
            window: setup.window,
            bar,
            page,
            blit_bar,
            blit_page,
            chrome: RefCell::default(),
            tabs: RefCell::default(),
            active: Cell::new(0),
            content,
            icons: RefCell::default(),
            panel: RefCell::default(),
            ask: RefCell::new(None),
            ime: Cell::new(None),
            store: RefCell::new(store),
            host: setup.host,
            size: Cell::new(setup.size),
            scale: Cell::new(setup.scale),
            dark: Cell::new(setup.dark),
            typing_in_chrome: Cell::new(false),
            touching_chrome: Cell::new(false),
        });

        let ui = Url::parse(&format!("data:text/html;charset=utf-8,{}", encode(UI)))
            .expect("interface address");
        let chrome = WebViewBuilder::new(&browser.servo, browser.bar.clone())
            .url(ui)
            .hidpi_scale_factor(Scale::new(browser.scale.get()))
            .delegate(browser.clone())
            .clipboard_delegate(browser.clone())
            .build();
        chrome.show();
        *browser.chrome.borrow_mut() = Some(chrome);
        browser.apply_theme();
        browser.apply_agent();
        let reopened = !restored.is_empty();
        for url in restored {
            browser.new_tab(url);
        }
        if !blank || !reopened {
            browser.new_tab(start);
        }
        browser
    }

    pub fn spin(&self) {
        self.servo.spin_event_loop();
    }

    pub fn paint(&self) {
        let open = self.covered();
        if !open && let Some(tab) = self.tab() {
            tab.paint();
        }
        if let Some(chrome) = self.chrome() {
            chrome.paint();
        }
        let _ = self.window.make_current();
        self.window.prepare_for_rendering();
        let size = self.size.get();
        let (width, height) = (size.width as i32, size.height as i32);
        let bar = bar_height(size, self.scale.get()) as i32;
        let area = |y: i32, h: i32| Rect::new(Point2D::new(0, y), Size2D::new(width, h));
        if open {
            (self.blit_bar)(area(0, height));
        } else if self.full.get() {
            (self.blit_page)(area(0, height));
        } else if compact(size, self.scale.get()) {
            (self.blit_page)(area(bar, height - bar));
            (self.blit_bar)(area(0, bar));
        } else {
            (self.blit_page)(area(0, height - bar));
            (self.blit_bar)(area(height - bar, bar));
        }
        self.window.present();
    }

    pub fn resize(&self, size: PhysicalSize<u32>, scale: f32) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.size.set(size);
        self.scale.set(scale);
        self.window.resize(size);
        if let Some(chrome) = self.chrome() {
            chrome.set_hidpi_scale_factor(Scale::new(scale));
        }
        for tab in self.tabs.borrow().iter() {
            tab.set_hidpi_scale_factor(Scale::new(scale));
        }
        self.layout();
    }

    pub fn window(&self) -> &Rc<WindowRenderingContext> {
        &self.window
    }

    pub fn set_dark(&self, dark: bool) {
        self.dark.set(dark);
        self.apply_theme();
    }

    fn layout(&self) {
        let size = self.size.get();
        let scale = self.scale.get();
        if let Some(chrome) = self.chrome() {
            let height = if self.covered() {
                size.height
            } else {
                bar_height(size, scale)
            };
            chrome.resize(PhysicalSize::new(size.width.max(1), height.max(1)));
        }
        if let Some(tab) = self.tab() {
            tab.resize(if self.full.get() {
                size
            } else {
                page_size(size, scale)
            });
        }
        self.host.redraw();
    }

    fn on_start(&self) -> bool {
        self.tab()
            .is_none_or(|tab| tab.url().is_none_or(|url| url.as_str() == BLANK))
    }

    fn covered(&self) -> bool {
        !self.panel.borrow().is_empty() || self.on_start()
    }

    fn home_url(&self) -> Url {
        let store = self.store.borrow();
        let home = &store.data.settings.home;
        if home.is_empty() {
            Url::parse(BLANK).expect("blank address")
        } else {
            store.address(home)
        }
    }

    fn find(&self, needle: &str, step: i64) {
        let (Some(tab), Some(chrome)) = (self.tab(), self.chrome()) else {
            return;
        };
        let script = format!("{FIND}({}, {step})", json!(needle.to_lowercase()));
        tab.evaluate_javascript(script, move |result| {
            if let Ok(JSValue::String(count)) = result {
                chrome.evaluate_javascript(format!("found({})", json!(count)), |_| {});
            }
        });
    }

    fn chrome(&self) -> Option<WebView> {
        self.chrome.borrow().clone()
    }

    pub fn shutdown(&self) {
        self.ask.borrow_mut().take();
        let tabs = std::mem::take(&mut *self.tabs.borrow_mut());
        drop(tabs);
        let chrome = self.chrome.borrow_mut().take();
        drop(chrome);
    }

    fn tab(&self) -> Option<WebView> {
        self.tabs.borrow().get(self.active.get()).cloned()
    }

    fn is_chrome(&self, view: &WebView) -> bool {
        self.chrome().is_some_and(|chrome| chrome.id() == view.id())
    }

    fn apply_theme(&self) {
        let dark = match self.store.borrow().data.settings.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => self.dark.get(),
        };
        let theme = if dark { Theme::Dark } else { Theme::Light };
        if let Some(chrome) = self.chrome() {
            chrome.notify_theme_change(theme);
        }
        for tab in self.tabs.borrow().iter() {
            tab.notify_theme_change(theme);
        }
    }

    fn apply_agent(&self) {
        let platform =
            if self.store.borrow().data.settings.desktop_site || !cfg!(target_os = "android") {
                UserAgentPlatform::Desktop
            } else {
                UserAgentPlatform::Android
            };
        self.servo.set_preference(
            "user_agent",
            PrefValue::Str(platform.to_user_agent_string()),
        );
        self.servo.set_preference(
            "viewport_meta_enabled",
            PrefValue::Bool(matches!(platform, UserAgentPlatform::Android)),
        );
    }

    fn apply_zoom(&self) {
        let zoom = self.store.borrow().data.settings.zoom as f32 / 100.0;
        for tab in self.tabs.borrow().iter() {
            tab.set_page_zoom(zoom);
        }
    }

    fn new_tab(&self, url: Url) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let view = WebViewBuilder::new(&self.servo, self.page.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(self.scale.get()))
            .user_content_manager(self.content.clone())
            .clipboard_delegate(me.clone())
            .delegate(me)
            .build();
        self.adopt(view);
    }

    fn adopt(&self, view: WebView) {
        let index = {
            let mut tabs = self.tabs.borrow_mut();
            tabs.push(view);
            tabs.len() - 1
        };
        self.apply_zoom();
        self.apply_theme();
        self.select(index);
    }

    fn select(&self, index: usize) {
        let tabs = self.tabs.borrow().clone();
        let Some(chosen) = tabs.get(index) else {
            return;
        };
        self.active.set(index);
        for (at, tab) in tabs.iter().enumerate() {
            if at != index {
                tab.hide();
            }
        }
        if self.full.replace(false) {
            self.host.fullscreen(false);
        }
        chosen.show();
        chosen.set_focused(true);
        self.typing_in_chrome.set(false);
        self.set_panel("");
    }

    fn close_tab(&self, index: usize) {
        let removed = {
            let mut tabs = self.tabs.borrow_mut();
            (index < tabs.len()).then(|| tabs.remove(index))
        };
        if removed.is_none() {
            return;
        }
        let left = self.tabs.borrow().len();
        if left == 0 {
            self.host.close();
            return;
        }
        let active = self.active.get();
        let next = if index < active { active - 1 } else { active };
        let panel = self.panel.borrow().clone();
        self.select(next.min(left - 1));
        if panel == "tabs" {
            self.set_panel("tabs");
        }
    }

    fn set_panel(&self, name: &str) {
        if name != "dialog" {
            self.ask.borrow_mut().take();
        }
        *self.panel.borrow_mut() = name.to_string();
        self.typing_in_chrome.set(!name.is_empty());
        self.layout();
        self.update();
    }

    fn load(&self, url: Url) {
        if let Some(tab) = self.tab() {
            tab.load(url);
            tab.set_focused(true);
        }
        self.set_panel("");
    }

    fn current(&self) -> Option<Page> {
        let tab = self.tab()?;
        let url = tab.url()?.to_string();
        let title = tab.page_title().filter(|t| !t.is_empty());
        Some(Page {
            title: title.unwrap_or_else(|| url.clone()),
            url,
        })
    }

    fn remember_tabs(&self) {
        let urls: Vec<String> = self
            .tabs
            .borrow()
            .iter()
            .filter_map(|tab| tab.url().map(|url| url.to_string()))
            .filter(|url| web(url))
            .collect();
        if let Ok(mut store) = self.store.try_borrow_mut()
            && !urls.is_empty()
            && store.data.tabs != urls
        {
            store.data.tabs = urls;
            store.save();
        }
    }

    pub fn update(&self) {
        let Some(chrome) = self.chrome() else {
            return;
        };
        self.remember_tabs();
        let active = self.active.get();
        let tabs: Vec<Value> = self
            .tabs
            .borrow()
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let url = tab.url().map(|u| u.to_string()).unwrap_or_default();
                let title = tab.page_title().filter(|t| !t.is_empty());
                json!({
                    "title": title.unwrap_or_else(|| "New tab".into()),
                    "url": url,
                    "active": index == active,
                })
            })
            .collect();
        let tab = self.tab();
        let page = self.current();
        let url = page
            .as_ref()
            .map(|p| p.url.clone())
            .filter(|url| url != BLANK)
            .unwrap_or_default();
        let start = self.on_start();
        let store = self.store.borrow();
        let panel = self.panel.borrow().clone();
        let listing = start || panel == "suggest";
        let state = json!({
            "tabs": tabs,
            "icons": &*self.icons.borrow(),
            "url": url,
            "loading": tab.as_ref().is_some_and(|t| t.load_status() != LoadStatus::Complete),
            "back": tab.as_ref().is_some_and(WebView::can_go_back),
            "forward": tab.as_ref().is_some_and(WebView::can_go_forward),
            "bookmarked": store.bookmarked(&url),
            "panel": panel,
            "start": start,
            "mobile": cfg!(target_os = "android"),
            "private": self.private,
            "bookmarks": if listing || panel == "bookmarks" { json!(store.data.bookmarks) } else { json!([]) },
            "history": if listing || panel == "history" { json!(store.data.history) } else { json!([]) },
            "settings": store.data.settings,
            "dialog": self.dialog_state(),
        });
        if let Some(page) = &page {
            self.host.title(&page.title);
        }
        drop(store);
        chrome.evaluate_javascript(format!("window.update && update({state})"), |_| {});
    }

    fn dialog_state(&self) -> Value {
        let ask = self.ask.borrow();
        let Some((_, from, ask)) = ask.as_ref() else {
            return Value::Null;
        };
        match ask {
            Ask::Menu(menu) => {
                let options: Vec<Value> = menu
                    .items()
                    .iter()
                    .enumerate()
                    .filter_map(|(id, item)| match item {
                        ContextMenuItem::Item { label, enabled, .. } => {
                            Some(json!({"id": id, "label": label, "disabled": !enabled}))
                        }
                        ContextMenuItem::Separator => None,
                    })
                    .collect();
                let info = menu.element_info();
                let target = info.link_url.as_ref().or(info.image_url.as_ref());
                let from = target.map_or_else(|| from.clone(), Url::to_string);
                json!({"kind": "select", "from": from, "options": options})
            }
            Ask::Color(picker) => {
                let value = picker.current_color().map_or_else(
                    || "#000000".to_string(),
                    |c| format!("#{:02x}{:02x}{:02x}", c.red, c.green, c.blue),
                );
                json!({"kind": "color", "from": from, "value": value})
            }
            Ask::Login(_) => json!({"kind": "login", "from": from}),
            Ask::Crashed(_) => json!({
                "kind": "confirm",
                "from": from,
                "message": "This page stopped working. Reload it?",
            }),
            Ask::Alert(dialog) => {
                json!({"kind": "alert", "from": from, "message": dialog.message()})
            }
            Ask::Confirm(dialog) => {
                json!({"kind": "confirm", "from": from, "message": dialog.message()})
            }
            Ask::Prompt(dialog) => json!({
                "kind": "prompt",
                "from": from,
                "message": dialog.message(),
                "value": dialog.current_value(),
            }),
            Ask::Select(select) => {
                let mut options = Vec::new();
                for entry in select.options() {
                    match entry {
                        SelectElementOptionOrOptgroup::Option(option) => options.push(json!({
                            "id": option.id,
                            "label": option.label,
                            "disabled": option.is_disabled,
                        })),
                        SelectElementOptionOrOptgroup::Optgroup {
                            options: grouped, ..
                        } => options.extend(grouped.iter().map(|option| {
                            json!({
                                "id": option.id,
                                "label": option.label,
                                "disabled": option.is_disabled,
                            })
                        })),
                    }
                }
                json!({"kind": "select", "from": from, "options": options})
            }
        }
    }

    fn answer(&self, ok: bool, value: &str, secret: &str, index: Option<usize>) {
        let ask = self.ask.borrow_mut().take();
        if let Some((_, _, ask)) = ask {
            match ask {
                Ask::Alert(dialog) => dialog.confirm(),
                Ask::Confirm(dialog) if ok => dialog.confirm(),
                Ask::Confirm(dialog) => dialog.dismiss(),
                Ask::Prompt(mut dialog) if ok => {
                    dialog.set_current_value(value);
                    dialog.confirm();
                }
                Ask::Prompt(dialog) => drop(dialog),
                Ask::Select(mut select) => {
                    if ok && let Some(index) = index {
                        select.select(vec![index]);
                    }
                    select.submit();
                }
                Ask::Menu(menu) => {
                    let action = index
                        .filter(|_| ok)
                        .and_then(|at| match menu.items().get(at) {
                            Some(ContextMenuItem::Item { action, .. }) => Some(*action),
                            _ => None,
                        });
                    match action {
                        Some(action) => menu.select(action),
                        None => menu.dismiss(),
                    }
                }
                Ask::Color(mut picker) => {
                    if ok && let Some(color) = rgb(value) {
                        picker.select(Some(color));
                    }
                    picker.submit();
                }
                Ask::Login(request) => {
                    if ok {
                        request.authenticate(value.to_string(), secret.to_string());
                    }
                }
                Ask::Crashed(view) => {
                    if ok {
                        view.reload();
                    }
                }
            }
        }
        self.set_panel("");
    }

    fn command(&self, message: &str) {
        let Ok(command) = serde_json::from_str::<Value>(message) else {
            return;
        };
        let value = command["value"].as_str().unwrap_or_default();
        let index = command["index"].as_u64().map(|i| i as usize);
        match command["do"].as_str().unwrap_or_default() {
            "ready" => {
                self.apply_theme();
                self.update();
            }
            "go" if !value.trim().is_empty() => {
                let url = self.store.borrow().address(value);
                self.load(url);
            }
            "open" => {
                let url = self.store.borrow().address(value);
                self.load(url);
            }
            "back" => self.back_one(),
            "forward" => {
                if let Some(tab) = self.tab() {
                    tab.go_forward(1);
                }
                self.set_panel("");
            }
            "reload" => self.reload(),
            "home" => self.load(self.home_url()),
            "unvisit" => {
                self.store.borrow_mut().unvisit(value);
                self.update();
            }
            "copy" => {
                if let Some(page) = self.current() {
                    self.host.copy(&page.url);
                }
                self.set_panel("");
            }
            "share" => {
                if let Some(page) = self.current() {
                    self.host.share(&page.url);
                }
                self.set_panel("");
            }
            "findopen" => {
                self.set_panel("");
                self.focus(true);
            }
            "find" => self.find(value, command["step"].as_i64().unwrap_or(0)),
            "newtab" => self.open_tab(),
            "tab" => self.select(index.unwrap_or(0)),
            "close" => self.close_tab(index.unwrap_or(0)),
            "panel" => self.set_panel(value),
            "bookmark" => self.bookmark(),
            "forget" => {
                self.store.borrow_mut().toggle_bookmark(Page {
                    title: String::new(),
                    url: value.to_string(),
                });
                self.update();
            }
            "set" => {
                let key = command["key"].as_str().unwrap_or_default();
                self.store.borrow_mut().set(key, value);
                if key == "zoom" {
                    self.apply_zoom();
                    self.update();
                    return;
                }
                self.apply_theme();
                self.apply_zoom();
                self.apply_agent();
                if key == "desktop_site" {
                    self.reload();
                }
                self.update();
            }
            "clear" => {
                self.clear(value);
                self.update();
            }
            "external" => {
                if let Some(page) = self.current() {
                    self.host.external(&page.url);
                }
                self.set_panel("");
            }
            "answer" => self.answer(
                command["ok"].as_bool().unwrap_or(false),
                value,
                command["secret"].as_str().unwrap_or_default(),
                index,
            ),
            "private" => {
                self.host.private_window();
                self.set_panel("");
            }
            "quit" => self.host.close(),
            _ => {}
        }
    }

    fn clear(&self, what: &str) {
        match what {
            "history" => {
                let mut store = self.store.borrow_mut();
                store.data.history.clear();
                store.save();
            }
            "cookies" => {
                let manager = self.servo.site_data_manager();
                manager.clear_cookies(None);
                let kinds = StorageType::all();
                let sites = manager.site_data(kinds);
                let names: Vec<String> = sites.iter().map(|site| site.name()).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                manager.clear_site_data(&names, kinds);
            }
            "cache" => self.servo.network_manager().clear_cache(),
            _ => {}
        }
    }

    pub fn open_tab(&self) {
        self.new_tab(self.home_url());
    }

    pub fn open_address(&self, url: &str) {
        let url = self.store.borrow().address(url);
        self.new_tab(url);
    }

    pub fn close_current(&self) {
        self.close_tab(self.active.get());
    }

    pub fn reload(&self) {
        if let Some(tab) = self.tab() {
            tab.reload();
        }
        self.set_panel("");
    }

    fn back_one(&self) {
        if let Some(tab) = self.tab() {
            tab.go_back(1);
        }
        self.set_panel("");
    }

    pub fn forward(&self) {
        if let Some(tab) = self.tab() {
            tab.go_forward(1);
        }
    }

    pub fn back(&self) -> bool {
        if self.full.replace(false) {
            if let Some(tab) = self.tab() {
                tab.exit_fullscreen();
            }
            self.host.fullscreen(false);
            self.layout();
            return true;
        }
        if !self.panel.borrow().is_empty() {
            self.set_panel("");
            return true;
        }
        match self.tab() {
            Some(tab) if tab.can_go_back() => {
                tab.go_back(1);
                true
            }
            _ if self.tabs.borrow().len() > 1 => {
                self.close_current();
                true
            }
            _ => false,
        }
    }

    pub fn bookmark(&self) {
        if let Some(page) = self.current() {
            self.store.borrow_mut().toggle_bookmark(page);
            self.update();
        }
    }

    pub fn show_panel(&self, name: &str) {
        let name = if *self.panel.borrow() == name {
            ""
        } else {
            name
        };
        self.set_panel(name);
    }

    pub fn zoom_by(&self, steps: i32) {
        let zoom = self.store.borrow().data.settings.zoom as i32;
        let next = if steps == 0 { 100 } else { zoom + steps * 10 };
        self.store
            .borrow_mut()
            .set("zoom", &next.clamp(50, 250).to_string());
        self.apply_zoom();
        self.update();
    }

    pub fn focus_address(&self) {
        if let Some(chrome) = self.chrome() {
            self.typing_in_chrome.set(true);
            chrome.set_focused(true);
            chrome.evaluate_javascript("window.focusAddress && focusAddress()", |_| {});
        }
    }

    fn bar_top(&self) -> (f32, f32) {
        let size = self.size.get();
        if self.full.get() {
            return (size.height as f32, 0.0);
        }
        let bar = bar_height(size, self.scale.get()) as f32;
        let top = if compact(size, self.scale.get()) {
            size.height as f32 - bar
        } else {
            0.0
        };
        (top, bar)
    }

    fn target(&self, x: f32, y: f32, chrome: bool) -> Option<(WebView, DevicePoint)> {
        let (top, bar) = self.bar_top();
        if chrome {
            let offset = if self.covered() { 0.0 } else { top };
            Some((self.chrome()?, DevicePoint::new(x, y - offset)))
        } else {
            let offset = if top > 0.0 { 0.0 } else { bar };
            Some((self.tab()?, DevicePoint::new(x, y - offset)))
        }
    }

    fn over_chrome(&self, y: f32) -> bool {
        let (top, bar) = self.bar_top();
        self.covered() || (y >= top && y < top + bar)
    }

    fn focus(&self, chrome: bool) {
        self.typing_in_chrome.set(chrome);
        let tab = self.tab();
        if let Some(view) = self.chrome() {
            view.set_focused(chrome);
        }
        if let Some(tab) = tab {
            tab.set_focused(!chrome);
        }
    }

    pub fn mouse_move(&self, x: f32, y: f32) {
        if let Some((view, point)) = self.target(x, y, self.over_chrome(y)) {
            view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point.into())));
        }
    }

    pub fn mouse_button(&self, button: MouseButton, down: bool, x: f32, y: f32) {
        let chrome = self.over_chrome(y);
        if down {
            self.focus(chrome);
        }
        let action = if down {
            MouseButtonAction::Down
        } else {
            MouseButtonAction::Up
        };
        if let Some((view, point)) = self.target(x, y, chrome) {
            view.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                action,
                button,
                point.into(),
            )));
        }
    }

    pub fn long_press(&self, x: f32, y: f32) {
        if !self.over_chrome(y) {
            self.mouse_move(x, y);
            self.mouse_button(MouseButton::Secondary, true, x, y);
            self.mouse_button(MouseButton::Secondary, false, x, y);
        }
    }

    pub fn wheel(&self, dx: f64, dy: f64, lines: bool, x: f32, y: f32) {
        let mode = if lines {
            WheelMode::DeltaLine
        } else {
            WheelMode::DeltaPixel
        };
        if let Some((view, point)) = self.target(x, y, self.over_chrome(y)) {
            let delta = WheelDelta {
                x: dx,
                y: dy,
                z: 0.0,
                mode,
            };
            view.notify_input_event(InputEvent::Wheel(WheelEvent::new(delta, point.into())));
        }
    }

    pub fn touch(&self, kind: TouchEventType, id: i32, x: f32, y: f32) {
        if matches!(kind, TouchEventType::Down) {
            self.touching_chrome.set(self.over_chrome(y));
            self.focus(self.touching_chrome.get());
        }
        if let Some((view, point)) = self.target(x, y, self.touching_chrome.get()) {
            view.notify_input_event(InputEvent::Touch(TouchEvent::new(
                kind,
                TouchId(id),
                point.into(),
                TouchPointerType::Touch,
            )));
        }
    }

    fn keyboard_view(&self) -> Option<WebView> {
        if self.typing_in_chrome.get() {
            self.chrome()
        } else {
            self.tab()
        }
    }

    pub fn send(&self, event: InputEvent) {
        if let Some(view) = self.keyboard_view() {
            view.notify_input_event(event);
        }
    }

    pub fn key(&self, key: Key, down: bool, modifiers: Modifiers, repeat: bool) {
        let state = if down { KeyState::Down } else { KeyState::Up };
        self.send(InputEvent::Keyboard(KeyboardEvent::new_without_event(
            state,
            key,
            Code::Unidentified,
            Location::Standard,
            modifiers,
            repeat,
            false,
        )));
    }

    fn put_dialog(&self, view: &WebView, id: EmbedderControlId, ask: Ask) {
        let host = view
            .url()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_else(|| "this page".into());
        *self.ask.borrow_mut() = Some((Some(id), format!("Message from {host}"), ask));
        self.set_panel("dialog");
    }
}

impl ClipboardDelegate for Browser {
    fn get_text(&self, _: WebView, request: StringRequest) {
        request.success(self.host.paste());
    }

    fn set_text(&self, _: WebView, text: String) {
        self.host.copy(&text);
    }
}

impl WebViewDelegate for Browser {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.host.redraw();
    }

    fn notify_url_changed(&self, view: WebView, _: Url) {
        if !self.is_chrome(&view) {
            self.layout();
            self.update();
        }
    }

    fn notify_page_title_changed(&self, view: WebView, _: Option<String>) {
        if !self.is_chrome(&view) {
            self.update();
        }
    }

    fn notify_history_changed(&self, view: WebView, _: Vec<Url>, _: usize) {
        if !self.is_chrome(&view) {
            self.update();
        }
    }

    fn notify_load_status_changed(&self, view: WebView, status: LoadStatus) {
        if self.is_chrome(&view) {
            if status == LoadStatus::Complete {
                self.update();
            }
            return;
        }
        if status == LoadStatus::Complete
            && let Some(url) = view.url()
        {
            let url = url.to_string();
            let title = view.page_title().filter(|t| !t.is_empty());
            self.store.borrow_mut().visit(Page {
                title: title.unwrap_or_else(|| url.clone()),
                url,
            });
        }
        self.update();
    }

    fn notify_favicon_changed(&self, view: WebView) {
        if self.is_chrome(&view) {
            return;
        }
        let host = view.url().and_then(|url| url.host_str().map(String::from));
        let icon = view.favicon().and_then(|image| data_uri(&image));
        if let Some((host, icon)) = host.zip(icon) {
            let host = host.strip_prefix("www.").map(String::from).unwrap_or(host);
            let mut icons = self.icons.borrow_mut();
            if icons.len() >= ICONS_KEPT && !icons.contains_key(&host) {
                icons.clear();
            }
            icons.insert(host, icon);
            drop(icons);
            self.update();
        }
    }

    fn notify_cursor_changed(&self, _: WebView, cursor: Cursor) {
        self.host.cursor(cursor);
    }

    fn notify_closed(&self, view: WebView) {
        let index = self.tabs.borrow().iter().position(|t| t.id() == view.id());
        if let Some(index) = index {
            self.close_tab(index);
        }
    }

    fn request_navigation(&self, view: WebView, request: NavigationRequest) {
        let url = request.url.as_str();
        if self.is_chrome(&view) {
            if url.starts_with("data:") {
                request.allow();
            } else {
                request.deny();
            }
            return;
        }
        if web(url)
            || ["about:", "data:", "blob:"]
                .iter()
                .any(|s| url.starts_with(s))
        {
            request.allow();
        } else {
            if ["mailto:", "tel:", "sms:", "geo:"]
                .iter()
                .any(|s| url.starts_with(s))
            {
                self.host.external(url);
            }
            request.deny();
        }
    }

    fn request_create_new(&self, parent: WebView, request: CreateNewWebViewRequest) {
        if self.is_chrome(&parent) {
            return;
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let view = request
            .builder(self.page.clone())
            .hidpi_scale_factor(Scale::new(self.scale.get()))
            .user_content_manager(self.content.clone())
            .clipboard_delegate(me.clone())
            .delegate(me)
            .build();
        self.adopt(view);
    }

    fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
        let blocking = self
            .store
            .try_borrow()
            .is_ok_and(|store| store.data.settings.block_trackers);
        let request = load.request();
        if blocking && !request.is_for_main_frame && request.url.host_str().is_some_and(tracker) {
            let url = request.url.clone().into_url();
            load.intercept(WebResourceResponse::new(url)).cancel();
        }
    }

    fn notify_fullscreen_state_changed(&self, view: WebView, on: bool) {
        if !self.is_chrome(&view) {
            self.full.set(on);
            self.host.fullscreen(on);
            self.layout();
        }
    }

    fn notify_crashed(&self, view: WebView, _: String, _: Option<String>) {
        if !self.is_chrome(&view) {
            *self.ask.borrow_mut() = Some((None, "Page problem".into(), Ask::Crashed(view)));
            self.set_panel("dialog");
        }
    }

    fn request_authentication(&self, view: WebView, request: AuthenticationRequest) {
        if !self.is_chrome(&view) {
            let host = request.url().host_str().unwrap_or("this site").to_string();
            *self.ask.borrow_mut() =
                Some((None, format!("Sign in to {host}"), Ask::Login(request)));
            self.set_panel("dialog");
        }
    }

    fn show_embedder_control(&self, view: WebView, control: EmbedderControl) {
        let id = control.id();
        match control {
            EmbedderControl::SimpleDialog(SimpleDialog::Alert(dialog)) => {
                if self.is_chrome(&view) {
                    let message = dialog.message().to_string();
                    dialog.confirm();
                    self.command(&message);
                } else {
                    self.put_dialog(&view, id, Ask::Alert(dialog));
                }
            }
            EmbedderControl::SimpleDialog(SimpleDialog::Confirm(dialog)) => {
                self.put_dialog(&view, id, Ask::Confirm(dialog));
            }
            EmbedderControl::SimpleDialog(SimpleDialog::Prompt(dialog)) => {
                self.put_dialog(&view, id, Ask::Prompt(dialog));
            }
            EmbedderControl::SelectElement(select) => {
                self.put_dialog(&view, id, Ask::Select(select));
            }
            EmbedderControl::ContextMenu(menu) => {
                self.put_dialog(&view, id, Ask::Menu(menu));
            }
            EmbedderControl::ColorPicker(picker) => {
                self.put_dialog(&view, id, Ask::Color(picker));
            }
            EmbedderControl::InputMethod(input) => {
                self.ime.set(Some(id));
                if input.allow_virtual_keyboard() {
                    self.host.keyboard(true);
                }
            }
            _ => {}
        }
    }

    fn hide_embedder_control(&self, _: WebView, id: EmbedderControlId) {
        if self.ime.get() == Some(id) {
            self.ime.set(None);
            self.host.keyboard(false);
        }
        let ours = self
            .ask
            .borrow()
            .as_ref()
            .is_some_and(|ask| ask.0 == Some(id));
        if ours {
            self.set_panel("");
        }
    }
}
