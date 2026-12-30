use rune::{El, Tx, col, icon, row};

use super::chats::latest;
use super::motion::arrive;
use super::settings::{Face, Page};
use super::theme::{self, Pal, button, display, icon_button, label, pill, strong};
use super::{App, Layout, MOBILE, Sheet, TALK_KEYS, Tab, icons, offers, voice};
use crate::device::human_bytes;
use crate::state::OrrynState;
use crate::suggest::Kind;
use crate::timers::{clock, now};
#[cfg(not(target_os = "android"))]
use crate::tools::DevicePerm;
use crate::voice::{LANGUAGES, Setup, name};

const DAY: &str = "What is on my calendar today, and what should I do first?";
const ABOUT_PHOTO: [(Kind, &str); 4] = [
    (Kind::Learn, "What is in this photo?"),
    (Kind::Write, "Copy out all the words you can see"),
    (Kind::Yours, "What stands out, and what might I have missed?"),
    (Kind::Plan, "Make a list of everything shown here"),
];
const DESK: f32 = 720.0;
const LONGEST_NAME: usize = 16;
const TWO_LISTS: f32 = 560.0;
const ORB_ROOM: f32 = 420.0;
const CARDS_ROOM: f32 = 250.0;
const SHORTCUTS_ROOM: f32 = 310.0;

fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Still up?",
    }
}

fn called(greeting: &str, state: &OrrynState) -> String {
    let name = state.personal.profile.name.split_whitespace().next().filter(|name| name.chars().count() <= LONGEST_NAME);
    match name.filter(|_| state.settings.use_personal) {
        Some(name) if greeting.ends_with('?') => format!("{}, {name}?", greeting.trim_end_matches('?')),
        Some(name) => format!("{greeting}, {name}"),
        None => greeting.to_string(),
    }
}

type Act = fn(&mut App, &mut Tx);

type Shortcut = (&'static str, &'static str, &'static rune::Icon, Act);

const TALK: Shortcut = ("home-talk", "Talk", &icons::MIC, |app, tx| app.voice_talk(tx));

const SHORTCUTS: [Shortcut; 5] = [
    ("home-translate", "Translate", &icons::TRANSLATE, |app, tx| {
        app.sheet = Some(Sheet::Translate);
        app.tap(tx);
    }),
    ("home-notes", "Notes", &icons::NOTES, |app, tx| app.open_notes(tx)),
    ("home-day", "My day", &icons::SUN, |app, tx| app.send(DAY.to_string(), tx)),
    ("home-routines", "Routines", &icons::ROUTINE, |app, tx| app.open_setting(Page::Routines, tx)),
    ("home-activity", "Activity", &icons::ACTIVITY, |app, tx| app.open_setting(Page::Activity, tx)),
];

fn shortcut(pal: &Pal, (key, name, glyph, act): Shortcut) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .h(if MOBILE { 42.0 } else { 36.0 })
        .px(14.0)
        .gap(8.0)
        .radius(21.0)
        .center_y()
        .shrink()
        .border(1.0, pal.border_strong)
        .hover(pal.raised)
        .press_scale(0.96)
        .on_press(act)
        .child(icon(glyph, 16.0).color(pal.secondary))
        .child(label(name, 13.0, pal.text))
}

fn talk(app: &App, pal: &Pal, side: f32, words: bool) -> El {
    let named = app.state.read().settings.hey_orryn && app.voice.files.now() == Setup::Ready;
    col()
        .key("home-talk")
        .role("button")
        .label("Talk with Orryn")
        .focusable(true)
        .items_center()
        .gap(12.0)
        .press_scale(0.97)
        .transition(arrive())
        .enter_delay(0.1)
        .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx))
        .child(voice::resting(app, pal, side))
        .children(words.then(|| strong("Tap to talk", 15.0, pal.accent)))
        .children((words && named).then(|| label("or say “Hey Orryn”", 12.5, pal.muted)))
}

fn step(pal: &Pal, at: usize, done: bool, title: &str, hint: String, act: Option<El>) -> El {
    let badge = row().size(26.0, 26.0).radius(13.0).center().shrink();
    let badge = if done {
        badge.fill(pal.accent_soft).child(icon(&icons::CHECK, 14.0).color(pal.accent))
    } else {
        badge.border(1.0, pal.border_strong).child(label(at.to_string(), 12.5, pal.secondary))
    };
    let ink = if done { pal.muted } else { pal.text };
    row()
        .key(format!("setup-{at}"))
        .w_full()
        .min_h(56.0)
        .gap(12.0)
        .center_y()
        .child(badge)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 14.0, ink).w_full().wrap())
                .children((!done).then(|| label(hint, 12.5, pal.muted).w_full().wrap())),
        )
        .children(act.filter(|_| !done).map(|act| act.shrink()))
}

fn setup(app: &App, pal: &Pal, ready: bool, width: f32) -> Option<El> {
    if app.state.read().settings.set_up {
        return None;
    }
    let size = human_bytes(app.voice.needs());
    let files = app.voice.files.now();
    let voiced = files == Setup::Ready;
    #[cfg(target_os = "android")]
    let helping = app.standing.chosen;
    #[cfg(not(target_os = "android"))]
    let helping = app.permissions.iter().any(|(perm, ok)| *perm == DevicePerm::Control && *ok);
    if ready && voiced && helping {
        return None;
    }
    let model = button(pal, "setup-model", "Choose", theme::Kind::Primary)
        .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx));
    let voice = match &files {
        Setup::Getting(part) => label(format!("{}%", (part * 100.0) as u32), 14.0, pal.accent),
        _ => button(pal, "setup-voice", "Download", if ready { theme::Kind::Primary } else { theme::Kind::Secondary }).on_press(
            |app: &mut App, tx: &mut Tx| {
                app.voice.get_files(&app.wake());
                tx.request_poll();
            },
        ),
    };
    let voice_hint = match files {
        Setup::Failed(problem) => problem,
        Setup::Getting(_) => "You can keep using Orryn meanwhile".into(),
        _ => format!("Speak and hear answers in your language. {size}, once"),
    };
    #[cfg(target_os = "android")]
    let (title, hint) = (
        "Make Orryn your phone's assistant",
        "Hold the power button or swipe from a corner to open it in any app",
    );
    #[cfg(not(target_os = "android"))]
    let (title, hint) = (
        "Let Orryn work in other apps",
        "It can read a screen you ask about and type what you dictate",
    );
    let help = button(pal, "setup-help", if MOBILE { "Choose" } else { "Allow" }, theme::Kind::Secondary).on_press(
        |app: &mut App, tx: &mut Tx| {
            #[cfg(target_os = "android")]
            crate::platform::assist::choose();
            app.tap(tx);
            #[cfg(not(target_os = "android"))]
            app.grant(DevicePerm::Control, tx);
        },
    );
    Some(
        col()
            .key("home-setup")
            .w(width)
            .px(18.0)
            .pt(14.0)
            .pb(10.0)
            .gap(4.0)
            .radius(22.0)
            .fill(pal.card)
            .border(1.0, pal.border)
            .transition(arrive())
            .enter_delay(0.12)
            .child(
                row()
                    .w_full()
                    .h(36.0)
                    .center_y()
                    .child(display("Get Orryn ready", 19.0, pal.text).grow(1.0))
                    .child(
                        button(pal, "setup-later", if ready { "Hide" } else { "Later" }, theme::Kind::Ghost)
                            .on_press(|app: &mut App, tx: &mut Tx| app.flip(|s| s.set_up = true, tx)),
                    ),
            )
            .child(step(
                pal,
                1,
                ready,
                "Choose a model",
                "It answers on this device, without internet".into(),
                Some(model),
            ))
            .child(step(pal, 2, voiced, "Give it a voice", voice_hint, Some(voice)))
            .child(step(pal, 3, helping, title, hint.into(), Some(help))),
    )
}

fn glyph(kind: Kind) -> &'static rune::Icon {
    match kind {
        Kind::Write => &icons::EDIT,
        Kind::Plan => &icons::ACTIVITY,
        Kind::Learn => &icons::THINK,
        Kind::Make => &icons::TOOL,
        Kind::Yours => &icons::SPARK,
    }
}

fn ideas(app: &App) -> Vec<(Kind, String)> {
    if app.chat.photos.is_empty() {
        return app.suggest.ideas(day());
    }
    ABOUT_PHOTO.map(|(kind, text)| (kind, text.to_string())).to_vec()
}

fn day() -> usize {
    use chrono::Datelike;
    chrono::Local::now().num_days_from_ce() as usize
}

fn fresh(pal: &Pal) -> El {
    icon_button(pal, "ideas-new", &icons::RETRY, "New ideas").size(30.0, 30.0).radius(15.0).on_press(
        |app: &mut App, tx: &mut Tx| {
            let wake = app.wake();
            app.suggest.refresh(&app.state, wake);
            app.tap(tx);
        },
    )
}

fn heading(pal: &Pal, name: &str, act: Option<El>) -> El {
    row().w_full().h(32.0).pl(12.0).pr(4.0).center_y().child(label(name, 13.0, pal.muted).grow(1.0)).children(act)
}

fn entry(pal: &Pal, key: String, glyph: &'static rune::Icon, text: String, when: Option<String>) -> El {
    row()
        .key(key)
        .role("button")
        .label(text.clone())
        .focusable(true)
        .w_full()
        .min_h(40.0)
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .radius(14.0)
        .center_y()
        .hover(pal.raised)
        .press_scale(0.985)
        .child(icon(glyph, 16.0).color(pal.muted).shrink())
        .child(label(text, 13.5, pal.text).truncate().grow(1.0).min_w(0.0))
        .children(when.map(|when| label(when, 12.0, pal.muted).shrink()))
}

fn lists(app: &App, pal: &Pal, width: f32) -> El {
    let before = latest(app, 4);
    let beside = width >= TWO_LISTS && !before.is_empty();
    let side = if beside { (width - 20.0) / 2.0 } else { width };
    let list = |key: &'static str, delay: f32| {
        col().key(key).w(side).shrink().gap(2.0).transition(arrive()).enter_delay(delay)
    };
    let mut asks = list("home-ideas", 0.16).child(if app.chat.photos.is_empty() {
        heading(pal, "Try asking", Some(fresh(pal)))
    } else {
        heading(pal, "Ask about the photo", None)
    });
    for (at, (kind, text)) in ideas(app).into_iter().enumerate() {
        let prompt = text.clone();
        asks = asks.child(
            entry(pal, format!("idea-{at}"), glyph(kind), text, None)
                .on_press(move |app: &mut App, tx: &mut Tx| app.send(prompt.clone(), tx)),
        );
    }
    let mut recent = list("home-recent", 0.2).child(heading(pal, "Pick up again", None));
    for (id, title, when) in before {
        recent = recent.child(
            entry(pal, format!("again-{id}"), &icons::CHAT, title, Some(when))
                .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&id, tx)),
        );
    }
    let all = if beside { row().items_start() } else { col() };
    all.w(width).gap(if beside { 20.0 } else { 14.0 }).child(asks).children((beside).then_some(recent))
}

fn cards(app: &App, pal: &Pal) -> El {
    let one = |key: String, glyph: &'static rune::Icon, text: String, note: Option<String>, tint: rune::Color| {
        col()
            .key(key)
            .role("button")
            .label(text.clone())
            .focusable(true)
            .w(158.0)
            .h(92.0)
            .shrink()
            .padding(13.0)
            .gap(9.0)
            .radius(20.0)
            .fill(pal.card)
            .border(1.0, pal.border)
            .press_scale(0.97)
            .press_fill(pal.raised)
            .child(
                row()
                    .w_full()
                    .gap(7.0)
                    .center_y()
                    .child(icon(glyph, 16.0).color(tint).shrink())
                    .children(note.map(|note| label(note, 12.0, pal.muted).truncate().min_w(0.0))),
            )
            .child(label(text, 13.0, pal.text).w_full().max_lines(2))
    };
    let mut line = row()
        .key("home-cards")
        .w_full()
        .gap(10.0)
        .shrink()
        .scroll_x()
        .transition(arrive())
        .enter_delay(0.16);
    if app.chat.photos.is_empty() {
        line = line.children(offers::cards(app, pal));
    }
    for (id, title, when) in latest(app, 1).into_iter().filter(|_| app.chat.photos.is_empty()) {
        line = line.child(
            one("again".into(), &icons::HISTORY, title, Some(format!("Pick up, {when}")), pal.accent)
                .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&id, tx)),
        );
    }
    for (at, (kind, text)) in ideas(app).into_iter().enumerate() {
        let prompt = text.clone();
        line = line.child(
            one(format!("idea-{at}"), glyph(kind), text, None, pal.secondary)
                .on_press(move |app: &mut App, tx: &mut Tx| app.send(prompt.clone(), tx)),
        );
    }
    line
}

fn timers(app: &App, pal: &Pal, width: f32) -> Vec<El> {
    app.spoken_timers()
        .into_iter()
        .map(|timer| {
            let id = timer.id.clone();
            row()
                .key(format!("home-{id}"))
                .w(width)
                .h(52.0)
                .pl(16.0)
                .pr(8.0)
                .gap(12.0)
                .radius(18.0)
                .center_y()
                .fill(pal.card)
                .border(1.0, pal.border)
                .transition(arrive())
                .child(icon(&icons::BELL, 17.0).color(pal.accent))
                .child(label(timer.name.clone(), 14.0, pal.secondary).truncate().grow(1.0).min_w(0.0))
                .child(strong(clock(timer.left(now())), 17.0, pal.text).shrink())
                .child(
                    icon_button(pal, format!("home-off-{id}"), &icons::CLOSE, "Cancel this timer")
                        .on_press(move |app: &mut App| app.timers.cancel(&id)),
                )
        })
        .collect()
}

fn promise(state: &OrrynState, ready: bool) -> String {
    if let Some((account, model)) = state.in_cloud() {
        let place = if account.here(model) { "on your own network" } else { "outside this device" };
        return format!("{} answers from {}, {place}", model.name, account.place(model));
    }
    match (ready, MOBILE) {
        (true, true) => "Answers are made on this phone",
        (true, false) => "Answers are made on this computer",
        (false, _) => "Download a model once. After that it works offline",
    }
    .into()
}

fn hello(app: &App, pal: &Pal, ready: bool, size: f32) -> El {
    col()
        .key("home-greeting")
        .gap(6.0)
        .min_w(0.0)
        .transition(arrive())
        .enter_delay(0.04)
        .child(display(called(greeting(app.hour()), &app.state.read()), size, pal.text).wrap())
        .child(label(promise(&app.state.read(), ready), 13.5, pal.secondary).wrap())
        .children(super::projects::chip(app, pal).map(|chip| row().w_full().pt(6.0).child(chip)))
}

fn mine(app: &App, pal: &Pal, size: f32) -> Option<El> {
    let face = {
        let state = app.state.read();
        Some(Face::from(&state.personal.profile)).filter(|face| state.settings.use_personal && !face.blank())?
    };
    Some(
        row()
            .key("home-me")
            .role("button")
            .label("Personalize")
            .help("Personalize")
            .focusable(true)
            .shrink()
            .radius(size / 2.0)
            .press_scale(0.94)
            .transition(arrive())
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.open_setting(Page::Personalize, tx);
                app.tap(tx);
            })
            .child(face.draw(app, pal, size)),
    )
}

fn browse(pal: &Pal) -> El {
    button(pal, "get-model", "Browse models", theme::Kind::Primary)
        .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx))
}

pub fn desk(app: &App, pal: &Pal, width: f32, composer: El) -> El {
    let ready = app.state.read().engine_ready;
    let column = width.min(DESK);
    let setup = setup(app, pal, ready, column).filter(|_| app.chat.photos.is_empty());
    let keys = row()
        .key("home-talk")
        .role("button")
        .label("Talk with Orryn")
        .help("Talk with Orryn")
        .focusable(true)
        .gap(14.0)
        .center_y()
        .shrink()
        .press_scale(0.97)
        .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx))
        .child(
            col()
                .items_end()
                .gap(3.0)
                .child(strong("Talk", 14.0, pal.accent))
                .child(label(format!("Hold {TALK_KEYS}"), 12.0, pal.muted)),
        )
        .child(voice::resting(app, pal, 76.0));
    let mut page = col()
        .w(column)
        .grow(1.0)
        .gap(18.0)
        .py(28.0)
        .justify_center()
        .child(
            row()
                .w_full()
                .gap(20.0)
                .px(8.0)
                .center_y()
                .children(mine(app, pal, 60.0))
                .child(hello(app, pal, ready, 36.0).grow(1.0))
                .children(ready.then_some(keys)),
        )
        .child(composer);
    page = page.children(timers(app, pal, column));
    if ready && app.chat.photos.is_empty() {
        page = page.child(
            row()
                .key("home-shortcuts")
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .transition(arrive())
                .enter_delay(0.12)
                .children(SHORTCUTS.map(|one| shortcut(pal, one))),
        );
    }
    if ready {
        if app.chat.photos.is_empty() {
            page = page.children(offers::list(app, pal, column));
        }
        page = page.child(lists(app, pal, column));
    } else if setup.is_none() {
        page = page.child(row().w_full().child(browse(pal)));
    }
    page.children(setup)
}

pub fn view(app: &App, pal: &Pal, width: f32, layout: Layout) -> El {
    let ready = app.state.read().engine_ready;
    let column = width.min(540.0);
    let setup = setup(app, pal, ready, column).filter(|_| app.chat.photos.is_empty());
    let room = layout.height - app.footer_height - layout.over_dock - layout.under_bar;
    let calm = setup.is_none();
    let orb = ready && calm && room >= ORB_ROOM;
    let side = match room {
        560.0.. => 176.0,
        460.0.. => 132.0,
        _ => 88.0,
    };
    let mut page = col()
        .w(column)
        .grow(1.0)
        .gap(18.0)
        .pt(layout.under_bar + 22.0)
        .pb(app.footer_height + layout.over_dock + 12.0)
        .child(row().w_full().px(4.0).gap(12.0).child(hello(app, pal, ready, 34.0).grow(1.0)).children(mine(app, pal, 44.0)));
    let middle = col().w_full().grow(1.0).center().py(8.0);
    page = page.child(if orb {
        middle.child(talk(app, pal, side, room >= 460.0))
    } else if !ready && calm {
        middle.child(browse(pal))
    } else {
        middle
    });
    page = page.children(timers(app, pal, column));
    page = page.children(setup);
    if ready && room >= CARDS_ROOM {
        page = page.child(cards(app, pal));
    }
    if ready && calm && room >= SHORTCUTS_ROOM && app.chat.photos.is_empty() {
        page = page.child(
            row()
                .key("home-shortcuts")
                .w_full()
                .gap(8.0)
                .shrink()
                .scroll_x()
                .transition(arrive())
                .enter_delay(0.2)
                .children((!orb).then(|| shortcut(pal, TALK)))
                .children(SHORTCUTS.map(|one| shortcut(pal, one))),
        );
    }
    page
}

fn spoken() -> Vec<&'static str> {
    LANGUAGES.iter().map(|one| one.code).collect()
}

fn sides(app: &App) -> (&'static str, &'static str) {
    let all = spoken();
    let mine = all.iter().copied().find(|code| *code == app.voice.language).unwrap_or("en");
    let other = if mine == "en" { "es" } else { "en" };
    let picked = |key: &str, usual| app.picks.get(key).and_then(|at| all.get(*at).copied()).unwrap_or(usual);
    (picked("translate-0", mine), picked("translate-1", other))
}

pub fn translate(app: &App, pal: &Pal) -> El {
    let (one, two) = sides(app);
    let side = app.picks.get("translate-side").copied().unwrap_or(1).min(1);
    let slot = |at: usize, code: &str| {
        let on = side == at;
        col()
            .key(format!("translate-slot-{at}"))
            .role("button")
            .a11y_selected(on)
            .label(format!("Language {}, {}", at + 1, name(code).unwrap_or("English")))
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .px(16.0)
            .py(12.0)
            .gap(2.0)
            .radius(18.0)
            .fill(if on { pal.accent_soft } else { pal.raised })
            .border(1.0, if on { pal.accent } else { pal.border })
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.picks.insert("translate-side".into(), at);
                app.tap(tx);
            })
            .child(label(if at == 0 { "You" } else { "Them" }, 12.0, pal.muted))
            .child(strong(name(code).unwrap_or("English"), 16.0, pal.text).truncate())
    };
    let mut all = row().w_full().gap(8.0).flex_wrap();
    for (at, code) in spoken().into_iter().enumerate() {
        let on = code == if side == 0 { one } else { two };
        all = all.child(pill(pal, format!("translate-{code}"), name(code).unwrap_or(code), on).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.picks.insert(format!("translate-{side}"), at);
                app.tap(tx);
            },
        ));
    }
    let same = one == two;
    let start = button(pal, "translate-start", "Start talking", if same { theme::Kind::Secondary } else { theme::Kind::Primary })
        .w_full()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            if one == two {
                return app.say("Pick two different languages", tx);
            }
            app.sheet = None;
            app.voice_translate(Some((one.to_string(), two.to_string())), tx);
        });
    col()
        .w_full()
        .gap(16.0)
        .child(
            label(
                "Speak either language. Orryn says it in the other one, using your own model.",
                13.5,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        )
        .child(row().w_full().gap(8.0).child(slot(0, one)).child(slot(1, two)))
        .child(start)
        .child(all)
}

pub(super) fn pair(pal: &Pal, pair: &str, off: El) -> El {
    row()
        .key("pair-line")
        .h(36.0)
        .pl(14.0)
        .pr(4.0)
        .shrink()
        .transition(arrive())
        .gap(8.0)
        .radius(17.0)
        .center_y()
        .fill(pal.accent_soft)
        .child(icon(&icons::TRANSLATE, 15.0).color(pal.accent))
        .child(label(pair.to_string(), 13.0, pal.text))
        .child(off)
}

pub(super) fn close_pair(pal: &Pal) -> El {
    icon_button(pal, "pair-off", &icons::CLOSE, "Stop translating").size(28.0, 28.0).radius(14.0)
}

#[cfg(target_os = "android")]
pub(super) fn standing(app: &App) -> bool {
    app.setting == Some(Page::Voice) || app.tab == Tab::Chat && !app.state.read().settings.set_up
}

#[cfg(test)]
mod tests {
    use super::{called, promise};
    use crate::cloud::{Account, Model, Service, model_id};
    use crate::state::OrrynState;

    fn promised(service: Service, base: &str) -> String {
        let mut state = OrrynState::ephemeral();
        let model = Model { id: "large".into(), name: "Large".into(), ..Model::default() };
        let account = Account { models: vec![model], ..Account::new(service, base, "key") };
        state.use_model(model_id(&account.id, "large"));
        state.clouds.push(account);
        promise(&state, true)
    }

    #[test]
    fn the_user_is_greeted_by_first_name() {
        let mut state = OrrynState::ephemeral();
        let greet = |state: &OrrynState| (called("Good morning", state), called("Still up?", state));
        assert_eq!(greet(&state), ("Good morning".into(), "Still up?".into()));
        for (name, first) in [("Sara Khan", "Sara"), ("سارة خان", "سارة")] {
            state.personal.profile.name = name.into();
            assert_eq!(greet(&state), (format!("Good morning, {first}"), format!("Still up, {first}?")));
        }
        state.settings.use_personal = false;
        assert_eq!(greet(&state).0, "Good morning");
    }

    #[test]
    fn privacy_is_promised_only_when_it_is_true() {
        assert!(promise(&OrrynState::ephemeral(), true).starts_with("Answers are made on this"));
        assert_eq!(promised(Service::Groq, ""), "Large answers from Groq, outside this device");
        assert_eq!(promised(Service::Other, "http://192.168.1.5:11434/v1"), "Large answers from 192.168.1.5, on your own network");
    }
}
