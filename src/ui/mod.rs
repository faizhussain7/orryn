mod apps;
mod bench;
mod bits;
mod book;
mod browse;
mod cards;
mod chat;
mod chats;
mod compare;
mod composer;
mod desktop;
#[cfg(test)]
mod fits;
mod glimpse;
mod home;
mod icons;
mod marks;
mod logo;
mod memory;
mod models;
mod motion;
mod notes;
mod nudges;
mod offers;
mod pages;
mod palette;
mod papers;
mod photos;
mod projects;
mod recall;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod float;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod panel;
mod scenes;
mod settings;
mod shares;
mod surface;
mod theme;
mod viewer;
mod voice;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod work;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use chrono::Timelike;
use parking_lot::{Mutex, RwLock};
use rune::{
    AppSpec, ColorScheme, Cx, El, Haptic, Image, ImageCache, Key, KeyEvent, ScrollSpec, TextEdit,
    Transition, Tx, Waker, col, el, icon, row,
};
use rune_kit::{Sheet as BottomSheet, SheetConfig, SheetDesktopPresentation, SheetState, SwipeState};

use crate::agent::Wake;
use crate::chat::Chat;
use crate::documents::Attached;
use crate::genui::{GenUiAction, UiBlock};
use crate::library::Library;
use crate::models::{ModelInfo, ModelStatus};
use crate::state::{OrrynState, SharedState, shared_state};
use crate::ahead::Lookout;
use crate::suggest::{FollowUps, Suggestions};
use crate::tools::{self, DevicePerm};
use crate::update::Updater;
use theme::{Kind, Pal, button, display, label, strong};

pub use desktop::saved_frame;
pub use scenes::{SCENES, SHOWCASE};
pub use voice::SUMMON;

pub const TITLE_BAR: f32 = 40.0;

const MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));
const TALK_KEYS: &str = if cfg!(target_os = "macos") { "⌥ ⇧ Space" } else { "Alt Shift Space" };
const DICTATE_KEYS: &str = if cfg!(target_os = "macos") { "⌥ ⇧ D" } else { "Alt Shift D" };
const SEARCH_ALL: &str = "Search all of Orryn";
const TOAST: Duration = Duration::from_millis(1900);
const SPLASH: Duration = Duration::from_millis(1200);
const SIDEBAR_W: f32 = 244.0;
const SLIM_W: f32 = 64.0;
const WIDE_AT: f32 = 760.0;
const COLUMN: f32 = 760.0;
const TOP_BAR: f32 = 56.0;
const RAIL_W: f32 = 72.0;
const SHORT: f32 = 520.0;
const NARROWEST: f32 = 300.0;
const DOCK: f32 = 62.0;
const FONTS: &[&[u8]] = &[
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../assets/fonts/Marcellus-Regular.ttf"),
];
type Ran = Arc<Mutex<Option<(String, String, Vec<UiBlock>)>>>;
struct Picked {
    project: Option<String>,
    name: String,
    found: Result<Attached, String>,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Chat,
    Models,
    Memory,
    Settings,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Chat, Tab::Models, Tab::Memory, Tab::Settings];

    fn title(self) -> &'static str {
        match self {
            Tab::Chat => "Chat",
            Tab::Models => "Models",
            Tab::Memory => "Memory",
            Tab::Settings => "Settings",
        }
    }

    fn glyph(self) -> &'static rune::Icon {
        match self {
            Tab::Chat => &icons::CHAT,
            Tab::Models => &icons::MODELS,
            Tab::Memory => &icons::MEMORY,
            Tab::Settings => &icons::SETTINGS,
        }
    }

    fn mark(self, on: bool) -> &'static rune::Icon {
        match self {
            Tab::Chat if on => &icons::CHAT_ON,
            Tab::Models if on => &icons::MODELS_ON,
            Tab::Memory if on => &icons::MEMORY_ON,
            Tab::Settings if on => &icons::SETTINGS_ON,
            _ => self.glyph(),
        }
    }
}

pub enum Sheet {
    Palette,
    History,
    Switcher,
    Filters,
    Pages,
    Translate,
    Notes,
    Chat(String),
    Project(String),
    Model(Box<ModelInfo>),
    DeleteModel(Box<ModelInfo>),
    Rival(usize),
    Nudge(crate::nudges::Nudge),
    Bench,
    Book,
    Shares,
    Share,
}

#[derive(Clone, Copy, Default)]
pub struct Disk {
    pub models: u64,
    pub partial: u64,
    pub update: u64,
}

struct Notice {
    message: String,
    permissions: Option<Vec<(DevicePerm, bool)>>,
}

pub struct App {
    pub state: SharedState,
    pub chat: Chat,
    pub library: Library,
    pub hub: crate::models::Hub,
    pub sight: crate::models::sight::Sight,
    pub recall: crate::meaning::Recall,
    pub tab: Tab,
    pub composer: TextEdit,
    pub extras: composer::Extras,
    later: composer::Later,
    pub compare: crate::compare::Compare,
    pub versus: TextEdit,
    pub search: TextEdit,
    pub memory_input: TextEdit,
    pub palette: TextEdit,
    pub palette_at: usize,
    pub menu: Option<(u64, f32, f32)>,
    pub chat_menu: Option<(String, f32, f32)>,
    pub history_swipe: SwipeState<String>,
    pub history_search: rune::TextEdit,
    pub naming: chats::Naming,
    gone: Option<chats::Gone>,
    pub project: projects::Page,
    pub folded: HashSet<String>,
    pub rewriting: TextEdit,
    pub editing: Option<u64>,
    pub reasked: Option<(u64, usize)>,
    zoom: AtomicU32,
    pub drawer: SheetState,
    pub footer_height: f32,
    pub memory_swipe: SwipeState<String>,
    pub dropping: bool,
    images: OnceLock<ImageCache>,
    math: rune_kit::math::Client,
    pictures: Mutex<HashMap<String, Image>>,
    awaited: Mutex<Vec<Image>>,
    glimpses: glimpse::Glimpses,
    settled: bool,
    writing: bool,
    pub notes: notes::Notes,
    pub suggest: Suggestions,
    pub ahead: Lookout,
    pub follow: FollowUps,
    pub viewer: Option<viewer::Viewer>,
    pub pages: pages::Pages,
    pub voice: crate::voice::Voice,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub panel: Mutex<Option<panel::Shown>>,
    pub browser: browse::Browser,
    pub meter: crate::meter::Meter,
    system_dark: AtomicBool,
    bars: AtomicU8,
    tool_cache: Mutex<HashMap<String, bool>>,
    pub checked: HashSet<String>,
    pub picks: HashMap<String, usize>,
    pub timers: crate::timers::Timers,
    pub setting: Option<settings::Page>,
    pub setting_search: TextEdit,
    pub unfolded: Option<&'static str>,
    pub rule: Option<settings::RuleForm>,
    pub turned: f32,
    pub split: AtomicBool,
    pub coffee: u32,
    pub draft: Option<settings::Draft>,
    pub safe: settings::Safe,
    pub services: settings::Services,
    pub shelf: settings::Shelf,
    pub clouds: settings::Clouds,
    pub devices: settings::Devices,
    pub personal: settings::Personalize,
    pub desk: papers::Desk,
    reminder: nudges::Reminder,
    #[cfg(target_os = "android")]
    pub standing: crate::platform::assist::Standing,
    #[cfg(target_os = "android")]
    stood: Option<Instant>,
    pub values: HashMap<String, String>,
    pub fields: HashMap<String, TextEdit>,
    blank: TextEdit,
    pub sheet: Option<Sheet>,
    pub toast: Option<(String, Instant)>,
    pub copied: Option<(u64, Instant)>,
    pub permissions: Vec<(DevicePerm, bool)>,
    pub disk: Disk,
    notices: Arc<Mutex<Vec<Notice>>>,
    waker: Arc<OnceLock<Waker>>,
    pub frozen: bool,
    pub update: Updater,
    pub login: Arc<AtomicBool>,
    splash: Option<Instant>,
    side: f32,
    placed: Option<(desktop::Frame, Instant)>,
    picked: Arc<Mutex<Vec<Picked>>>,
    ran: Ran,
    pub bench: bench::Bench,
    pub book: book::Book,
    pub shares: shares::Shares,
    running: Arc<AtomicBool>,
}

impl App {
    fn new(state: SharedState, frozen: bool) -> Self {
        let chat = Chat::restore(&state);
        let personal = settings::Personalize::of(&state.read().personal.profile);
        let mut app = Self {
            state,
            personal,
            desk: Default::default(),
            reminder: Default::default(),
            chat,
            library: Library::default(),
            hub: Default::default(),
            sight: Default::default(),
            recall: Default::default(),
            tab: Tab::Chat,
            composer: TextEdit::new(""),
            extras: composer::Extras::default(),
            later: Default::default(),
            compare: Default::default(),
            versus: TextEdit::new(""),
            search: TextEdit::new(""),
            memory_input: TextEdit::new(""),
            palette: TextEdit::new(""),
            palette_at: 0,
            menu: None,
            chat_menu: None,
            history_swipe: SwipeState::new(),
            history_search: rune::TextEdit::default(),
            naming: Default::default(),
            gone: None,
            project: Default::default(),
            folded: HashSet::new(),
            rewriting: TextEdit::new(""),
            editing: None,
            reasked: None,
            zoom: AtomicU32::new(if cfg!(target_os = "android") { 0 } else { 100 }),
            drawer: open_drawer(DRAWER),
            footer_height: 70.0,
            memory_swipe: SwipeState::new(),
            dropping: false,
            images: OnceLock::new(),
            math: rune_kit::math::Client::default(),
            pictures: Mutex::default(),
            awaited: Mutex::default(),
            glimpses: glimpse::Glimpses::default(),
            writing: false,
            settled: false,
            notes: notes::Notes::default(),
            suggest: Suggestions::default(),
            ahead: Lookout::default(),
            follow: FollowUps::default(),
            viewer: None,
            pages: pages::Pages::default(),
            voice: Default::default(),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            panel: Mutex::default(),
            browser: browse::Browser::default(),
            meter: Default::default(),
            system_dark: AtomicBool::new(true),
            bars: AtomicU8::new(0),
            tool_cache: Mutex::default(),
            checked: HashSet::new(),
            picks: HashMap::new(),
            timers: crate::timers::Timers::default(),
            setting: None,
            setting_search: TextEdit::new(""),
            unfolded: None,
            rule: None,
            turned: 0.0,
            split: AtomicBool::new(false),
            coffee: crate::support::AMOUNTS[1],
            draft: None,
            safe: Default::default(),
            services: Default::default(),
            shelf: Default::default(),
            clouds: Default::default(),
            devices: Default::default(),
            #[cfg(target_os = "android")]
            standing: Default::default(),
            #[cfg(target_os = "android")]
            stood: None,
            values: HashMap::new(),
            fields: HashMap::new(),
            blank: TextEdit::new(""),
            sheet: None,
            toast: None,
            copied: None,
            permissions: DevicePerm::HERE.iter().map(|&p| (p, false)).collect(),
            disk: Disk::default(),
            notices: Arc::default(),
            waker: Arc::default(),
            frozen,
            update: Updater::default(),
            login: Arc::default(),
            side: 1.0,
            splash: (!MOBILE && !frozen).then(|| Instant::now() + SPLASH),
            placed: None,
            picked: Arc::default(),
            ran: Ran::default(),
            bench: bench::Bench::default(),
            book: book::Book::default(),
            shares: shares::Shares::default(),
            running: Arc::default(),
        };
        if !frozen {
            app.refresh_disk();
            crate::update::tidy();
            crate::agent::prepare(&app.state);
            crate::browse::listen(app.wake());
            crate::mcp::listen(app.wake());
            crate::cloud::listen(app.wake());
            crate::link::listen(app.wake());
            tools::redraw_with(app.wake());
            let _ = crate::link::sync(&app.state);
        }
        app
    }

    pub fn keep_routines(&self) {
        crate::routines::keep::begin(&self.state, self.wake());
    }

    pub fn wake(&self) -> Wake {
        let waker = self.waker.clone();
        Arc::new(move || {
            if let Some(waker) = waker.get() {
                waker();
            }
        })
    }

    pub fn pal(&self) -> Pal {
        Pal::new(self.dark())
    }

    pub fn dark(&self) -> bool {
        let state = self.state.read();
        if state.settings.follow_system {
            self.system_dark.load(Ordering::Relaxed)
        } else {
            state.settings.dark_mode
        }
    }

    fn scheme(&self) -> ColorScheme {
        let state = self.state.read();
        match (state.settings.follow_system, state.settings.dark_mode) {
            (true, _) => ColorScheme::System,
            (false, true) => ColorScheme::Dark,
            (false, false) => ColorScheme::Light,
        }
    }

    pub fn set_theme(&mut self, follow_system: bool, dark: bool, tx: &mut Tx) {
        {
            let mut state = self.state.write();
            state.settings.follow_system = follow_system;
            state.settings.dark_mode = dark;
            state.save_settings();
        }
        tx.set_color_scheme(self.scheme());
        self.tap(tx);
    }

    #[cfg(target_os = "android")]
    fn zoom(&self, _: &mut Cx<App>) {
        let wanted = u32::from(self.state.read().settings.size);
        if self.zoom.swap(wanted, Ordering::Relaxed) != wanted && !self.frozen {
            crate::platform::intents::text_size(wanted as f32 / 100.0, NARROWEST);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn zoom(&self, cx: &mut Cx<App>) {
        let window = cx.window_size().0 * self.zoomed();
        let wanted = f32::from(self.state.read().settings.size) / 100.0;
        let zoom = wanted.min((window / NARROWEST).max(1.0));
        self.zoom.store((zoom * 100.0).round() as u32, Ordering::Relaxed);
        cx.zoom(self.zoomed());
    }

    #[cfg(not(target_os = "android"))]
    pub fn zoomed(&self) -> f32 {
        self.zoom.load(Ordering::Relaxed) as f32 / 100.0
    }

    fn sync_bars(&self) {
        let dark = self.dark();
        let wanted = if dark { 1 } else { 2 };
        if self.bars.swap(wanted, Ordering::Relaxed) != wanted && !self.frozen {
            tools::set_system_bars(dark);
        }
    }

    pub fn hour(&self) -> u32 {
        if self.frozen {
            21
        } else {
            chrono::Local::now().hour()
        }
    }

    pub fn say(&mut self, message: impl Into<String>, tx: &mut Tx) {
        let message = message.into();
        let shown = Duration::from_millis(55 * message.chars().count() as u64)
            .clamp(TOAST, Duration::from_secs(5));
        self.toast = Some((message, Instant::now() + shown));
        tx.wake_after(shown);
    }

    pub fn tap(&self, tx: &mut Tx) {
        if self.state.read().settings.haptics {
            tx.haptic(Haptic::Selection);
        }
    }

    pub fn refresh_disk(&mut self) {
        let (models, partial) = crate::models::models_disk_usage();
        self.disk = Disk { models, partial, update: crate::update::kept() };
        self.measure_benches();
    }

    pub fn go(&mut self, tab: Tab, tx: &mut Tx) {
        let place = |tab: Tab| Tab::ALL.iter().position(|t| *t == tab);
        self.side = if place(tab) < place(self.tab) {
            -1.0
        } else {
            1.0
        };
        self.tab = tab;
        self.setting = None;
        self.close_compare();
        self.setting_search.clear();
        self.unfolded = None;
        self.rule = None;
        self.turned = 0.0;
        self.sheet = None;
        self.extras.open = false;
        tx.blur();
        match tab {
            Tab::Models => {
                self.hub.retry();
                tx.request_poll();
                if !self.library.synced_once && !self.frozen {
                    let wake = self.wake();
                    self.library.refresh(&self.state, wake);
                }
            }
            Tab::Settings if !self.frozen => {
                self.refresh_disk();
                self.state.write().refresh_device();
                if MOBILE {
                    self.permissions = tools::check_all_permissions();
                } else {
                    self.background(|| (String::new(), Some(tools::check_all_permissions())));
                }
            }
            _ => {}
        }
    }

    #[cfg(target_os = "android")]
    fn stand(&mut self) -> bool {
        let fresh = self.stood.is_some_and(|at| at.elapsed() < Duration::from_secs(2));
        if fresh || !home::standing(self) {
            return false;
        }
        self.stood = Some(Instant::now());
        let now = crate::platform::assist::standing();
        std::mem::replace(&mut self.standing, now) != now
    }

    pub fn tools_built_in(&self) -> bool {
        let active = {
            let state = self.state.read();
            if let Some((_, model)) = state.in_cloud() {
                return model.tools;
            }
            state
                .settings
                .active_model
                .as_ref()
                .and_then(|id| state.find_model(id))
        };
        let Some(info) = active else {
            return true;
        };
        if let Some(known) = self.tool_cache.lock().get(&info.id) {
            return *known;
        }
        let path = crate::models::local_path(&info);
        if !path.exists() {
            return true;
        }
        let supported = crate::models::supports_tools(&path);
        self.tool_cache.lock().insert(info.id, supported);
        supported
    }

    fn graphics_gave_up(&mut self, tx: &mut Tx) {
        if !std::mem::take(&mut self.state.write().graphics_failed) {
            return;
        }
        self.state.read().save_settings();
        self.say("Orryn closed while using the graphics card, so the processor answers now. You can change this in Settings", tx);
    }

    pub fn flip(&mut self, change: fn(&mut crate::state::AppSettings), tx: &mut Tx) {
        {
            let mut state = self.state.write();
            change(&mut state.settings);
            state.save_settings();
        }
        self.tap(tx);
    }

    pub fn open_palette(&mut self, tx: &mut Tx) {
        self.palette.clear();
        self.palette_at = 0;
        self.sheet = Some(Sheet::Palette);
        tx.focus("palette-field", false);
    }

    pub fn toggle_web(&mut self, tx: &mut Tx) {
        let on = {
            let mut state = self.state.write();
            state.settings.web_search = !state.settings.web_search;
            state.save_settings();
            state.settings.web_search
        };
        self.say(
            if on {
                "Web search on: questions may be sent to the web"
            } else {
                "Web search off"
            },
            tx,
        );
    }

    pub fn attach_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        self.dropping = false;
        if let Some(project) = self.open_page() {
            return self.add_papers(&project, paths.to_vec(), tx);
        }
        let photos: Vec<&PathBuf> = paths.iter().filter(|path| crate::photo::is_photo_file(path)).collect();
        if !photos.is_empty() {
            for path in photos.into_iter().take(crate::photo::MOST) {
                self.attach_file(path, tx);
            }
            return;
        }
        let Some(path) = paths.first() else {
            return;
        };
        if !MOBILE
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
        {
            self.go(Tab::Models, tx);
            let wake = self.wake();
            self.library.import(path.clone(), wake);
            return;
        }
        self.attach_file(path, tx);
    }

    fn attach_file(&mut self, path: &std::path::Path, tx: &mut Tx) {
        let name = path
            .file_name()
            .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let path = path.to_path_buf();
        self.read_attachment(name, tx, move || crate::documents::attached(&path));
    }

    fn read_attachment(
        &mut self,
        name: String,
        tx: &mut Tx,
        read: impl FnOnce() -> Result<Attached, String> + Send + 'static,
    ) {
        self.read_file(None, name, tx, read);
    }

    fn read_paper(
        &mut self,
        project: &str,
        name: String,
        tx: &mut Tx,
        read: impl FnOnce() -> Result<Attached, String> + Send + 'static,
    ) {
        self.read_file(Some(project.to_string()), name, tx, read);
    }

    fn read_file(
        &mut self,
        project: Option<String>,
        name: String,
        tx: &mut Tx,
        read: impl FnOnce() -> Result<Attached, String> + Send + 'static,
    ) {
        self.say(format!("Reading {name}…"), tx);
        let (picked, wake) = (self.picked.clone(), self.wake());
        std::thread::spawn(move || {
            let found = read();
            picked.lock().push(Picked { project, name, found });
            wake();
        });
    }

    fn attach_text(&mut self, name: String, text: String, tx: &mut Tx) {
        self.toast = None;
        crate::meaning::shared().read_ahead(&text);
        self.chat.attachment = Some((name, text));
        self.go(Tab::Chat, tx);
        tx.focus("composer", false);
    }

    pub fn picture(&self, key: &str, bytes: &Arc<[u8]>) -> Option<Image> {
        let cache = self.images.get()?;
        let mut pictures = self.pictures.lock();
        if let Some(image) = pictures.get(key) {
            return Some(image.clone());
        }
        let image = cache.load(bytes.clone());
        if !image.is_ready() {
            self.awaited.lock().push(image.clone());
        }
        pictures.insert(key.to_string(), image.clone());
        Some(image)
    }

    pub fn pictures_shown(&self) -> bool {
        self.glimpses.ready() && self.awaited.lock().is_empty()
    }

    fn pictures_arrived(&self) -> bool {
        let mut awaited = self.awaited.lock();
        let before = awaited.len();
        awaited.retain(|image| !image.is_ready());
        awaited.len() < before
    }

    pub fn send(&mut self, prompt: String, tx: &mut Tx) {
        self.sent(prompt, tx);
    }

    fn sent(&mut self, prompt: String, tx: &mut Tx) -> bool {
        if self.chat.pending() {
            let wake = self.wake();
            let sent = self.chat.send(&prompt, &self.state, wake);
            if sent {
                self.tap(tx);
                tx.scroll_to_bottom("transcript");
            } else {
                self.say("Send this when Orryn is done, or stop it first", tx);
            }
            return sent;
        }
        if let Some(why) = self.unseen() {
            self.say(why, tx);
            return false;
        }
        let routine = crate::routines::called(&self.state.read().settings.routines, &prompt).map(|one| one.ask.clone());
        let prompt = routine.unwrap_or(prompt);
        if !self.state.read().settings.web_search {
            if crate::web::wants_image(&prompt) {
                self.say("Turn on Web search in Settings to see pictures", tx);
            } else if !crate::reader::urls_in(&prompt).is_empty() {
                self.say("Turn on Web search in Settings to read links", tx);
            }
        }
        self.suggest.stop();
        self.ahead.stop();
        self.follow.stop();
        self.compare.stop();
        if let Some((name, text)) = self.app_note() {
            self.chat.look(name, text);
        }
        let wake = self.wake();
        let sent = self.chat.send(&prompt, &self.state, wake);
        if sent {
            self.tap(tx);
            tx.scroll_to_bottom("transcript");
        }
        sent
    }

    pub fn send_composer(&mut self, tx: &mut Tx) {
        if self.composer.text.trim().is_empty() && self.chat.photos.is_empty() {
            return;
        }
        if let Some(why) = self.unseen() {
            return self.say(why, tx);
        }
        let prompt = self.composer.text.clone();
        if !self.keep_for_later(tx) && !self.sent(prompt, tx) {
            return;
        }
        self.composer.clear();
        self.extras = composer::Extras::default();
        if MOBILE {
            tx.blur();
        }
    }

    fn leave_chat(&mut self) {
        browse::close();
        self.editing = None;
        self.reasked = None;
        self.follow.stop();
        self.checked.clear();
        self.picks.clear();
        self.values.clear();
        self.fields.clear();
        self.glimpses.clear();
    }

    pub fn new_chat(&mut self, tx: &mut Tx) {
        self.leave_chat();
        self.voice.reply = None;
        self.chat.new_session(&self.state);
        self.go(Tab::Chat, tx);
        tx.request_poll();
    }

    pub fn open_session(&mut self, id: &str, tx: &mut Tx) {
        self.leave_chat();
        self.chat.open_session(id, &self.state);
        self.go(Tab::Chat, tx);
        tx.scroll_to_bottom("transcript");
    }

    pub fn branch_chat(&mut self, id: u64, tx: &mut Tx) {
        if self.chat.pending() {
            return;
        }
        self.leave_chat();
        let words = self.chat.branch(id, &self.state);
        self.go(Tab::Chat, tx);
        self.tap(tx);
        if words.is_some() || !MOBILE {
            tx.focus("composer", false);
        }
        if let Some(words) = words {
            self.composer = rune::TextEdit::new(words);
            self.composer.set_caret(self.composer.text.len());
        }
        tx.scroll_to_bottom("transcript");
    }

    pub fn select_model(&mut self, id: crate::models::ModelId, tx: &mut Tx) {
        self.library.activate(id, &self.state);
        self.sheet = None;
        self.tap(tx);
    }

    pub fn background(
        &self,
        work: impl FnOnce() -> (String, Option<Vec<(DevicePerm, bool)>>) + Send + 'static,
    ) {
        let notices = self.notices.clone();
        let wake = self.wake();
        let _ = std::thread::Builder::new()
            .name("orryn-action".into())
            .spawn(move || {
                let (message, permissions) = work();
                notices.lock().push(Notice {
                    message,
                    permissions,
                });
                wake();
            });
    }

    pub fn grant(&mut self, perm: DevicePerm, tx: &mut Tx) {
        self.say(format!("Requesting {}…", perm.label()), tx);
        let (notices, wake) = (self.notices.clone(), self.wake());
        std::thread::spawn(move || {
            let tell = |message: String| {
                let permissions = Some(tools::check_all_permissions());
                notices.lock().push(Notice {
                    message,
                    permissions,
                });
                wake();
            };
            let name = perm.label();
            let refused = !MOBILE && tools::permission_refused(perm);
            if tools::request_permission(perm) {
                tell(format!("{name} allowed"));
                return;
            }
            let asked = perm == DevicePerm::Control;
            if !asked && !(refused && tools::open_system(perm.key())) {
                tell(format!("{name} not allowed"));
                return;
            }
            tell(format!("Switch on {name} for Orryn in System Settings"));
            for _ in 0..90 {
                std::thread::sleep(Duration::from_secs(1));
                if tools::check_permission(perm) {
                    tell(format!("{name} allowed"));
                    return;
                }
            }
        });
    }

    pub fn grant_all(&mut self, tx: &mut Tx) {
        self.say("Requesting device permissions…", tx);
        self.background(|| {
            let all = tools::request_all_permissions();
            let granted = all.iter().filter(|(_, ok)| *ok).count();
            (
                format!("{granted}/{} permissions allowed", all.len()),
                Some(all),
            )
        });
    }

    fn run_command(&mut self, command: String, tx: &mut Tx) {
        if self.chat.pending() || self.running.swap(true, Ordering::AcqRel) {
            self.say("Wait for the current task to finish", tx);
            return;
        }
        self.say("Running the command…", tx);
        let (ran, running, wake) = (self.ran.clone(), self.running.clone(), self.wake());
        let session = self.chat.session_id.clone();
        let settings = self.state.read().settings.clone();
        std::thread::spawn(move || {
            let (message, changed) = tools::run_command(&command, &settings);
            *ran.lock() = Some((session, message, changed));
            running.store(false, Ordering::Release);
            wake();
        });
    }

    fn with_file(&self, path: String, work: impl FnOnce(&str) -> Result<String, String> + Send + 'static) {
        let chat = self.chat.session_id.clone();
        self.background(move || {
            let _bench = crate::bench::of(Some(&chat), false);
            let (Ok(message) | Err(message)) = work(&path);
            (message, None)
        });
    }

    pub fn card_action(&mut self, action: GenUiAction, tx: &mut Tx) {
        let report = |app: &mut App, outcome: Result<String, String>, tx: &mut Tx| {
            let (Ok(message) | Err(message)) = outcome;
            app.say(message, tx);
        };
        match action {
            GenUiAction::ToggleCheck(id) => {
                if !self.checked.remove(&id) {
                    self.checked.insert(id);
                }
                self.tap(tx);
            }
            GenUiAction::SelectTab(group, index) => {
                self.picks.insert(group, index);
                self.tap(tx);
            }
            GenUiAction::CopyText(text) => {
                tx.copy(text);
                self.say("Copied to clipboard", tx);
            }
            GenUiAction::SaveMemory(text) => {
                let clean = text.trim();
                if !clean.is_empty() {
                    let saved = self.state.write().add_memory(clean);
                    match saved {
                        Ok(()) => self.say("Saved to Memory Vault", tx),
                        Err(err) => self.say(format!("Not saved: {err}"), tx),
                    }
                }
            }
            GenUiAction::SendPrompt(prompt) => self.send(prompt, tx),
            GenUiAction::SetValue(key, value) => {
                self.fields.remove(&key);
                self.values.insert(key, value);
                self.tap(tx);
            }
            GenUiAction::ViewPictures(items, at) => {
                self.viewer = Some(viewer::Viewer::new(items, at));
                tx.blur();
            }
            GenUiAction::OpenUrl(url) => match tools::open_url(&url) {
                Ok(message) => self.say(message, tx),
                Err(_) => {
                    tx.copy(url);
                    self.say("Copied link", tx);
                }
            },
            GenUiAction::KeepFile { path } => self.keep_file(&path, tx),
            GenUiAction::OpenFile { path, .. } if crate::personal::papers::kept(&path) => {
                let title = path.trim_start_matches(crate::personal::papers::KEPT);
                let id = self.state.read().personal.kept(title).map(|paper| paper.id.clone());
                match id {
                    Some(id) => self.open_paper(&id, tx),
                    None => self.say(format!("{title} is not saved on this device"), tx),
                }
            }
            GenUiAction::OpenFile { path, on } => {
                let near = on.is_empty() || std::path::Path::new(&path).exists();
                if crate::place::elsewhere(&path) || !near {
                    let on = if on.is_empty() { "the device it is on".into() } else { on };
                    self.send(format!("Open this file on {on}: {path}"), tx);
                } else if crate::files::is_notebook(std::path::Path::new(&path)) {
                    self.open_book(path, tx);
                } else {
                    self.with_file(path, |path| crate::files::open(path).map(|name| format!("Opened {name}")));
                }
            }
            GenUiAction::OpenFolder(path) => self.with_file(path, |path| crate::files::open_folder(path).map(|name| format!("Opened {name}"))),
            #[cfg(any(target_os = "android", target_os = "ios"))]
            GenUiAction::SendFile(path) => self.with_file(path, crate::files::send),
            GenUiAction::DialPhone(number) => report(self, tools::dial_phone(&number), tx),
            GenUiAction::SendSms(number, body) => {
                report(self, tools::compose_sms(&number, &body), tx)
            }
            GenUiAction::SendEmail(to, subject, body) => {
                report(self, tools::compose_email(&to, &subject, &body), tx)
            }
            GenUiAction::ShareText(text) => {
                if MOBILE {
                    report(self, tools::share_text(&text, None), tx);
                } else {
                    tx.copy(text);
                    self.say("Copied to share", tx);
                }
            }
            GenUiAction::GrantPermission(perm) => self.grant(perm, tx),
            GenUiAction::GrantAllPermissions => self.grant_all(tx),
            GenUiAction::RunCommand(command) => self.run_command(command, tx),
            GenUiAction::Undo(saved) => {
                let (title, sub) = crate::files::told(&crate::files::undo(&saved));
                self.say(if sub.is_empty() { title } else { format!("{title}. {sub}") }, tx);
            }
            GenUiAction::Redo(saved) => {
                let (title, sub) = crate::files::told_again(&crate::files::redo(&saved));
                self.say(if sub.is_empty() { title } else { format!("{title}. {sub}") }, tx);
            }
            GenUiAction::KeepTrial { name, picked } => self.keep_trial(name, picked, tx),
            GenUiAction::ClearTrial { name, from } => self.clear_trial(name, from, tx),
            GenUiAction::StopCommand(key) => {
                tools::stop_command(&key);
                self.say("Stopping the command…", tx);
            }
            GenUiAction::WriteFile { path, text } => {
                report(self, crate::files::write(&path, &text), tx)
            }
            GenUiAction::CreateCalendarEvent {
                title,
                start_ms,
                end_ms,
                location,
                notes,
            } => {
                self.say("Saving to Calendar…", tx);
                self.background(move || {
                    let outcome =
                        tools::create_calendar_event(&title, start_ms, end_ms, &location, &notes);
                    let (Ok(message) | Err(message)) = outcome;
                    (message, None)
                });
            }
            GenUiAction::TriggerReminder {
                title,
                body,
                design,
            } => {
                crate::notify::designed(&design.map_or_else(
                    || crate::notify::Design {
                        title,
                        body,
                        ..Default::default()
                    },
                    |design| *design,
                ));
                self.say("Reminder notification sent", tx);
            }
        }
    }

    fn suggest_follow_ups(&mut self) {
        if !self.state.read().settings.follow_ups {
            return;
        }
        let mut latest = self.chat.messages.iter().rev();
        let (Some(reply), Some(question)) = (latest.next(), latest.find(|m| m.user)) else {
            return;
        };
        if reply.user
            || reply.speed_tag.is_none()
            || crate::surface::has_page(crate::reasoning::answer(&reply.body))
        {
            return;
        }
        let wake = self.wake();
        self.follow.start(
            (&self.chat.session_id, reply.id),
            &question.body,
            crate::reasoning::answer(&reply.body),
            &self.state,
            wake,
        );
    }

    pub fn spoken_timers(&self) -> Vec<crate::timers::Timer> {
        let mine = |timer: &&crate::timers::Timer| timer.id.starts_with(voice::SPOKEN);
        self.timers.all.iter().filter(mine).cloned().collect()
    }

    fn ring_timers(&mut self, tx: &mut Tx) -> bool {
        let now = crate::timers::now();
        let done = self.timers.due(now);
        for timer in &done {
            let next = timer.then.first().map(|part| format!(". {} starts now", part.name)).unwrap_or_default();
            crate::notify::alert("Time is up", &format!("{}{next}", timer.name));
            tx.haptic(Haptic::Notify(rune::HapticOutcome::Success));
            self.say(format!("Time is up: {}{next}", timer.name), tx);
        }
        let next = self.timers.wake(now);
        if let Some(next) = next {
            tx.wake_after(next);
        }
        next.is_some() || !done.is_empty()
    }

    fn poll(&mut self, tx: &mut Tx) -> bool {
        if !self.settled && !self.frozen && !crate::routines::wake::quiet() {
            self.settled = true;
            #[cfg(target_os = "android")]
            self.keep_routines();
            tx.set_color_scheme(self.scheme());
            tx.scroll_to_bottom("transcript");
            if self.chat.resumable() {
                let wake = self.wake();
                self.chat.resume(&self.state, wake);
            }
            if self.state.read().settings.download_resume {
                let wake = self.wake();
                self.library.resume_paused(&self.state, &wake);
            }
            if !MOBILE {
                self.read_login();
            }
            let (look, alone) = {
                let settings = &self.state.read().settings;
                (settings.check_updates, settings.auto_update)
            };
            if look {
                self.update.check(true, alone, self.wake());
                crate::update::watch(true, alone);
            }
            crate::update::ready(self.wake());
            self.learn_chats();
            self.recover_notes(tx);
            self.tidy_benches();
            self.graphics_gave_up(tx);
        }
        if !self.frozen && crate::update::wanted() {
            self.update_wanted(tx);
        }
        if self.chat.pending() {
            tx.wake_after(Duration::from_millis(100));
        }
        #[cfg(target_os = "android")]
        if let Some(wanted) = crate::helper::wanted(|| self.wake()) {
            self.sheet = None;
            if !wanted.chat.is_empty() && wanted.chat != self.chat.session_id {
                self.chat.open_session(&wanted.chat, &self.state);
            }
            self.go(Tab::Chat, tx);
            tx.scroll_to_bottom("transcript");
            if wanted.talk {
                self.voice_talk(tx);
            }
        }
        let writing = !self.composer.text.is_empty();
        if writing && !self.writing && !self.frozen {
            crate::agent::prepare(&self.state);
        }
        self.writing = writing;
        let streaming = self.chat.pending();
        let mut changed = self.chat.catch_up(&self.state);
        changed |= self.chat.sync(&self.state);
        changed |= self.math.changed();
        changed |= self.pictures_arrived();
        changed |= self.drive_voice(tx);
        changed |= !self.frozen && self.follow_notes(tx);
        if streaming && !self.chat.pending() {
            tx.haptic(Haptic::Notify(rune::HapticOutcome::Success));
            self.suggest_follow_ups();
            self.learn_chats();
            crate::link::share::hurry();
        }
        changed |= self.ask_next(streaming, tx);
        changed |= self.follow.changed();
        changed |= self.ring_timers(tx);
        changed |= self.sync_pages(tx);
        changed |= !self.frozen && self.browser.sync(tx);
        if !self.frozen && self.tab == Tab::Chat && self.state.read().settings.show_usage {
            if !MOBILE || self.chat.pending() {
                self.meter.watch(self.chat.pending(), self.wake());
            }
            changed |= self.meter.changed();
        }

        let wake = self.wake();
        self.library.search_typed(false, &self.state, wake);
        let downloads = self.library.active_downloads();
        changed |= self.library.sync(&self.state);
        if self.library.downloading().is_some() {
            tx.wake_after(Duration::from_millis(200));
        }
        if self.library.active_downloads() < downloads {
            self.refresh_disk();
        }

        if !self.frozen && (self.tab == Tab::Models || matches!(self.sheet, Some(Sheet::Switcher)))
        {
            let wake = self.wake();
            for model in self.library.filtered(&self.state).iter().take(60) {
                self.hub.want(&model.repo, &wake);
            }
            for model in downloaded(self) {
                self.hub.want(&model.repo, &wake);
            }
        }
        if !self.frozen
            && let Some(Sheet::Model(info)) = &self.sheet
        {
            let (repo, wake) = (info.repo.clone(), self.wake());
            self.hub.want(&repo, &wake);
            self.hub.want_readme(&repo, &wake);
        }
        changed |= self.hub.changed();
        changed |= self.watch_sight(tx);
        changed |= self.watch_recall(tx);

        if !self.frozen && self.tab == Tab::Chat && self.chat.messages.is_empty() {
            let wake = self.wake();
            self.suggest.want(&self.chat.session_id, &self.state, wake.clone());
            self.ahead.want(&self.chat.session_id, !self.suggest.running(), &self.state, wake);
        }
        changed |= self.suggest.changed() | self.ahead.changed();
        changed |= self.compare.changed();
        if self.update.changed() {
            changed = true;
            if self.update.at_rest() {
                self.refresh_disk();
            }
        }
        changed |= self.keep_notes(false);
        changed |= self.watch_clouds(tx);
        changed |= self.watch_devices(tx);
        changed |= self.watch_personal(tx) | self.watch_desk(tx);
        changed |= !self.frozen && self.watch_bench(tx);
        changed |= self.book_arrived();
        changed |= self.share_arrived(tx);
        changed |= self.watch_nudges(tx);
        if !self.frozen
            && let Some(left) = crate::link::share::tend(&self.state)
        {
            tx.wake_after(left);
        }
        changed |= crate::mcp::changed() | self.services.found.changed() | self.shelf.changed();

        self.save_frame(tx);
        if let Some(until) = self.splash {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.splash = None;
                changed = true;
            } else {
                tx.wake_after(left);
            }
        }

        let picked = std::mem::take(&mut *self.picked.lock());
        for Picked { project, name, found } in picked {
            match (found, project) {
                (Ok(found), Some(project)) => self.keep_paper(&project, &name, found, tx),
                (Ok(Attached::Text(text)), None) => self.attach_text(name, text, tx),
                (Ok(Attached::Photo(bytes)), None) => self.attach_photo(name, bytes, tx),
                (Err(error), _) => self.say(error, tx),
            }
            changed = true;
        }

        let ran = if self.chat.pending() {
            None
        } else {
            self.ran
                .lock()
                .take_if(|(session, ..)| *session == self.chat.session_id)
        };
        if let Some((_, message, changed_files)) = ran {
            self.suggest.stop();
            self.ahead.stop();
            self.follow.stop();
            let wake = self.wake();
            self.chat.changed = changed_files;
            if self.chat.send(&message, &self.state, wake) {
                tx.scroll_to_bottom("transcript");
            }
            changed = true;
        }

        let notices = std::mem::take(&mut *self.notices.lock());
        for notice in notices {
            if let Some(permissions) = notice.permissions {
                self.permissions = permissions;
            }
            #[cfg(target_os = "android")]
            {
                self.stood = None;
            }
            if !notice.message.is_empty() {
                self.say(notice.message, tx);
            }
            changed = true;
        }

        #[cfg(target_os = "android")]
        {
            changed |= self.stand();
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.toast = None;
            changed = true;
        }
        changed |= self.watch_gone();
        if self
            .copied
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= TOAST)
        {
            self.copied = None;
            changed = true;
        }
        changed
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            Key::Escape if self.voice.open => {
                self.close_voice(tx);
                true
            }
            Key::Escape => {
                if self.viewer.take().is_some()
                    || self.editing.take().is_some()
                    || self.menu.take().is_some()
                    || self.chat_menu.take().is_some()
                    || self.sheet.take().is_some()
                    || self.tab == Tab::Chat && self.leave_extras()
                    || self.tab == Tab::Chat && self.browser.tuck()
                {
                    true
                } else if self.close_compare() || self.tab == Tab::Settings && self.close_setting() {
                    true
                } else if self.tab != Tab::Chat {
                    self.go(Tab::Chat, tx);
                    true
                } else {
                    false
                }
            }
            Key::Command('k') => {
                self.open_palette(tx);
                true
            }
            Key::Command('b') if !MOBILE => {
                self.toggle_sidebar(tx);
                true
            }
            Key::Command('n') => {
                self.new_chat(tx);
                true
            }
            Key::Command('h') if self.tab == Tab::Chat => {
                self.sheet = Some(Sheet::History);
                true
            }
            Key::Command(c @ '1'..='4') => {
                let index = c as usize - '1' as usize;
                self.go(Tab::ALL[index], tx);
                true
            }
            Key::Text(_) if self.tab == Tab::Chat && self.composer.text.is_empty() => self.answer_by_number(event, tx),
            _ => false,
        }
    }
}

const DRAWER: f32 = 0.5;

fn open_drawer(share: f32) -> SheetState {
    let mut drawer = SheetState::with_config(SheetConfig::default().medium_fraction(share));
    let _ = drawer.open();
    drawer
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub wide: bool,
    pub width: f32,
    pub content_w: f32,
    pub height: f32,
    pub touch: bool,
    pub under_bar: f32,
    pub over_dock: f32,
    pub margin: f32,
    pub strip: bool,
}

pub fn toast_line(app: &App, pal: &Pal, width: f32) -> Option<El> {
    if app.sheet.is_some() {
        return None;
    }
    let (message, _) = app.toast.as_ref()?;
    Some(
        row()
            .key("toast")
            .w(width)
            .min_h(34.0)
            .px(14.0)
            .py(6.0)
            .gap(9.0)
            .radius(17.0)
            .center_y()
            .fill(pal.raised)
            .border(1.0, pal.border)
            .role("status")
            .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
            .on_press(|app: &mut App| app.toast = None)
            .child(logo::mark(pal, "toast-mark", 14.0, false))
            .child(
                label(message.clone(), 13.0, pal.secondary)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            )
            .children(chats::button_back(app, pal)),
    )
}

fn view(app: &App, cx: &mut Cx<App>) -> El {
    app.system_dark.store(cx.system_dark(), Ordering::Relaxed);
    app.sync_bars();
    let pal = app.pal();
    let kit = pal.kit();
    crate::screen::show::calm(cx.system_reduced_motion());
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if app.frozen && crate::screen::show::view().0.mode != crate::screen::show::Mode::Rest {
        let (wide, high) = cx.window_size();
        return el().w_full().h_full().fill(pal.border).child(work::still([wide, high]));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if app.frozen && app.voice.floating {
        let card = panel::still(app);
        let above = if cfg!(target_os = "macos") { 0.0 } else { 24.0 };
        return col().w_full().h_full().fill(pal.border).items_center().pt(above).child(card);
    }
    app.zoom(cx);
    let (width, full_height) = cx.window_size();
    let chrome = cx.chrome_insets();
    let bar = chrome.height;
    let height = full_height - bar;
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let wide = width >= WIDE_AT && height >= SHORT;
    let rail = !wide && width > height && width >= 560.0;
    let nav_w = if wide {
        let slim = app.state.read().settings.slim_sidebar;
        (if slim { SLIM_W } else { SIDEBAR_W }) + 8.0
    } else if rail {
        RAIL_W
    } else {
        0.0
    };
    let room_w = width - left - right - nav_w;
    let browser = browse::place(app, room_w, wide || rail);
    let content_w = match browser {
        browse::Place::Beside(taken) => room_w - taken,
        _ => room_w,
    };
    let typing = rail && keyboard > 0.0;
    let warning = app.state.read().storage_warning.clone();
    let over = browser == browse::Place::Over;
    let noting = notes::strip(app, &pal).filter(|_| !typing);
    let glass = !wide && !typing && warning.is_none() && noting.is_none() && !over;
    let layout = Layout {
        wide,
        width: width - left - right,
        content_w,
        height: height - top - bottom,
        touch: cx.touch_controls(),
        under_bar: if glass { TOP_BAR + top } else { 0.0 },
        over_dock: if !wide && !rail && keyboard <= 0.0 {
            DOCK + 4.0 + bottom.max(10.0)
        } else {
            0.0
        },
        margin: top.max(bottom).max(bar) + 8.0,
        strip: browser == browse::Place::Strip,
    };

    let page = match app.tab {
        Tab::Chat => chat::view(app, &pal, &kit, layout),
        Tab::Models if app.compare.open => compare::view(app, &pal, &kit, layout),
        Tab::Models => models::view(app, &pal, &kit, layout),
        Tab::Memory => memory::view(app, &pal, &kit, layout),
        Tab::Settings => settings::view(app, &pal, &kit, layout),
    };

    let mut main = col().grow(1.0).min_w(0.0).h_full().min_h(0.0);
    if !wide && !glass {
        main = main.pt(top);
        if !typing && !over {
            main = main.child(top_bar(app, &pal));
        }
    }
    main = main.children(noting);
    if let Some(warning) = warning {
        main = main.child(
            col()
                .w_full()
                .px(14.0)
                .py(8.0)
                .fill(pal.danger.alpha(0.14))
                .child(
                    label(warning, 12.0, pal.danger)
                        .w_full()
                        .wrap()
                        .role("alert"),
                ),
        );
    }
    app.browser.arrange(
        matches!(browser, browse::Place::Over | browse::Place::Beside(_))
            && !browse::covered(app),
    );
    let beside = match browser {
        browse::Place::Beside(taken) => Some((taken, browse::panel(app, &pal, taken, false))),
        _ => None,
    };
    let body = col()
        .key(format!("page-{}", app.tab.title()))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .transition(motion::page(app.side))
        .child(if over { browse::panel(app, &pal, content_w, true) } else { page });
    let mut stage = col().w_full().grow(1.0).min_h(0.0).child(body);
    if glass {
        stage = stage.child(
            col()
                .key("glass-bar")
                .pin(Some(0.0), Some(0.0), Some(0.0), None)
                .fill(pal.bg.alpha(0.72))
                .backdrop_blur(18.0)
                .pt(top)
                .child(top_bar(app, &pal))
                .child(theme::divider(&pal)),
        );
    }
    let toast = (app.tab != Tab::Chat)
        .then(|| toast_line(app, &pal, (content_w - 28.0).min(COLUMN)))
        .flatten();
    if !wide && !rail && !over && keyboard <= 0.0 {
        let mut floating = col()
            .key("floating-dock")
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .items_center()
            .gap(6.0);
        if let Some(toast) = toast {
            floating = floating.child(toast);
        }
        stage = stage.child(floating.child(tab_bar(app, &pal, width - left - right, bottom)));
        main = main.child(stage);
    } else {
        main = main.child(stage);
        if let Some(toast) = toast {
            main = main.child(col().w_full().items_center().py(8.0).child(toast));
        }
    }

    let shell = if wide {
        let mut shell = row()
            .w_full()
            .h_full()
            .fill(pal.surface)
            .pt(top)
            .pl(left)
            .pr(right)
            .pb(bottom.max(keyboard))
            .child(sidebar(app, &pal))
            .child(
                col()
                    .key("stage")
                    .motion(motion::MOVE)
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .pt(if bar > 0.0 { 0.0 } else { 8.0 })
                    .pb(8.0)
                    .pr(8.0)
                    .child(
                        col()
                            .key("stage-card")
                            .motion(motion::MOVE)
                            .w_full()
                            .h_full()
                            .radius(22.0)
                            .clip_rounded(22.0)
                            .fill(pal.bg)
                            .border(1.0, pal.border)
                            .child(main),
                    ),
            );
        if let Some((taken, panel)) = beside {
            shell = shell.child(
                col()
                    .key("browser-beside")
                    .w(taken)
                    .h_full()
                    .shrink()
                    .pt(if bar > 0.0 { 0.0 } else { 8.0 })
                    .pb(8.0)
                    .pr(8.0)
                    .child(
                        col()
                            .w_full()
                            .h_full()
                            .radius(22.0)
                            .clip_rounded(22.0)
                            .fill(pal.card)
                            .border(1.0, pal.border)
                            .child(panel),
                    ),
            );
        }
        shell
    } else if rail {
        let mut shell = row()
            .w_full()
            .h_full()
            .fill(pal.bg)
            .pl(left)
            .pr(right)
            .child(rail_bar(app, &pal).pt(top + 8.0))
            .child(main.pb(bottom.max(keyboard)));
        if let Some((taken, panel)) = beside {
            shell = shell.child(
                col()
                    .key("browser-beside")
                    .w(taken)
                    .h_full()
                    .shrink()
                    .pt(top)
                    .pb(bottom)
                    .child(panel),
            );
        }
        shell
    } else {
        if keyboard > 0.0 {
            main = main.pb(keyboard);
        }
        col()
            .w_full()
            .h_full()
            .fill(pal.bg)
            .pl(left)
            .pr(right)
            .child(main)
    };

    let shell = if bar > 0.0 {
        col()
            .w_full()
            .h_full()
            .fill(if wide { pal.surface } else { pal.bg })
            .child(desktop::title_bar(app, &pal, chrome))
            .child(col().w_full().grow(1.0).min_h(0.0).child(shell))
    } else {
        shell
    };

    let shell = shell
        .on_drop_files(|app: &mut App, paths, tx| app.attach_files(paths, tx))
        .on_drop_hover(|app: &mut App, over, _| app.dropping = over);

    let mut layer = Vec::new();
    let shell = chat::message_menu(app, &kit, shell, &mut layer);
    let shell = chats::session_menu(app, &kit, shell, &mut layer);
    sheets(app, &pal, &kit, cx, layout, &mut layer);
    layer.extend(pages::fullscreen(
        app,
        &pal,
        [width, full_height],
        [top.max(bar), right, bottom, left],
    ));
    layer.extend(voice::view(
        app,
        &pal,
        &kit,
        [width, full_height],
        [top.max(bar), right, bottom, left],
    ));
    layer.extend(viewer::view(
        app,
        &pal,
        &kit,
        [width, full_height],
        [top.max(bar), right, bottom, left],
    ));
    if app.dropping {
        layer.push(
            col()
                .key("drop-hint")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .fill(pal.bg.alpha(0.55))
                .backdrop_blur(14.0)
                .transition(Transition::opacity())
                .child(strong(
                    if MOBILE {
                        "Drop a photo or document to ask about it"
                    } else {
                        "Drop a photo or document to ask about it, or a GGUF model to add it"
                    },
                    16.0,
                    pal.text,
                )),
        );
    }
    if let Some((message, _)) = &app.toast
        && app.sheet.is_some()
    {
        let toast = row()
            .key("sheet-toast")
            .pin(
                Some(left + 12.0),
                Some(top + bar + if wide { 18.0 } else { 8.0 }),
                Some(right + if wide { 20.0 } else { 12.0 }),
                None,
            )
            .transition(Transition::offset(0.0, -18.0).combined(Transition::opacity()));
        let toast = if wide {
            toast.justify_end()
        } else {
            toast.justify_center()
        };
        layer.push(
            toast.child(
                row()
                    .key("toast-card")
                    .min_h(40.0)
                    .min_w(0.0)
                    .px(14.0)
                    .py(8.0)
                    .gap(10.0)
                    .radius(14.0)
                    .center_y()
                    .fill(pal.raised)
                    .border(1.0, pal.border_strong)
                    .role("status")
                    .on_press(|app: &mut App| app.toast = None)
                    .child(logo::mark(&pal, "toast-mark", 16.0, false))
                    .child(label(message.clone(), 13.0, pal.text).min_w(0.0).wrap())
                    .children(chats::button_back(app, &pal)),
            ),
        );
    }
    if app.splash.is_some() {
        layer.push(desktop::splash(&pal));
    }
    rune_kit::root(shell, layer)
}

fn engine_chip(app: &App, pal: &Pal) -> El {
    let (ready, cloud) = {
        let state = app.state.read();
        (state.engine_ready, state.in_cloud().map(|(account, model)| if account.stays(model) { &icons::DEVICES } else { &icons::CLOUD }))
    };
    let mark = if let Some(cloud) = cloud {
        icon(cloud, 14.0).color(pal.accent)
    } else {
        el().size(7.0, 7.0).radius(3.5).fill(if ready { pal.success } else { pal.muted })
    };
    let name =
        crate::chat::active_model_name(&app.state.read()).unwrap_or_else(|| "No model".into());
    row()
        .key("engine-chip")
        .role("button")
        .label("Choose model")
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .gap(7.0)
        .radius(16.0)
        .min_w(0.0)
        .center_y()
        .fill(pal.card.alpha(0.7))
        .hover(pal.raised)
        .press_scale(0.97)
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.ask_devices();
            app.sheet = Some(Sheet::Switcher);
            tx.request_poll();
        })
        .child(mark)
        .child(label(name, 12.0, pal.secondary).truncate().min_w(0.0))
        .child(icon(&icons::DOWN, 12.0).color(pal.muted))
}

fn sidebar(app: &App, pal: &Pal) -> El {
    const ROW: f32 = 40.0;
    let slim = app.state.read().settings.slim_sidebar;
    let width = if slim { SLIM_W } else { SIDEBAR_W };
    let spring = motion::MOVE;
    let fade = || Transition::offset(-10.0, 0.0).combined(Transition::opacity());
    let current = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let mut nav = col()
        .w_full()
        .h(ROW * Tab::ALL.len() as f32)
        .shrink()
        .child(
            el().key("nav-marker")
                .absolute(0.0, ROW * current as f32)
                .size(width - 24.0, ROW)
                .motion(motion::MOVE)
                .radius(14.0)
                .fill(pal.accent_soft),
        );
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        let on = app.tab == tab;
        let mut line = row()
            .key(format!("nav-{index}"))
            .role("tab")
            .a11y_selected(on)
            .press_fill(pal.raised)
            .label(tab.title())
            .focusable(true)
            .w_full()
            .h(ROW)
            .motion(spring)
            .px(if slim { 11.0 } else { 14.0 })
            .gap(12.0)
            .radius(14.0)
            .center_y()
            .hover_brightness(1.15)
            .on_press(move |app: &mut App, tx: &mut Tx| app.go(tab, tx))
            .child(icon(tab.mark(on), 18.0).shrink().color(if on {
                pal.accent
            } else {
                pal.secondary
            }));
        if !slim {
            line = line.child(
                row()
                    .key(format!("nav-name-{index}"))
                    .transition(fade())
                    .child(label(
                        tab.title(),
                        13.5,
                        if on { pal.text } else { pal.secondary },
                    )),
            );
        }
        nav = nav.child(line);
    }

    let recent = chats::sidebar(app, pal);

    let toggle = theme::icon_button(
        pal,
        "sidebar-toggle",
        &icons::SIDEBAR,
        if slim { "Show sidebar" } else { "Hide sidebar" },
    )
    .on_press(|app: &mut App, tx: &mut Tx| app.toggle_sidebar(tx));
    let search = theme::icon_button(pal, "palette-open", &icons::SEARCH, SEARCH_ALL)
        .on_press(|app: &mut App, tx: &mut Tx| app.open_palette(tx));
    let history = theme::icon_button(pal, "all-chats", &icons::HISTORY, "All chats")
        .on_press(|app: &mut App| app.sheet = Some(Sheet::History));
    let side = col()
        .key("sidebar")
        .w(width)
        .h_full()
        .shrink()
        .motion(spring)
        .clip_x()
        .padding(12.0)
        .gap(14.0);
    if slim {
        return side
            .child(row().w_full().h(36.0).shrink().center().child(toggle))
            .child(
                row().w_full().h(40.0).shrink().center().child(
                    theme::icon_button(pal, "new-chat", &icons::PLUS, "New chat")
                        .fill(pal.accent_soft)
                        .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
                ),
            )
            .child(nav)
            .child(
                col()
                    .key("slim-tools")
                    .w_full()
                    .items_center()
                    .gap(4.0)
                    .transition(Transition::opacity())
                    .child(search)
                    .child(history),
            );
    }
    side.child(
        row()
            .w_full()
            .h(36.0)
            .shrink()
            .pl(6.0)
            .gap(8.0)
            .center_y()
            .child(logo::mark(pal, "brand", 22.0, false))
            .child(display("Orryn", 22.0, pal.text).grow(1.0))
            .child(toggle),
    )
    .child(
        row()
            .key("search-all")
            .role("button")
            .label(SEARCH_ALL)
            .focusable(true)
            .w_full()
            .h(38.0)
            .shrink()
            .px(12.0)
            .gap(9.0)
            .radius(19.0)
            .center_y()
            .border(1.0, pal.border_strong)
            .hover(pal.raised)
            .press_scale(0.98)
            .transition(fade())
            .on_press(|app: &mut App, tx: &mut Tx| app.open_palette(tx))
            .child(icon(&icons::SEARCH, 16.0).color(pal.muted).shrink())
            .child(label(SEARCH_ALL, 13.0, pal.muted).truncate().grow(1.0).min_w(0.0))
            .child(label(if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" }, 11.5, pal.muted).shrink()),
    )
    .child(
        button(pal, "new-chat", "New chat", Kind::Primary)
            .w_full()
            .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
    )
    .child(nav)
    .child(
        row()
            .key("recent-head")
            .transition(fade())
            .w_full()
            .h(28.0)
            .pl(14.0)
            .center_y()
            .child(display("Chats", 15.0, pal.muted).grow(1.0))
            .child(
                theme::icon_button(pal, "new-project", &icons::FOLDER_ADD, "New project")
                    .size(28.0, 28.0)
                    .radius(10.0)
                    .on_press(|app: &mut App, tx: &mut Tx| app.new_project(tx)),
            )
            .child(history.size(28.0, 28.0).radius(10.0)),
    )
    .child(recent.grow(1.0).min_h(0.0).transition(fade()))
    .child(engine_chip(app, pal).transition(fade()))
}

fn rail_bar(app: &App, pal: &Pal) -> El {
    let mut bar = col()
        .key("rail")
        .w(RAIL_W)
        .h_full()
        .shrink()
        .items_center()
        .gap(2.0)
        .py(8.0)
        .scroll(ScrollSpec::default())
        .child(row().w_full().h(40.0).shrink().center().child(logo::mark(
            pal,
            "rail-logo",
            28.0,
            app.chat.pending(),
        )));
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        let on = app.tab == tab;
        let color = if on { pal.accent } else { pal.muted };
        bar = bar.child(
            col()
                .key(format!("rail-{index}"))
                .role("tab")
                .a11y_selected(on)
                .press_fill(pal.raised)
                .label(tab.title())
                .focusable(true)
                .size(RAIL_W - 12.0, 50.0)
                .shrink()
                .radius(16.0)
                .gap(3.0)
                .center()
                .fill(if on {
                    pal.accent_soft
                } else {
                    rune::Color::TRANSPARENT
                })
                .press_scale(0.92)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.go(tab, tx);
                    app.tap(tx);
                })
                .child(icon(tab.mark(on), 21.0).color(color))
                .child(label(tab.title(), 10.5, color)),
        );
    }
    bar
}

fn top_bar(app: &App, pal: &Pal) -> El {
    let mut bar = row()
        .w_full()
        .h(TOP_BAR)
        .px(14.0)
        .gap(4.0)
        .center_y()
        .shrink();
    if let Some(page) = settings::bar(app, pal).or_else(|| compare::bar(app, pal)) {
        return bar.px(4.0).child(page);
    }
    let chat = app.tab == Tab::Chat;
    bar = bar.child(display(
        if chat { "Orryn" } else { app.tab.title() },
        if chat { 24.0 } else { 26.0 },
        pal.text,
    ));
    bar = bar.child(el().grow(1.0));
    if chat {
        bar = bar
            .child(engine_chip(app, pal).max_w(140.0))
            .child(
                theme::icon_button(pal, "history", &icons::HISTORY, "Chat history")
                    .on_press(|app: &mut App| app.sheet = Some(Sheet::History)),
            )
            .child(
                theme::icon_button(pal, "new-chat", &icons::PLUS, "New chat")
                    .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
            );
    }
    bar.children((!matches!(app.tab, Tab::Models | Tab::Settings)).then(|| {
        theme::icon_button(pal, "palette-open", &icons::SEARCH, SEARCH_ALL)
            .on_press(|app: &mut App, tx: &mut Tx| app.open_palette(tx))
    }))
}

fn tab_bar(app: &App, pal: &Pal, width: f32, inset: f32) -> El {
    let dock_w = (width - 28.0).min(440.0);
    let item = (dock_w - 14.0) / Tab::ALL.len() as f32;
    let current = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let mut dock = row()
        .key("dock")
        .role("tablist")
        .w(dock_w)
        .h(DOCK)
        .padding(6.0)
        .radius(DOCK / 2.0)
        .fill(pal.card.alpha(0.80))
        .backdrop_blur(22.0)
        .border(1.0, pal.border)
        .shadow(10.0, 28.0, pal.shade())
        .child(
            el().key("dock-marker")
                .absolute(6.0 + item * current as f32, 5.0)
                .size(item, DOCK - 12.0)
                .motion(motion::MOVE)
                .radius((DOCK - 12.0) / 2.0)
                .fill(pal.accent_soft),
        );
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        let on = app.tab == tab;
        let color = if on { pal.accent } else { pal.secondary };
        let name = if on {
            strong(tab.title(), 11.0, color)
        } else {
            label(tab.title(), 11.0, color)
        };
        dock = dock.child(
            col()
                .key(format!("tab-{index}"))
                .role("tab")
                .a11y_selected(on)
                .label(tab.title())
                .focusable(true)
                .w(item)
                .h(DOCK - 12.0)
                .radius((DOCK - 12.0) / 2.0)
                .gap(3.0)
                .center()
                .press_fill(pal.raised.alpha(0.7))
                .press_scale(0.92)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.go(tab, tx);
                    app.tap(tx);
                })
                .child(
                    icon(tab.mark(on), 21.0)
                        .color(color)
                        .scale(if on { 1.1 } else { 1.0 })
                        .scale_motion(motion::MOVE),
                )
                .child(name),
        );
    }
    col()
        .w_full()
        .shrink()
        .items_center()
        .pt(4.0)
        .pb(inset.max(10.0))
        .child(dock)
}

fn sheets(
    app: &App,
    pal: &Pal,
    kit: &rune_kit::Kit,
    cx: &Cx<App>,
    layout: Layout,
    layer: &mut Vec<El>,
) {
    let Some(sheet) = &app.sheet else {
        return;
    };
    let widest = if matches!(sheet, Sheet::Book) { book::WIDTH } else { 460.0 };
    let width = (layout.width - 24.0).min(widest);

    let (key, title, body) = match sheet {
        Sheet::Palette => (
            "palette",
            SEARCH_ALL.to_string(),
            palette::view(app, pal, kit),
        ),
        Sheet::History => ("history", "Chats".into(), chats::history(app, pal, kit)),
        Sheet::Chat(id) => {
            let title = app.state.read().sessions.iter().find(|one| one.id == *id).map(|one| one.title.clone());
            ("chat-options", title.unwrap_or_else(|| "Chat options".into()), chats::options(app, pal, kit, id, width - 32.0))
        }
        Sheet::Project(name) => {
            let title = if name.is_empty() { "New project" } else { "Project" };
            ("project", title.into(), projects::view(app, pal, kit, name))
        }
        Sheet::Pages => ("pages", "Saved pages".into(), pages::library(app, pal)),
        Sheet::Translate => ("translate", "Live translation".into(), home::translate(app, pal)),
        Sheet::Bench => ("bench", "Workbench".into(), bench::view(app, pal, kit, width - 32.0)),
        Sheet::Book => ("book", app.book.name.clone(), book::view(app, pal, kit, width - 32.0)),
        Sheet::Shares => ("shares", "From your services".into(), shares::view(app, pal, kit)),
        Sheet::Share => ("share", shares::title(app), shares::fields(app, pal, kit)),
        Sheet::Notes => ("notes", notes::title(app), notes::view(app, pal, width - 32.0)),
        Sheet::Switcher => (
            "switcher",
            "Choose a model".into(),
            chat::switcher(app, pal),
        ),
        Sheet::Filters => (
            "filters",
            "Filter models".into(),
            models::filters(app, pal, kit),
        ),
        Sheet::Model(info) => (
            "model",
            info.name.clone(),
            models::detail(app, pal, kit, info),
        ),
        Sheet::DeleteModel(info) => (
            "delete-model",
            "Delete model?".into(),
            models::confirm_delete(pal, info),
        ),
        Sheet::Nudge(nudge) => ("nudge", nudges::title(*nudge).into(), nudges::view(pal, *nudge)),
        Sheet::Rival(at) => ("rival", "Choose a model".into(), compare::rivals(app, pal, *at)),
    };
    let (window_w, window_h) = cx.window_size();
    let [top, right, bottom, left] = cx.safe_area();
    let drawer = BottomSheet::new(key, &app.drawer).title(title);
    let drawer = if MOBILE || window_w < 640.0 {
        let drawer = drawer
            .desktop_presentation(SheetDesktopPresentation::Sheet)
            .padding(16.0 + left.max(right))
            .child(body);
        if bottom > 0.0 {
            drawer.footer(el().h(0.0))
        } else {
            drawer
        }
    } else {
        drawer.dialog_width(width).child(
            col()
                .key("sheet-scroll")
                .w_full()
                .max_h((window_h - top - bottom - 150.0).max(160.0))
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body),
        )
    };
    drawer
        .bind(|app: &mut App| &mut app.drawer)
        .on_close(|app: &mut App| {
            app.sheet = None;
            app.drawer = open_drawer(DRAWER);
        })
        .build(kit, cx, layer);
}

fn load_app() -> App {
    let state = shared_state();
    crate::notify::register();
    App::new(state, false)
}

fn sample_app() -> App {
    let mut state = OrrynState::ephemeral();
    state.settings.follow_system = true;
    App::new(Arc::new(RwLock::new(state)), true)
}

fn downloaded(app: &App) -> Vec<ModelInfo> {
    let mut seen = HashSet::new();
    let guard = app.state.read();
    guard
        .catalog
        .iter()
        .filter(|m| guard.model_status.get(&m.id) == Some(&ModelStatus::Downloaded))
        .filter(|m| seen.insert(crate::models::dedupe_key(m)))
        .cloned()
        .collect()
}

pub fn spec() -> AppSpec<App> {
    let headless = !MOBILE && rune::is_headless();
    spec_from(if headless { sample_app } else { load_app })
}

fn spec_from(start: fn() -> App) -> AppSpec<App> {
    AppSpec {
        min_size: Some((360.0, 560.0)),
        fonts: FONTS,
        families: ("Inter", "ui-monospace"),
        setup: Some(|app, waker| {
            let _ = app.images.set(ImageCache::new(waker.clone()));
            app.math.set_waker(waker.clone());
            let _ = app.waker.set(waker.clone());
            waker();
        }),
        poll: Some(|app, _, tx| app.poll(tx)),
        on_key: Some(|app, event, tx| app.key(event, tx)),
        scenes: SCENES,
        ..AppSpec::new("Orryn", (1080.0, 740.0), start, view)
    }
}
