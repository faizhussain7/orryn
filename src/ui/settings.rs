mod about;
mod activity;
mod backup;
mod bundles;
mod cloud;
mod devices;
mod faces;
pub(super) mod fetch;
mod links;
mod mcp;
mod own;
mod pages;
mod papers;
mod house;
mod people;
mod personalize;
mod routines;
pub(super) mod rows;
mod skills;

use std::sync::atomic::Ordering;

use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::Kit;

use super::theme::{self, Pal, display, icon_button, label, strong};
use super::{App, COLUMN, Layout, MOBILE, Tab, icons, logo, motion};
use crate::device::human_bytes;
use crate::state::OrrynState;
use crate::update::supported;
use crate::voice::Setup;
pub use backup::Safe;
pub use bundles::Making;
pub use cloud::{Clouds, traits};
pub use devices::Devices;
pub use faces::Face;
pub use links::Form as LinkForm;
pub use mcp::Services;
pub use own::{Own, Sort};
pub use house::Form as RuleForm;
pub use people::Form as PersonForm;
use personalize::me;
pub use personalize::Personalize;
pub use routines::Draft;
use rows::card;
pub use skills::Shelf;

const SPLIT_AT: f32 = 700.0;
const LIST_W: f32 = 236.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Personalize,
    Assistant,
    Voice,
    Routines,
    Cloud,
    Devices,
    Mcp,
    Skills,
    Activity,
    Replies,
    Web,
    General,
    Alerts,
    Permissions,
    Backup,
    Storage,
    Updates,
    Help,
    Support,
    About,
}

const GROUPS: [&[Page]; 3] = [
    &[
        Page::Assistant,
        Page::Voice,
        Page::Routines,
        Page::Cloud,
        Page::Devices,
        Page::Mcp,
        Page::Skills,
        Page::Activity,
        Page::Replies,
        Page::Web,
    ],
    &[Page::General, Page::Alerts, Page::Permissions, Page::Backup, Page::Storage, Page::Updates],
    &[Page::Help, Page::Support],
];

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Personalize => "Personalize",
            Page::Assistant => "Assistant",
            Page::Voice => "Voice",
            Page::Routines => "Routines",
            Page::Cloud => "Cloud models",
            Page::Devices => "Your devices",
            Page::Mcp => "MCP",
            Page::Skills => "Skills",
            Page::Activity => "Activity",
            Page::Replies => "Replies",
            Page::Web => "Web",
            Page::General => "General",
            Page::Alerts => "Notifications",
            Page::Permissions => "Permissions",
            Page::Backup => "Backup",
            Page::Storage => "Storage and downloads",
            Page::Updates => "Updates",
            Page::Help => "Help",
            Page::Support => "Buy me a coffee",
            Page::About => "About Orryn",
        }
    }

    pub fn glyph(self) -> &'static rune::Icon {
        match self {
            Page::Personalize => &icons::PERSON,
            Page::Assistant => &icons::TOOL,
            Page::Voice => &icons::MIC,
            Page::Routines => &icons::ROUTINE,
            Page::Cloud => &icons::CLOUD,
            Page::Devices => &icons::DEVICES,
            Page::Mcp => &icons::PLUG,
            Page::Skills => &icons::BOOK,
            Page::Activity => &icons::ACTIVITY,
            Page::Replies => &icons::CHAT,
            Page::Web => &icons::WEB,
            Page::General => &icons::SETTINGS,
            Page::Alerts => &icons::BELL,
            Page::Permissions => &icons::SHIELD,
            Page::Backup => &icons::LOCK,
            Page::Storage => &icons::DISK,
            Page::Updates => &icons::RETRY,
            Page::Help => &icons::HELP,
            Page::Support => &icons::CUP,
            Page::About => &icons::MODELS,
        }
    }

    fn here(self) -> bool {
        self != Page::Updates || supported()
    }

    fn unseen(self, state: &OrrynState) -> bool {
        let used = match self {
            Page::Voice => state.nudges.spoke || state.settings.hey_orryn,
            Page::Routines => !state.settings.routines.is_empty(),
            Page::Cloud => state.accounts().next().is_some(),
            Page::Devices => !state.friends().is_empty(),
            Page::Mcp => !state.servers.is_empty(),
            Page::Skills => !state.skills.is_empty(),
            Page::Backup => state.nudges.backed_up_at > 0,
            _ => return false,
        };
        state.settings.reminders && !used && !state.nudges.opened.contains(&format!("{self:?}"))
    }

    fn value(self, app: &App) -> String {
        let state = app.state.read();
        let settings = &state.settings;
        let on = |on: bool| if on { "On" } else { "Off" }.to_string();
        match self {
            Page::Assistant => settings.access.label().to_string(),
            Page::Voice => match app.voice.files.now() {
                Setup::Ready => "Ready".into(),
                Setup::Getting(part) => format!("{}%", (part * 100.0) as u32),
                _ => "Off".into(),
            },
            Page::Routines => counted(settings.routines.len()),
            Page::Cloud => counted(state.accounts().filter(|account| account.open()).count()),
            Page::Devices => counted(state.friends().len()),
            Page::Mcp => counted(state.servers.iter().filter(|server| server.on).count()),
            Page::Skills => counted(state.skills.iter().filter(|skill| state.skill_on(skill)).count()),
            Page::Activity => match activity::today(app) {
                0 => String::new(),
                some => format!("{some} today"),
            },
            Page::Web => on(settings.web_search),
            Page::General => match (settings.follow_system, settings.dark_mode) {
                (true, _) => "System",
                (_, true) => "Dark",
                _ => "Light",
            }
            .into(),
            Page::Alerts => on(settings.notify_on_model_ready),
            Page::Permissions => {
                let allowed = app.permissions.iter().filter(|(_, ok)| *ok).count();
                format!("{allowed} of {}", app.permissions.len())
            }
            Page::Storage => human_bytes(app.disk.models),
            Page::Updates => pages::update_word(app),
            _ => String::new(),
        }
    }
}

fn counted(some: usize) -> String {
    if some == 0 { String::new() } else { some.to_string() }
}

const FIND: &[(&str, Page, &str)] = &[
    ("Your name and photo", Page::Personalize, "me profile picture portrait personalize personalise account city work about"),
    ("How you like answers", Page::Personalize, "style tone short long personalize"),
    ("Your links", Page::Personalize, "social socials linkedin instagram facebook youtube tiktok snapchat github telegram twitter x website email profile"),
    ("Your people", Page::Personalize, "family wife husband son daughter mother father friend relation"),
    ("My documents", Page::Personalize, "passport id card resident licence license visa insurance scan expiry expires number file"),
    ("Memory", Page::Assistant, "vault facts remember"),
    ("Search by meaning", Page::Assistant, "find chats files similar semantic history"),
    ("Device tools", Page::Assistant, "apps files phone computer"),
    ("When Orryn acts", Page::Assistant, "ask first auto run edits full approve"),
    ("Plan first", Page::Assistant, "steps agree approve before changes show"),
    ("Commands", Page::Assistant, "terminal shell lock sandbox safe folder memory limit ram heavy"),
    ("Your rules", Page::Assistant, "always allow never open block folder site website app trust"),
    ("Offer help by itself", Page::Assistant, "suggest ideas proactive ahead calendar routine cards home"),
    ("Thinking", Page::Assistant, "reasoning time limit"),
    ("Helpers", Page::Assistant, "second model agent subagent delegate separate job"),
    ("Voice", Page::Voice, "talk speak sound preview listen microphone"),
    ("Speed", Page::Voice, "voice slower faster pace"),
    ("Languages", Page::Voice, "speak detect automatic hindi urdu arabic persian pack"),
    ("Hey Orryn", Page::Voice, "wake word name hands free"),
    ("Say upcoming events", Page::Voice, "calendar reminder"),
    ("Voice files", Page::Voice, "download remove"),
    ("Live translation", Page::Voice, "interpreter translate two languages"),
    ("Dictate into any app", Page::Voice, "voice typing write insert keyboard"),
    ("Orryn in other apps", Page::Voice, "assistant power button corner panel quick settings tile"),
    ("Routines", Page::Routines, "good morning schedule automatic time daily"),
    ("Cloud models", Page::Cloud, "api key openai chatgpt claude anthropic gemini google groq openrouter deepseek grok xai kimi moonshot mistral cerebras ollama lm studio server address online bigger"),
    ("Free models", Page::Cloud, "no cost limits training openrouter gemini groq mistral cerebras"),
    ("What cloud models cost", Page::Cloud, "price spent usage month dollars tokens money"),
    ("How long a cloud model thinks", Page::Cloud, "thinking effort level reasoning"),
    ("What a cloud model may see", Page::Cloud, "privacy private send allow ask off memories files photos"),
    ("Carry on with a model on this device", Page::Cloud, "limit offline fallback switch local"),
    ("Your devices", Page::Devices, "phone computer mac windows link connect pair share remote local network wifi lan"),
    ("Use the models of another device", Page::Devices, "bigger model from phone computer borrow remote"),
    ("Sync chats and memories", Page::Devices, "same on both share copy other device"),
    ("Sync me and my documents", Page::Devices, "personalize people papers passport id same on both phone computer"),
    ("Give another device tasks", Page::Devices, "remote control work from phone computer search errand"),
    ("MCP services", Page::Mcp, "connect server tools prompts files link notion github linear connector app sign in key"),
    ("Tool permissions of a service", Page::Mcp, "allow ask off approve"),
    ("Skills", Page::Skills, "add skill file folder link github slash teach instructions"),
    ("What a skill may use", Page::Skills, "limit allow permission files web apps commands"),
    ("Bundles", Page::Skills, "share plugin pack export import team skills services routines together"),
    ("Write a skill", Page::Skills, "make create new instructions"),
    ("Activity", Page::Activity, "done history undo tools files log"),
    ("Rich replies", Page::Replies, "tables charts cards interface"),
    ("Stream replies", Page::Replies, "tokens live"),
    ("Follow-up ideas", Page::Replies, "suggestions next questions"),
    ("Usage in the message box", Page::Replies, "context cpu gpu meter"),
    ("Web search", Page::Web, "internet online browse"),
    ("Keep browser sign-ins", Page::Web, "login cookies"),
    ("Theme", Page::General, "dark light system colour color appearance"),
    ("Text size", Page::General, "font bigger larger smaller zoom scale"),
    ("Heat and battery", Page::General, "hot warm slow power saver performance care"),
    #[cfg(target_os = "windows")]
    ("Graphics card", Page::General, "gpu nvidia amd radeon geforce arc vulkan faster speed"),
    ("Haptics", Page::General, "vibration touch"),
    ("Open at login", Page::General, "start startup"),
    ("Keyboard shortcuts", Page::General, "keys"),
    ("Model notifications", Page::Alerts, "alerts test sound"),
    ("Before a document expires", Page::Alerts, "passport id licence expiry date reminder"),
    ("Tips to set things up", Page::Alerts, "reminders suggestions dialog dots nudge"),
    ("Permissions", Page::Permissions, "allow access contacts calendar files location"),
    ("Save a backup", Page::Backup, "export password encrypted copy move new phone computer"),
    ("Bring back a backup", Page::Backup, "restore import transfer"),
    ("Models on disk", Page::Storage, "space size free folder"),
    ("Incomplete downloads", Page::Storage, "clean up partial"),
    ("Download speed", Page::Storage, "connections limit queue resume"),
    ("Check for updates", Page::Updates, "version new github"),
    ("Install updates by itself", Page::Updates, "automatic auto background"),
    ("Report a problem", Page::Help, "bug issue email contact"),
    ("UPI and PayPal", Page::Support, "pay donate support coffee qr code"),
    ("Version", Page::About, "app information licence license rune engine maker"),
    ("Built with Rune", Page::About, "framework interface ui"),
];

pub fn found(query: &str) -> Vec<(&'static str, Page)> {
    let query = query.to_lowercase();
    FIND.iter()
        .filter(|(title, page, more)| {
            let hay = format!("{title} {} {more}", page.title()).to_lowercase();
            page.here() && query.split_whitespace().all(|word| hay.contains(word))
        })
        .map(|(title, page, _)| (*title, *page))
        .collect()
}

impl App {
    pub fn open_setting(&mut self, page: Page, tx: &mut Tx) {
        if self.tab != Tab::Settings {
            self.go(Tab::Settings, tx);
        }
        self.turned = 1.0;
        self.leave_pages();
        self.setting = Some(page);
        self.state.write().change_nudges(|nudges| {
            nudges.opened.insert(format!("{page:?}"));
        });
        self.draft = None;
        if page == Page::Devices {
            self.ask_devices();
        }
        if page == Page::Skills && !self.frozen {
            let (state, wake) = (self.state.clone(), self.wake());
            std::thread::spawn(move || {
                crate::state::refresh_skills(&state);
                wake();
            });
        }
        tx.blur();
        tx.request_poll();
    }

    fn leave_pages(&mut self) {
        self.unfolded = None;
        self.rule = None;
        self.keep_about(true);
        self.personal.leave();
        self.services.leave();
        self.shelf.leave();
        self.clouds.leave();
        self.devices.leave();
    }

    pub fn close_setting(&mut self) -> bool {
        self.turned = -1.0;
        self.leave_pages();
        let open = self.setting.take().is_some();
        open && !self.split.load(Ordering::Relaxed)
    }
}

fn entry(app: &App, pal: &Pal, page: Page, split: bool, on: bool) -> El {
    let title = page.title();
    let ink = if on { pal.text } else { pal.secondary };
    let mut line = row()
        .key(format!("setting-{title}"))
        .role("button")
        .a11y_selected(on)
        .label(title)
        .focusable(true)
        .w_full()
        .gap(12.0)
        .center_y()
        .press_scale(0.985)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.open_setting(page, tx);
            app.tap(tx);
        })
        .child(icon(page.glyph(), 18.0).color(if on { pal.accent } else { ink }).shrink())
        .child(label(title, 14.0, pal.text).grow(1.0).min_w(0.0).truncate());
    if !on && page.unseen(&app.state.read()) {
        line = line.child(el().size(7.0, 7.0).radius(3.5).fill(pal.accent).shrink());
    }
    if split {
        line = line.h(38.0).px(12.0).radius(12.0).hover(pal.raised.alpha(0.5));
        return if on { line.fill(pal.raised) } else { line };
    }
    let value = page.value(app);
    if !value.is_empty() {
        line = line.child(label(value, 13.0, pal.muted).shrink());
    }
    line.h(52.0)
        .px(16.0)
        .hover(pal.raised.alpha(0.5))
        .press_fill(pal.raised)
        .child(icon(&icons::NEXT, 14.0).color(pal.muted).shrink())
}

fn identity(pal: &Pal, split: bool, on: bool) -> El {
    let size = if split { 28.0 } else { 44.0 };
    let mut line = row()
        .key("setting-about")
        .role("button")
        .a11y_selected(on)
        .label("About Orryn")
        .focusable(true)
        .w_full()
        .gap(if split { 12.0 } else { 16.0 })
        .center_y()
        .press_scale(0.985)
        .hover(pal.raised.alpha(0.5))
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.open_setting(Page::About, tx);
            app.tap(tx);
        })
        .child(logo::logo(pal, "setting-logo", size, false))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(display("Orryn", if split { 18.0 } else { 24.0 }, pal.text))
                .child(label(concat!("Version ", env!("CARGO_PKG_VERSION")), 12.5, pal.muted)),
        );
    if split {
        line = line.px(12.0).py(8.0).radius(12.0);
        return if on { line.fill(pal.raised) } else { line };
    }
    line.px(16.0)
        .py(16.0)
        .radius(20.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .child(icon(&icons::NEXT, 14.0).color(pal.muted).shrink())
}

fn finder(app: &App, pal: &Pal, kit: &Kit) -> El {
    let edit = &app.setting_search;
    let input = theme::finder(edit, "Find a setting")
        .on_edit(|app: &mut App| &mut app.setting_search)
        .build(kit)
        .key("setting-search");
    theme::find(pal, edit, input)
}

fn list(app: &App, pal: &Pal, kit: &Kit, split: bool) -> El {
    let shown = if split { app.setting.or(Some(Page::Personalize)) } else { None };
    let query = app.setting_search.text.trim();
    let mut all = col().w_full().gap(if split { 12.0 } else { 16.0 }).shrink();
    if query.is_empty() && !split {
        all = all.child(me(app, pal, split, false));
    }
    all = all.child(finder(app, pal, kit));
    if !query.is_empty() {
        let hits = found(query);
        if hits.is_empty() {
            return all.child(
                label(format!("Nothing in Settings matches \"{query}\""), 13.0, pal.muted)
                    .w_full()
                    .wrap()
                    .px(16.0),
            );
        }
        let lines = hits.into_iter().map(|(title, page)| {
            row()
                .key(format!("hit-{title}"))
                .role("button")
                .label(title)
                .focusable(true)
                .w_full()
                .min_h(52.0)
                .px(16.0)
                .py(8.0)
                .gap(12.0)
                .center_y()
                .hover(pal.raised.alpha(0.5))
                .press_fill(pal.raised)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.setting_search.clear();
                    app.open_setting(page, tx);
                })
                .child(icon(page.glyph(), 18.0).color(pal.secondary).shrink())
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(title, 14.0, pal.text).truncate())
                        .child(label(page.title(), 12.0, pal.muted).truncate()),
                )
        });
        return all.child(card(pal, lines));
    }
    if split {
        all = all.child(me(app, pal, split, shown == Some(Page::Personalize)));
    }
    for group in GROUPS {
        let lines = group
            .iter()
            .filter(|page| page.here())
            .map(|&page| entry(app, pal, page, split, shown == Some(page)));
        all = all.child(if split {
            col().w_full().gap(2.0).children(lines)
        } else {
            card(pal, lines)
        });
    }
    all.child(identity(pal, split, shown == Some(Page::About)))
}

pub fn bar(app: &App, pal: &Pal) -> Option<El> {
    if app.tab != Tab::Settings || app.split.load(Ordering::Relaxed) {
        return None;
    }
    let page = app.setting?;
    Some(
        row()
            .key("setting-bar")
            .grow(1.0)
            .min_w(0.0)
            .gap(4.0)
            .center_y()
            .child(back(pal))
            .child(display(page.title(), 22.0, pal.text).truncate()),
    )
}

fn back(pal: &Pal) -> El {
    icon_button(pal, "setting-back", &icons::BACK, "Back to Settings").on_press(|app: &mut App, tx: &mut Tx| {
        app.close_setting();
        app.tap(tx);
    })
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let split = layout.content_w >= SPLIT_AT;
    app.split.store(split, Ordering::Relaxed);
    let room = |name: &str, body: El| {
        col()
            .key(name)
            .w_full()
            .h_full()
            .items_center()
            .scroll(ScrollSpec::default())
            .child(
                body.pt(16.0 + layout.under_bar)
                    .pb(24.0 + layout.over_dock)
                    .shrink(),
            )
    };
    let open = |page: Page, width: f32| pages::page(app, pal, kit, page, width);
    if split {
        let page = app.setting.unwrap_or(Page::Personalize);
        let space = layout.content_w - LIST_W - 1.0;
        let width = (space - 48.0).min(COLUMN);
        return row()
            .w_full()
            .h_full()
            .child(
                col().w(LIST_W).h_full().shrink().child(room(
                    "settings-list",
                    col()
                        .w(LIST_W - 24.0)
                        .gap(16.0)
                        .child(display("Settings", 26.0, pal.text).px(12.0))
                        .child(list(app, pal, kit, true)),
                )),
            )
            .child(el().w(1.0).h_full().shrink().fill(pal.border.alpha(0.7)))
            .child(
                col().w(space).h_full().child(room(
                    &format!("settings-{page:?}"),
                    col()
                        .key(format!("settings-body-{page:?}"))
                        .w(width)
                        .gap(20.0)
                        .transition(motion::step())
                        .child(display(page.title(), 26.0, pal.text))
                        .child(open(page, width)),
                )),
            );
    }
    let width = (layout.content_w - 28.0).min(COLUMN);
    match app.setting {
        Some(page) => {
            let mut body = col().w(width).gap(20.0);
            if layout.wide {
                body = body.child(
                    row()
                        .w_full()
                        .gap(4.0)
                        .center_y()
                        .child(back(pal))
                        .child(display(page.title(), 26.0, pal.text)),
                );
            }
            room(&format!("settings-{page:?}"), body.child(open(page, width)))
                .transition(motion::page(app.turned))
        }
        None => {
            let mut body = col().w(width).gap(16.0);
            if layout.wide {
                body = body.child(display("Settings", 28.0, pal.text));
            }
            room("settings-root", body.child(list(app, pal, kit, false)))
                .transition(motion::page(app.turned))
        }
    }
}

fn heading(pal: &Pal, title: &str) -> El {
    strong(title, 13.0, pal.secondary).w_full().px(4.0)
}

fn without_tools(pal: &Pal) -> El {
    card(
        pal,
        [rows::leads(pal, "Device tools are off", "Turn them on in Assistant, so Orryn can use what you add here")
            .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Assistant, tx))],
    )
}

fn mobile(phone: &'static str, computer: &'static str) -> &'static str {
    if MOBILE { phone } else { computer }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_can_be_searched_and_reached() {
        for page in GROUPS.iter().flat_map(|group| group.iter()).chain([&Page::Personalize, &Page::About]) {
            assert!(FIND.iter().any(|(_, at, _)| at == page), "{page:?} cannot be found");
        }
        assert!(found("dark").iter().any(|(_, page)| *page == Page::General));
        assert!(found("qr").iter().any(|(_, page)| *page == Page::Support));
        assert!(found("rune").iter().any(|(_, page)| *page == Page::About));
        assert!(found("nothing like this").is_empty());
    }
}
