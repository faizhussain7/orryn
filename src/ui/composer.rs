mod later;

use std::collections::VecDeque;
use std::f32::consts::FRAC_PI_4;

use rune::{Color, El, Icon, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, icon, row};
use rune_kit::{Kit, ProgressCircle, SegmentedControl, TextArea, TextAreaMetrics};

use super::motion::{MOVE, arrive, swap, unfold};
use super::settings::Page;
use super::theme::{Pal, icon_button, label, pill, strong};
use super::{App, MOBILE, icons, photos, shares};
use crate::access::Access;
use crate::mcp::shares::{Kind, Share};
use crate::documents::Attached;
use crate::meter::HISTORY;
use crate::state::AppSettings;
use crate::thinking::Thinking;

pub use later::Later;

const ROOMY: f32 = 460.0;
const EDGE: f32 = 6.0;
const ROUND: f32 = if MOBILE { 44.0 } else { 40.0 };
const LINE: f32 = 44.0;
const LINES: f32 = 6.5;
const SKILLS: usize = 5;
const FILES: usize = 40;
const ABREAST: usize = 5;

#[derive(Default)]
pub struct Extras {
    pub open: bool,
    at: usize,
    left: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Act {
    Write(String),
    Send(String),
    Share(String, Box<Share>),
    Paper(String),
}

struct Pick {
    title: String,
    note: String,
    glyph: &'static Icon,
    act: Act,
}

pub const PLANS: &str = "Orryn looks around, shows you the steps, and changes nothing until you say yes";
const COMMANDS: &[(&str, &str, bool)] = &[
    ("web", "Search the web for your words", true),
    ("plan", "See the steps first, and say yes before anything changes", true),
    ("files", "Find files on this device", true),
    ("remember", "Save something to Memory", true),
    ("memories", "What Orryn remembers about you", false),
    ("device", "Battery, memory and storage", false),
    ("tools", "Everything Orryn can do", false),
];

fn offer(server: String, service: &str, share: Share) -> Pick {
    let note = if share.about.is_empty() { service.to_string() } else { format!("{service}. {}", share.about) };
    Pick { title: share.title.clone(), note, glyph: shares::glyph(share.kind), act: Act::Share(server, Box::new(share)) }
}

fn mention(app: &App) -> Option<(usize, String)> {
    let before = app.composer.text.get(..app.composer.focus).filter(|_| app.composer.anchor == app.composer.focus)?;
    let start = before.rfind(char::is_whitespace).map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
    before[start..].strip_prefix('@').map(|word| (start, word.to_lowercase()))
}

fn files(app: &App, word: &str) -> Vec<Pick> {
    let kept = app.bench.shelf.files.iter().filter(|(_, folder, _)| !folder).map(|(name, ..)| Pick {
        title: name.clone(),
        note: "Workbench".into(),
        glyph: &icons::BENCH,
        act: Act::Paper(name.clone()),
    });
    let served = shares::offered(&app.state.read(), Some(Kind::File));
    let mut found: Vec<(bool, Pick)> = kept
        .chain(served.into_iter().map(|(server, service, share)| offer(server, &service, share)))
        .filter_map(|pick| {
            let name = pick.title.to_lowercase();
            let fits = name.contains(word) || pick.note.to_lowercase().starts_with(word);
            fits.then(|| (!name.starts_with(word), pick))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    found.truncate(FILES);
    found.into_iter().map(|(_, pick)| pick).collect()
}

fn picks(app: &App) -> Vec<Pick> {
    let text = app.composer.text.as_str();
    if app.extras.left.as_deref() != Some(text)
        && let Some((_, word)) = mention(app)
    {
        return files(app, &word);
    }
    let word = text.strip_prefix('/').filter(|word| !word.contains(char::is_whitespace));
    let Some(word) = word.filter(|_| app.extras.left.as_deref() != Some(text)) else {
        return Vec::new();
    };
    let word = word.to_lowercase();
    let state = app.state.read();
    let skills = state.skills.iter().filter(|skill| state.skill_on(skill) && skill.callable()).map(|skill| Pick {
        title: format!("/{}", skill.name),
        note: skill.about.clone(),
        glyph: &icons::BOOK,
        act: Act::Write(format!("/{} ", skill.name)),
    });
    let routines = state.settings.routines.iter().filter(|routine| routine.on && !routine.name.is_empty() && !routine.ask.is_empty());
    let routines = routines.map(|routine| Pick {
        title: routine.name.clone(),
        note: routine.ask.clone(),
        glyph: &icons::ROUTINE,
        act: Act::Send(routine.name.clone()),
    });
    let prompts = shares::offered(&state, Some(Kind::Prompt)).into_iter().map(|(server, service, share)| offer(server, &service, share));
    let commands = COMMANDS.iter().map(|&(name, about, words)| Pick {
        title: format!("/{name}"),
        note: about.into(),
        glyph: &icons::TOOL,
        act: if words { Act::Write(format!("/{name} ")) } else { Act::Send(format!("/{name}")) },
    });
    let mut found: Vec<(bool, Pick)> = skills
        .chain(routines)
        .chain(prompts)
        .chain(commands)
        .filter_map(|pick| {
            let name = pick.title.trim_start_matches('/').to_lowercase();
            name.contains(&word).then(|| (!name.starts_with(&word), pick))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    found.into_iter().map(|(_, pick)| pick).collect()
}

fn key(app: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.key == Key::Escape {
        return app.leave_extras();
    }
    if app.composer.text.is_empty() && app.answer_by_number(event, tx) {
        return true;
    }
    let found = picks(app);
    let count = found.len();
    if count == 0 || event.mods.shift {
        return false;
    }
    match event.key {
        Key::Down => app.extras.at = (app.extras.at + 1) % count,
        Key::Up => app.extras.at = (app.extras.at + count - 1) % count,
        Key::Enter | Key::Tab => {
            if let Some(pick) = found.into_iter().nth(app.extras.at) {
                app.take(pick.act, tx);
            }
            return true;
        }
        _ => return false,
    }
    tx.scroll_into_view(format!("pick-{}", app.extras.at));
    true
}

impl App {
    fn write(&mut self, text: &str, tx: &mut Tx) {
        self.composer.clear();
        self.composer.insert(text);
        self.extras = Extras::default();
        tx.focus("composer", false);
    }

    fn take(&mut self, act: Act, tx: &mut Tx) {
        match act {
            Act::Write(text) => self.write(&text, tx),
            Act::Send(text) => {
                self.write(&text, tx);
                self.send_composer(tx);
            }
            Act::Share(server, share) => {
                self.name_file(if share.kind == Kind::File && share.fields.is_empty() { &share.title } else { "" });
                self.take_share(server, *share, tx);
            }
            Act::Paper(name) => {
                self.name_file(&name);
                self.attach_kept(&name, tx);
            }
        }
    }

    fn name_file(&mut self, name: &str) {
        let start = mention(self).map_or(0, |(start, _)| start);
        self.composer.set_selection(start, self.composer.focus);
        self.composer.insert(&if name.is_empty() { String::new() } else { format!("{name} ") });
        self.extras = Extras::default();
    }

    fn attach_kept(&mut self, name: &str, tx: &mut Tx) {
        let found = {
            let _bench = crate::bench::of(Some(&self.chat.session_id), false);
            crate::files::exact(&format!("{}/{name}", crate::bench::NAME)).and_then(|path| crate::documents::attached(&path))
        };
        match found {
            Ok(Attached::Text(text)) => self.attach_paper(name.to_string(), text, tx),
            Ok(Attached::Photo(bytes)) => self.attach_photo(name.to_string(), bytes, tx),
            Err(problem) => self.say(problem, tx),
        }
    }

    fn toggle_extras(&mut self, tx: &mut Tx) {
        self.extras.open = !self.extras.open;
        self.tap(tx);
        if !MOBILE {
            tx.focus("composer", false);
        } else if self.extras.open {
            tx.blur();
        }
    }

    pub fn leave_extras(&mut self) -> bool {
        if std::mem::take(&mut self.extras.open) {
            return true;
        }
        let listed = !picks(self).is_empty();
        if listed {
            self.extras.left = Some(self.composer.text.clone());
        }
        listed
    }
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, width: f32, room: f32, opens_down: bool) -> El {
    let roomy = width >= ROOMY;
    let found = picks(app);
    let more = if !found.is_empty() {
        Some(list(app, pal, found, room))
    } else {
        app.extras.open.then(|| tray(app, pal, kit, width, room))
    };
    let (above, below) = if opens_down { (None, more) } else { (more, None) };
    let edge = if app.composer.focused || app.dropping {
        pal.accent.alpha(0.75)
    } else {
        pal.border_strong.alpha(0.8)
    };
    let solid = above.is_some() || below.is_some();
    let card = col()
        .w_full()
        .padding(EDGE)
        .gap(4.0)
        .radius(EDGE + ROUND / 2.0)
        .fill(pal.card.alpha(if solid { 0.96 } else { 0.82 }))
        .backdrop_blur(22.0)
        .border(1.0, edge)
        .shadow(10.0, 30.0, pal.shade())
        .children(above)
        .children(later::working(app, pal, width))
        .children(photos::tray(app, pal, kit))
        .children(later::choice(app, pal))
        .children(carried(app, pal, roomy));
    let field = field(app, kit, roomy);
    let card = if roomy {
        card.child(col().w_full().min_h(ROUND).px(12.0).pt(8.0).justify_center().child(field)).child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(plus(app, pal))
                .children(if app.extras.open { Vec::new() } else { marks(app, pal, true) })
                .child(el().grow(1.0))
                .children(usage(app, pal, kit, width))
                .child(act(app, pal)),
        )
    } else {
        let spare = app.composer.text.is_empty() && !app.extras.open && !app.chat.pending();
        card.child(
            row()
                .w_full()
                .gap(4.0)
                .items_end()
                .child(plus(app, pal))
                .child(col().grow(1.0).min_w(0.0).min_h(ROUND).py(8.0).justify_center().child(field))
                .children(spare.then(|| usage(app, pal, kit, width)).flatten())
                .child(act(app, pal)),
        )
    };
    card.children(below)
}

fn field(app: &App, kit: &Kit, roomy: bool) -> El {
    let mut words = kit.clone();
    let (size, line_height) = if MOBILE { (16.0, 22.0) } else { (15.0, 21.0) };
    words.metrics.text_area =
        Some(TextAreaMetrics { style: TextStyle { size, line_height, ..kit.ty.ui }, padding: 0.0 });
    TextArea::new(&app.composer)
        .placeholder(hint(app, roomy))
        .label("Message")
        .plain()
        .auto_grow(1, if MOBILE { 6 } else { 10 })
        .on_edit(|app: &mut App| &mut app.composer)
        .on_change(|app: &mut App, _| app.extras = Extras::default())
        .on_key_preview(key)
        .on_submit(|app: &mut App, tx| app.send_composer(tx))
        .on_input_paste(|app: &mut App, content, tx| app.pasted(content, tx))
        .build(&words)
        .key("composer")
        .w_full()
}

fn hint(app: &App, roomy: bool) -> &'static str {
    match (app.chat.photos.len(), &app.chat.attachment) {
        _ if app.chat.pending() && roomy => "Say what to change, or what to do next",
        _ if app.chat.pending() => "Say what to change",
        (1, _) => "Ask about the photo",
        (2.., _) => "Ask about the photos",
        (_, Some(_)) => "Ask about this file",
        _ if roomy => "Ask anything. Type / for skills and commands, @ for files",
        _ => "Ask anything",
    }
}

fn plus(app: &App, pal: &Pal) -> El {
    let open = app.extras.open;
    let name = if open { "Close" } else { "Add a file or change how Orryn answers" };
    row()
        .key("extras")
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(ROUND, ROUND)
        .radius(ROUND / 2.0)
        .center()
        .fill(if open { pal.raised } else { Color::TRANSPARENT })
        .hover(pal.raised)
        .press_scale(0.92)
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_extras(tx))
        .child(
            icon(&icons::PLUS, 21.0)
                .key("extras-mark")
                .color(if open { pal.text } else { pal.secondary })
                .rotate(if open { FRAC_PI_4 } else { 0.0 })
                .rotate_motion(MOVE),
        )
}

fn act(app: &App, pal: &Pal) -> El {
    let ready = !(app.composer.text.trim().is_empty() && app.chat.photos.is_empty());
    let button = |key: &'static str, name: &'static str, glyph: &'static Icon, fill: Color, ink: Color| {
        row()
            .key(key)
            .role("button")
            .label(name)
            .help(name)
            .focusable(true)
            .size(ROUND, ROUND)
            .radius(ROUND / 2.0)
            .center()
            .fill(fill)
            .hover_brightness(1.08)
            .press_scale(0.9)
            .transition(swap())
            .child(icon(glyph, 20.0).color(ink))
    };
    let next = if ready {
        button("send", "Send", &icons::SEND, pal.accent, pal.accent_fg)
            .on_press(|app: &mut App, tx: &mut Tx| app.send_composer(tx))
    } else {
        button("talk", "Talk with Orryn", &icons::MIC, pal.accent_soft, pal.accent)
            .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx))
    };
    if !app.chat.pending() {
        return next;
    }
    let stop = button("stop", "Stop", &icons::STOP_FULL, pal.raised, pal.text).on_press(
        |app: &mut App, tx: &mut Tx| {
            app.chat.stop();
            app.chat.persist(&app.state);
            app.tap(tx);
        },
    );
    row().shrink().gap(6.0).child(stop).child(next)
}

fn carried(app: &App, pal: &Pal, roomy: bool) -> Option<El> {
    let file = app.chat.attachment.as_ref().map(|(name, _)| attached(pal, name));
    let marks = if roomy || app.extras.open { Vec::new() } else { marks(app, pal, false) };
    if file.is_none() && marks.is_empty() {
        return None;
    }
    Some(row().key("carried").w_full().px(4.0).pt(4.0).gap(6.0).flex_wrap().center_y().children(file).children(marks))
}

fn attached(pal: &Pal, name: &str) -> El {
    row()
        .key("attachment")
        .h(38.0)
        .max_w(280.0)
        .pl(12.0)
        .pr(4.0)
        .gap(8.0)
        .radius(14.0)
        .center_y()
        .shrink()
        .fill(pal.raised)
        .transition(arrive())
        .child(icon(&icons::FILE, 16.0).color(pal.accent).shrink())
        .child(label(name.to_string(), 13.0, pal.text).truncate().min_w(0.0))
        .child(
            icon_button(pal, "detach", &icons::CLOSE, "Remove file")
                .size(30.0, 30.0)
                .radius(15.0)
                .on_press(|app: &mut App| app.chat.attachment = None),
        )
}

fn marks(app: &App, pal: &Pal, roomy: bool) -> Vec<El> {
    let settings = &app.state.read().settings;
    let mut marks = Vec::new();
    if roomy || settings.web_search {
        let web = mark(pal, "mark-web", &icons::WEB, "Web", settings.web_search, roomy)
            .role("switch")
            .checked(settings.web_search)
            .label("Web search");
        marks.push(if roomy {
            web.help("Let Orryn look things up online").on_press(|app: &mut App, tx: &mut Tx| app.toggle_web(tx))
        } else {
            web.on_press(|app: &mut App, tx: &mut Tx| app.toggle_extras(tx))
        });
    }
    if roomy || settings.thinking != Thinking::Auto {
        let words = match settings.thinking {
            Thinking::Auto => "Think when needed",
            Thinking::On => "Always think",
            Thinking::Off => "Quick answers",
        };
        marks.push(
            mark(pal, "mark-think", &icons::THINK, words, settings.thinking != Thinking::Auto, roomy)
                .help(settings.thinking.about())
                .on_press(|app: &mut App, tx: &mut Tx| app.toggle_extras(tx)),
        );
    }
    if settings.use_tools && (roomy || settings.access != Access::Ask) {
        marks.push(
            mark(pal, "mark-access", &icons::SHIELD, settings.access.label(), settings.access != Access::Ask, roomy)
                .help(settings.access.about())
                .on_press(|app: &mut App, tx: &mut Tx| app.toggle_extras(tx)),
        );
    }
    if settings.use_tools && settings.plan_first {
        marks.push(
            mark(pal, "mark-plan", &icons::NOTES, "Plan first", true, roomy)
                .help(PLANS)
                .on_press(|app: &mut App, tx: &mut Tx| app.toggle_extras(tx)),
        );
    }
    marks
}

fn mark(pal: &Pal, key: &'static str, glyph: &'static Icon, words: &str, on: bool, roomy: bool) -> El {
    let tint = if on { pal.accent } else { pal.secondary };
    let (height, size) = if roomy { (ROUND, 17.0) } else { (36.0, 15.0) };
    let mark = row()
        .key(key)
        .role("button")
        .label(words)
        .focusable(true)
        .h(height)
        .px(12.0)
        .gap(6.0)
        .radius(height / 2.0)
        .center()
        .shrink()
        .press_scale(0.95)
        .child(icon(glyph, size).color(tint))
        .child(label(words, 12.5, tint));
    if on { mark.fill(pal.accent_soft) } else { mark.hover(pal.raised) }
}

fn list(app: &App, pal: &Pal, found: Vec<Pick>, room: f32) -> El {
    let mut list = col()
        .key("picks")
        .role("listbox")
        .label(if mention(app).is_some() { "Files" } else { "Skills, routines, prompts and commands" })
        .w_full()
        .max_h(room.min(LINE * LINES))
        .scroll(ScrollSpec::default())
        .transition(unfold());
    for (at, pick) in found.into_iter().enumerate() {
        let on = !MOBILE && at == app.extras.at;
        let act = pick.act.clone();
        list = list.child(
            row()
                .key(format!("pick-{at}"))
                .role("option")
                .label(format!("{}, {}", pick.title, pick.note))
                .a11y_selected(on)
                .w_full()
                .h(LINE)
                .px(12.0)
                .gap(12.0)
                .radius(18.0)
                .center_y()
                .fill(if on { pal.raised } else { Color::TRANSPARENT })
                .hover(pal.raised)
                .press_fill(pal.raised)
                .on_press(move |app: &mut App, tx: &mut Tx| app.take(act.clone(), tx))
                .child(icon(pick.glyph, 17.0).color(if on { pal.accent } else { pal.secondary }).shrink())
                .child(strong(pick.title, 13.5, pal.text).truncate().shrink().max_w(200.0))
                .child(label(pick.note, 12.5, pal.muted).truncate().grow(1.0).min_w(0.0)),
        );
    }
    list
}

fn tray(app: &App, pal: &Pal, kit: &Kit, width: f32, room: f32) -> El {
    let settings = app.state.read().settings.clone();
    let word = |on: bool| if on { "On" } else { "Off" };
    let mut tiles = vec![
        tile(pal, "extra-file", &icons::FILE, "Photo or file", if MOBILE { "From this phone" } else { "Or drop it here" }, None)
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.extras.open = false;
                app.pick_attachment(tx);
            }),
        tile(pal, "extra-web", &icons::WEB, "Web search", word(settings.web_search), Some(settings.web_search))
            .on_press(|app: &mut App, tx: &mut Tx| app.toggle_web(tx)),
        tile(pal, "extra-notes", &icons::NOTES, "Meeting notes", "Orryn writes along", None).on_press(|app: &mut App, tx: &mut Tx| {
            app.extras.open = false;
            app.open_notes(tx);
        }),
    ];
    if settings.use_tools {
        let services = match app.state.read().servers.iter().filter(|server| server.on).count() {
            0 => "Connect one".to_string(),
            some => format!("{some} on"),
        };
        tiles.push(
            tile(pal, "extra-helpers", &icons::HELPER, "Helpers", word(settings.helpers), Some(settings.helpers))
                .on_press(|app: &mut App, tx: &mut Tx| app.flip(|s| s.helpers = !s.helpers, tx)),
        );
        tiles.push(
            tile(pal, "extra-services", &icons::PLUG, "Services", &services, None)
                .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Mcp, tx)),
        );
    }
    let shared: Vec<Share> = shares::offered(&app.state.read(), None).into_iter().map(|(.., share)| share).collect();
    if let Some(count) = shares::counted(&shared) {
        tiles.push(
            tile(pal, "extra-shares", &icons::BOOK, "From services", &count, None)
                .on_press(|app: &mut App, tx: &mut Tx| {
                    app.extras.open = false;
                    app.open_shares(tx);
                }),
        );
    }
    const GAP: f32 = 6.0;
    let across = match tiles.len() {
        _ if width < ROOMY => 2.0,
        few @ ..=ABREAST => few as f32,
        many => many.div_ceil(2) as f32,
    };
    let wide = (width - 2.0 * (EDGE + 1.0) - GAP * (across - 1.0)) / across;
    let tiles = row().w_full().gap(GAP).flex_wrap().children(tiles.into_iter().map(|tile| tile.w(wide.floor())));

    let think = option(
        pal,
        &icons::THINK,
        "Think first",
        settings.thinking.about(),
        segments(kit, "Think first", &["Auto", "Always", "Never"], settings.thinking as u64, |s, value| {
            s.thinking = Thinking::ALL[value as usize];
        }),
    );
    let acts = settings.use_tools.then(|| {
        let names = if width >= ROOMY { Access::label } else { Access::short };
        let names: Vec<&str> = Access::ALL.into_iter().filter(|mode| *mode != Access::Full).map(names).collect();
        option(
            pal,
            &icons::SHIELD,
            "When it acts",
            settings.access.about(),
            segments(kit, "When Orryn acts", &names, settings.access as u64, |s, value| {
                s.access = Access::ALL[value as usize];
            }),
        )
    });
    let plans = settings.use_tools.then(|| {
        option(
            pal,
            &icons::NOTES,
            "Plan first",
            PLANS,
            segments(kit, "Plan first", &["Off", "On"], u64::from(settings.plan_first), |s, value| {
                s.plan_first = value == 1;
            }),
        )
    });
    col()
        .key("extras-tray")
        .w_full()
        .max_h(room)
        .gap(4.0)
        .scroll(ScrollSpec::default())
        .transition(unfold())
        .child(tiles)
        .child(think)
        .children(acts)
        .children(plans)
        .children(settings.use_tools.then(|| skills(app, pal)))
}

fn tile(pal: &Pal, key: &'static str, glyph: &'static Icon, title: &str, state: &str, on: Option<bool>) -> El {
    let lit = on == Some(true);
    let tile = row()
        .key(key)
        .label(format!("{title}, {state}"))
        .focusable(true)
        .h(58.0)
        .px(14.0)
        .gap(12.0)
        .radius(ROUND / 2.0)
        .center_y()
        .fill(if lit { pal.accent_soft } else { pal.raised })
        .hover_brightness(1.08)
        .press_scale(0.97)
        .child(icon(glyph, 20.0).color(if lit { pal.accent } else { pal.secondary }).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(strong(title, 13.0, pal.text).w_full().truncate())
                .child(label(state, 12.0, if lit { pal.accent } else { pal.muted }).w_full().truncate()),
        );
    match on {
        Some(on) => tile.role("switch").checked(on),
        None => tile.role("button"),
    }
}

fn option(pal: &Pal, glyph: &'static Icon, title: &str, about: &str, control: El) -> El {
    col()
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(4.0)
        .child(
            row()
                .w_full()
                .min_h(32.0)
                .gap(10.0)
                .center_y()
                .child(icon(glyph, 18.0).color(pal.secondary).shrink())
                .child(label(title, 14.0, pal.text).truncate().grow(1.0).min_w(0.0))
                .child(control),
        )
        .child(label(about, 12.5, pal.muted).w_full().wrap().pl(28.0))
}

fn segments(kit: &Kit, name: &'static str, names: &[&str], at: u64, set: fn(&mut AppSettings, u64)) -> El {
    SegmentedControl::new(names, Some(at as usize).filter(|at| *at < names.len()))
        .label(name)
        .fit()
        .on_pick(move |app: &mut App, at, tx: &mut Tx| app.set_choice(set, at as u64, tx))
        .build(kit)
        .key(name)
}

fn skills(app: &App, pal: &Pal) -> El {
    let state = app.state.read();
    let mine: Vec<&str> = state
        .skills
        .iter()
        .filter(|skill| state.skill_on(skill) && skill.callable())
        .map(|skill| skill.name.as_str())
        .collect();
    let more = if mine.is_empty() { "Teach Orryn a skill" } else { "All skills" };
    let names = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .flex_wrap()
        .children(mine.into_iter().take(SKILLS).map(|name| {
            let start = format!("/{name} ");
            pill(pal, format!("extra-{name}"), format!("/{name}"), false)
                .on_press(move |app: &mut App, tx: &mut Tx| app.write(&start, tx))
        }))
        .child(
            pill(pal, "extra-skills", more, false)
                .fill(Color::TRANSPARENT)
                .border(1.0, pal.border_strong)
                .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Skills, tx)),
        );
    row()
        .w_full()
        .px(10.0)
        .pt(4.0)
        .pb(8.0)
        .gap(10.0)
        .child(row().h(36.0).center_y().child(icon(&icons::BOOK, 18.0).color(pal.secondary)))
        .child(names)
}

fn usage(app: &App, pal: &Pal, kit: &Kit, width: f32) -> Option<El> {
    if !app.state.read().settings.show_usage {
        return None;
    }
    let compact = width < ROOMY;
    let reading = app.meter.reading();
    let mut shown = Vec::new();
    if !compact || app.chat.pending() {
        for (name, history) in [("CPU", &reading.cpu), ("GPU", &reading.gpu)] {
            if compact && name == "GPU" {
                continue;
            }
            if let Some(now) = history.back() {
                shown.push(meter(pal, name, history, *now, width));
            }
        }
    }
    shown.extend(app.chat.context().map(|at| context_ring(pal, kit, at, compact)));
    let (gap, side) = if compact { (8.0, 4.0) } else { (14.0, 10.0) };
    (!shown.is_empty()).then(|| row().h(ROUND).gap(gap).px(side).center_y().shrink().children(shown))
}

fn meter(pal: &Pal, name: &'static str, history: &VecDeque<u8>, now: u8, width: f32) -> El {
    const TALL: f32 = 13.0;
    let narrow = width < ROOMY;
    let skip = history
        .len()
        .saturating_sub(if narrow { 5 } else { HISTORY });
    let mut bars = row().h(TALL).gap(1.5).items_end().shrink();
    for (index, value) in history.iter().enumerate().skip(skip) {
        let newest = index + 1 == history.len();
        bars = bars.child(
            el().w(2.5)
                .h((f32::from(*value) / 100.0 * TALL).max(2.0))
                .radius(1.25)
                .shrink()
                .fill(match (*value, newest) {
                    (90.., _) => pal.danger,
                    (_, true) => pal.accent,
                    _ => pal.accent.alpha(0.45),
                }),
        );
    }
    let mut line = row()
        .key(format!("meter-{name}"))
        .label(format!("{name} {now}%"))
        .help(if MOBILE && name == "CPU" {
            "CPU used by Orryn".to_string()
        } else {
            format!("{name} used on this device")
        })
        .gap(5.0)
        .center_y()
        .shrink()
        .child(label(name, 10.5, pal.muted))
        .child(bars);
    if !narrow {
        line = line.child(label(format!("{now}%"), 11.0, pal.secondary).w(30.0));
    }
    line
}

fn short_count(tokens: u32) -> String {
    match tokens {
        0..=999 => tokens.to_string(),
        1000..=9999 => format!("{:.1}k", tokens as f32 / 1000.0),
        _ => format!("{}k", tokens / 1000),
    }
}

fn context_ring(pal: &Pal, kit: &Kit, (used, size): (u32, u32), compact: bool) -> El {
    let share = used as f32 / size.max(1) as f32;
    let mut tint = kit.clone();
    tint.c.icon_muted = if share > 0.9 { pal.danger } else { pal.accent };
    row()
        .key("context-use")
        .role("button")
        .label(format!("Context: {used} of {size} tokens used"))
        .help("How much of the chat the model can hold is in use")
        .focusable(true)
        .h(40.0)
        .min_w(if compact { 28.0 } else { 0.0 })
        .gap(6.0)
        .center()
        .shrink()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let reading = app.meter.reading();
            let mut busy = String::new();
            for (name, history) in [("CPU", &reading.cpu), ("GPU", &reading.gpu)] {
                if let Some(now) = history.back() {
                    busy.push_str(&format!(" {name} {now}%."));
                }
            }
            app.say(
                format!(
                    "Context: {used} of {size} tokens ({:.0}%).{busy}",
                    share * 100.0
                ),
                tx,
            )
        })
        .child(ProgressCircle::new(share).size(18.0).build(&tint).shrink())
        .children((!compact).then(|| {
            label(
                format!("{} / {}", short_count(used), short_count(size)),
                11.0,
                pal.secondary,
            )
            .shrink()
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routines::Routine;
    use crate::skills::{Origin, Skill};

    fn app(text: &str) -> App {
        let mut app = super::super::sample_app();
        let skill = |name: &str, origin| Skill {
            name: name.into(),
            about: "What it does".into(),
            origin,
            ..Skill::default()
        };
        {
            let mut state = app.state.write();
            state.skills = vec![
                skill("weekly-report", Origin::Own),
                skill("device", Origin::Own),
                skill("slides", Origin::Other),
                skill("मेरी-रिपोर्ट", Origin::Added),
            ];
            state.settings.routines = vec![
                Routine { name: "Good morning".into(), ask: "What is on today?".into(), on: true, ..Routine::default() },
                Routine { name: "Good night".into(), ask: "Set the alarm".into(), on: false, ..Routine::default() },
            ];
        }
        app.composer = rune::TextEdit::new(text);
        app
    }

    fn titles(text: &str) -> Vec<String> {
        picks(&app(text)).into_iter().map(|pick| pick.title).collect()
    }

    #[test]
    fn a_slash_lists_what_can_be_called_and_narrows_as_you_type() {
        let all = titles("/");
        assert_eq!(all[..3], ["/weekly-report", "/मेरी-रिपोर्ट", "Good morning"]);
        assert_eq!(all.len(), 3 + COMMANDS.len());
        assert_eq!(titles("/we"), ["/weekly-report", "/web"]);
        assert_eq!(titles("/GOOD"), ["Good morning"]);
        assert_eq!(titles("/report"), ["/weekly-report"]);
        assert_eq!(titles("/मेरी"), ["/मेरी-रिपोर्ट"]);
        assert_eq!(titles("/mem"), ["/memories", "/remember"]);
        for quiet in ["", "hello", "/web cats", "and/or", "/nothing-like-it"] {
            assert!(titles(quiet).is_empty(), "{quiet}");
        }
    }

    fn share(kind: Kind, key: &str, title: &str) -> Share {
        Share { kind, key: key.into(), title: title.into(), ..Share::default() }
    }

    fn with_service(text: &str) -> App {
        let app = app(text);
        let way = crate::mcp::Way::Link { url: "https://notes.example/mcp".into(), headers: Default::default() };
        let mut server = crate::mcp::Server::new("Notes", way);
        server.shares = vec![share(Kind::Prompt, "review", "Weekly review"), share(Kind::File, "notes://plan", "Plan.md"), share(Kind::File, "notes://old", "Old plan.md")];
        app.state.write().servers = vec![server];
        app
    }

    #[test]
    fn prompts_of_a_service_are_under_the_slash_and_its_files_under_the_at_sign() {
        let names = |text: &str| picks(&with_service(text)).into_iter().map(|pick| pick.title).collect::<Vec<_>>();
        assert_eq!(names("/weekly"), ["/weekly-report", "Weekly review"]);
        assert_eq!(names("@"), ["Plan.md", "Old plan.md"]);
        assert_eq!(names("Compare it with @plan"), ["Plan.md", "Old plan.md"]);
        assert_eq!(names("नमस्ते @old"), ["Old plan.md"]);
        for quiet in ["me@plan", "@plan and", "@nothing-like-it"] {
            assert!(names(quiet).is_empty(), "{quiet}");
        }
        let app = with_service("@");
        let id = app.state.read().servers[0].id.clone();
        app.state.write().change_server(&id, |server| server.on = false);
        assert!(picks(&app).is_empty());
    }

    #[test]
    fn a_picked_file_leaves_its_name_where_it_was_asked_for() {
        let mut app = with_service("Read @pl today");
        app.composer.set_selection(8, 8);
        app.name_file("Plan.md");
        assert_eq!(app.composer.text, "Read Plan.md  today");
        let mut app = with_service("/weekly");
        app.name_file("");
        assert_eq!(app.composer.text, "");
    }

    #[test]
    fn every_command_in_the_list_is_one_orryn_knows() {
        for (name, _, words) in COMMANDS.iter().filter(|(name, ..)| !["web", "plan"].contains(name)) {
            let asked = format!("/{name}{}", if *words { " tea" } else { "" });
            assert!(crate::tools::parse_slash_tool(&asked).is_some(), "{asked}");
        }
    }

    #[test]
    fn escape_closes_the_controls_first_and_then_the_list_until_the_words_change() {
        let mut app = app("/w");
        app.extras.open = true;
        assert!(app.leave_extras() && !app.extras.open);
        assert!(app.leave_extras());
        assert!(picks(&app).is_empty());
        assert!(!app.leave_extras());
        app.composer.insert("e");
        assert_eq!(picks(&app).len(), 2);
    }
}
