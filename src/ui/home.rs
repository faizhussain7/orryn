use rune::{El, Tx, col, icon, row};

use super::logo::mark;
use super::motion::arrive;
use super::settings::Page;
use super::theme::{Kind, Pal, button, display, icon_button, label, pill, strong};
use super::{App, Layout, MOBILE, SHORT, Sheet, Tab, icons, voice};
use crate::device::human_bytes;
use crate::timers::{clock, now};
#[cfg(not(target_os = "android"))]
use crate::tools::DevicePerm;
use crate::voice::{LANGUAGES, Setup, download_size, name};

const DAY: &str = "What is on my calendar today, and what should I do first?";

fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Still up?",
    }
}

fn quick(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, name: &'static str) -> El {
    col()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .w(76.0)
        .gap(8.0)
        .items_center()
        .press_scale(0.95)
        .child(
            row()
                .size(48.0, 48.0)
                .radius(24.0)
                .center()
                .fill(pal.card)
                .border(1.0, pal.border)
                .hover(pal.raised)
                .child(icon(glyph, 19.0).color(pal.secondary)),
        )
        .child(label(name, 12.0, pal.secondary))
}

fn actions(pal: &Pal) -> El {
    row()
        .key("home-actions")
        .gap(8.0)
        .justify_center()
        .transition(arrive())
        .enter_delay(0.16)
        .child(quick(pal, "home-translate", &icons::TRANSLATE, "Translate").on_press(|app: &mut App, tx: &mut Tx| {
            app.sheet = Some(Sheet::Translate);
            app.tap(tx);
        }))
        .child(
            quick(pal, "home-day", &icons::SUN, "My day")
                .on_press(|app: &mut App, tx: &mut Tx| app.send(DAY.to_string(), tx)),
        )
        .child(
            quick(pal, "home-routines", &icons::ROUTINE, "Routines")
                .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Routines, tx)),
        )
        .child(
            quick(pal, "home-activity", &icons::ACTIVITY, "Activity")
                .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Activity, tx)),
        )
}

fn talk(app: &App, pal: &Pal, side: f32) -> El {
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
        .child(strong("Tap to talk", 15.0, pal.accent))
        .children(named.then(|| label("or say “Hey Orryn”", 12.5, pal.muted)))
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
    let size = human_bytes(download_size());
    let files = app.voice.files.now();
    let voiced = files == Setup::Ready;
    #[cfg(target_os = "android")]
    let helping = app.standing.chosen;
    #[cfg(not(target_os = "android"))]
    let helping = app.permissions.iter().any(|(perm, ok)| *perm == DevicePerm::Control && *ok);
    if ready && voiced && helping {
        return None;
    }
    let model = button(pal, "setup-model", "Choose", Kind::Primary)
        .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx));
    let voice = match &files {
        Setup::Getting(part) => label(format!("{}%", (part * 100.0) as u32), 14.0, pal.accent),
        _ => button(pal, "setup-voice", "Download", if ready { Kind::Primary } else { Kind::Secondary }).on_press(
            |app: &mut App, tx: &mut Tx| {
                let wake = app.wake();
                app.voice.files.get(wake);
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
    let help = button(pal, "setup-help", if MOBILE { "Choose" } else { "Allow" }, Kind::Secondary).on_press(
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
                        button(pal, "setup-later", if ready { "Hide" } else { "Later" }, Kind::Ghost)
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

fn ideas(app: &App, pal: &Pal, width: f32) -> El {
    let mut ideas = col().w_full().gap(8.0).items_center();
    let questions = app.suggest.questions();
    for (index, question) in questions.iter().take(3).enumerate() {
        let prompt = question.clone();
        ideas = ideas.child(
            row()
                .key(format!("starter-{index}"))
                .role("button")
                .label(question.clone())
                .focusable(true)
                .max_w(width)
                .min_h(38.0)
                .px(16.0)
                .py(9.0)
                .radius(19.0)
                .center_y()
                .fill(pal.card.alpha(0.75))
                .border(1.0, pal.border)
                .hover(pal.raised)
                .press_scale(0.97)
                .transition(arrive())
                .enter_delay(0.22 + 0.05 * index as f32)
                .on_press(move |app: &mut App, tx: &mut Tx| app.send(prompt.clone(), tx))
                .child(label(question.clone(), 13.0, pal.text).min_w(0.0).wrap()),
        );
    }
    if !questions.is_empty() && !app.suggest.thinking() {
        ideas = ideas.child(
            button(pal, "starter-refresh", "New ideas", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                let wake = app.wake();
                app.suggest.refresh(&app.state, wake);
                app.tap(tx);
            }),
        );
    }
    if app.suggest.thinking() && questions.len() < 3 {
        ideas = ideas.child(
            row()
                .key("starter-thinking")
                .h(30.0)
                .gap(8.0)
                .center_y()
                .transition(arrive())
                .child(mark(pal, "starter-mark", 16.0, !app.frozen))
                .child(label("Thinking of ideas…", 12.0, pal.muted)),
        );
    }
    ideas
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

pub fn view(app: &App, pal: &Pal, width: f32, layout: Layout) -> El {
    let ready = app.state.read().engine_ready;
    let column = width.min(540.0);
    let line = match (ready, MOBILE) {
        (true, true) => "Everything stays on this phone.",
        (true, false) => "Everything stays on this computer.",
        (false, _) => "Download a model once. After that it works offline.",
    };
    let setup = setup(app, pal, ready, column);
    let calm = setup.is_none();
    let side = match (calm, layout.height < 700.0) {
        (true, false) => 188.0,
        (true, true) => 148.0,
        _ => 116.0,
    };
    let mut page = col()
        .w(column)
        .grow(1.0)
        .gap(if calm { 24.0 } else { 18.0 })
        .pt(layout.under_bar + 14.0)
        .pb(app.footer_height + layout.over_dock + 16.0)
        .items_center()
        .justify_center()
        .child(
            col()
                .key("home-greeting")
                .items_center()
                .gap(8.0)
                .transition(arrive())
                .enter_delay(0.04)
                .child(display(greeting(app.hour()), 32.0, pal.text))
                .child(label(line, 13.5, pal.secondary).wrap()),
        );
    if ready && layout.height >= SHORT {
        page = page.child(talk(app, pal, side));
    }
    page = page.children(timers(app, pal, column));
    page = page.children(setup);
    if ready && calm {
        page = page.child(actions(pal)).child(ideas(app, pal, column));
    } else if !ready && calm {
        page = page.child(
            button(pal, "get-model", "Browse models", Kind::Primary)
                .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx)),
        );
    }
    page
}

fn spoken() -> Vec<&'static str> {
    let mut codes = Vec::new();
    for one in LANGUAGES {
        if !codes.contains(&one.code) {
            codes.push(one.code);
        }
    }
    codes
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
    let start = button(pal, "translate-start", "Start talking", if same { Kind::Secondary } else { Kind::Primary })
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
