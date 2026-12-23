use std::sync::atomic::Ordering;

use rune::{El, Tx, col, el, icon, row};
use rune_kit::{Kit, Switch};

use super::super::theme::{Kind, Pal, button, display, label, pill, strong};
use super::super::{App, MOBILE, Sheet, icons, logo};
use super::rows::{choice, fact, fold, group, leads, line, pressable, switch, system};
use super::{Page, about, activity, mobile, routines};
use crate::access::Access;
use crate::device::human_bytes;
use crate::state::AppSettings;
use crate::thinking::Thinking;
use crate::tools;
use crate::update::{Phase, supported};
use crate::voice::Setup;

pub fn page(app: &App, pal: &Pal, kit: &Kit, page: Page, width: f32) -> El {
    let settings = app.state.read().settings.clone();
    let body = col().w_full().shrink().gap(24.0);
    let parts = match page {
        Page::Assistant => assistant(app, pal, kit, &settings),
        Page::Voice => voice(app, pal, kit, &settings),
        Page::Routines => routines::page(app, pal, kit),
        Page::Activity => activity::page(app, pal),
        Page::Replies => replies(pal, kit, &settings),
        Page::Web => web(pal, kit, &settings),
        Page::General => general(app, pal, kit, &settings, width),
        Page::Alerts => alerts(pal, kit, &settings),
        Page::Permissions => permissions(app, pal),
        Page::Storage => storage(app, pal, kit, &settings, width),
        Page::Updates => updates(app, pal, kit, &settings),
        Page::Help => about::help(app, pal),
        Page::Support => about::support(app, pal, width),
        Page::About => about::about(app, pal),
    };
    body.children(parts)
}

fn assistant(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    let tools_hint = if app.tools_built_in() {
        ""
    } else {
        "The model you use was not made for tools, so it may miss some requests"
    };
    let modes = [Access::Ask, Access::Edits, Access::Run, Access::Full].map(|mode| {
        let on = settings.access == mode;
        let meaning = mode.meaning();
        let meaning = meaning.split_once(": ").map_or(meaning, |(_, rest)| rest);
        let mut capital = meaning.chars();
        let meaning = capital.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + capital.as_str());
        let mark = if on {
            icon(&icons::CHECK, 18.0).color(pal.accent)
        } else {
            el().size(18.0, 18.0)
        };
        pressable(pal, line(pal, mode.label(), meaning, mark), mode.label())
            .role("radio")
            .checked(on)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.set_choice(
                    |s, value| {
                        s.access = match value {
                            1 => Access::Edits,
                            2 => Access::Run,
                            3 => Access::Full,
                            _ => Access::Ask,
                        }
                    },
                    mode as u64,
                    tx,
                );
            })
    });
    vec![
        group(
            pal,
            "",
            "Memory uses what you saved in the vault. Tools let the model use this device when you ask.",
            [
                switch(pal, kit, "Memory", "", settings.use_memory, |s| s.use_memory = !s.use_memory),
                switch(pal, kit, "Device tools", tools_hint, settings.use_tools, |s| s.use_tools = !s.use_tools),
            ],
        ),
        group(pal, "When Orryn acts", "", modes),
        group(
            pal,
            "Thinking",
            "Automatic thinks only when a request needs more than a quick answer.",
            [
                choice(
                    app,
                    pal,
                    "Think first",
                    &[("Automatic", 0), ("Always", 1), ("Never", 2)],
                    settings.thinking as u64,
                    |s, value| {
                        s.thinking = match value {
                            1 => Thinking::On,
                            2 => Thinking::Off,
                            _ => Thinking::Auto,
                        }
                    },
                ),
                choice(
                    app,
                    pal,
                    "Longest thought",
                    &[("No limit", 0), ("Short", 512), ("Medium", 2048), ("Long", 8192)],
                    settings.thinking_limit as u64,
                    |s, value| s.thinking_limit = value as usize,
                ),
            ],
        ),
    ]
}

fn voice(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    let files = app.voice.files.now();
    let size = human_bytes(crate::voice::download_size());
    let ready = files == Setup::Ready;
    let (title, hint, control) = match files {
        Setup::Ready => (
            "Talk with Orryn",
            "What you say stays on this device".to_string(),
            button(pal, "voice-try", "Talk", Kind::Primary)
                .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx)),
        ),
        Setup::Getting(part) => (
            "Getting the voice",
            format!("{}% of {size}", (part * 100.0) as u32),
            button(pal, "voice-stop-get", "Cancel", Kind::Secondary)
                .on_press(|app: &mut App| app.voice.files.stop()),
        ),
        other => (
            "Talk with Orryn",
            match other {
                Setup::Failed(problem) => problem,
                _ => format!("Speak in your own language and hear the answer. Needs {size} once"),
            },
            button(pal, "voice-get-files", "Download", Kind::Primary).on_press(
                |app: &mut App, tx: &mut Tx| {
                    let wake = app.wake();
                    app.voice.files.get(wake);
                    tx.request_poll();
                },
            ),
        ),
    };
    let mut parts = vec![group(pal, "", "", [line(pal, title, hint, control)])];
    #[cfg(target_os = "android")]
    parts.push(outside(app, pal, kit, ready));
    if !ready {
        return parts;
    }
    const VOICES: [(&str, u64); 10] = [
        ("1", 0),
        ("2", 1),
        ("3", 2),
        ("4", 3),
        ("5", 4),
        ("6", 5),
        ("7", 6),
        ("8", 7),
        ("9", 8),
        ("10", 9),
    ];
    parts.push(group(
        pal,
        "Language and sound",
        "On Automatic, Orryn works out which language you speak and answers in it.",
        [
            languages(app, pal, settings),
            choice(app, pal, "Voice", &VOICES, u64::from(settings.voice_number), |s, value| {
                s.voice_number = value as u8
            }),
            choice(
                app,
                pal,
                "Hindi or Urdu",
                &[("Answer in Hindi", 0), ("Answer in Urdu", 1)],
                u64::from(settings.speak_urdu),
                |s, value| s.speak_urdu = value == 1,
            ),
        ],
    ));
    let mut free = vec![
        switch(
            pal,
            kit,
            "Hey Orryn",
            "Say the name to start. The microphone stays on while Orryn is open",
            settings.hey_orryn,
            |s| s.hey_orryn = !s.hey_orryn,
        ),
        switch(
            pal,
            kit,
            "Say upcoming events",
            "10 minutes before they start",
            settings.voice_reminders,
            |s| s.voice_reminders = !s.voice_reminders,
        ),
    ];
    if !MOBILE {
        free.push(line(pal, "Hold to talk from any app", "", keys(pal, super::super::TALK_KEYS)));
        free.push(line(
            pal,
            "Dictate into any app",
            "Hold, speak, let go. The words are typed where your cursor is",
            keys(pal, super::super::DICTATE_KEYS),
        ));
    }
    parts.push(group(pal, "Hands-free", "", free));
    parts.push(group(
        pal,
        "",
        "",
        [leads(pal, "Live translation", "Orryn says each side in the other language").on_press(
            |app: &mut App, tx: &mut Tx| {
                app.sheet = Some(Sheet::Translate);
                app.tap(tx);
            },
        )],
    ));
    parts.push(group(
        pal,
        "",
        "",
        [line(
            pal,
            "Voice files",
            format!("{size} on this device"),
            button(pal, "voice-remove", "Remove", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| {
                app.close_voice(tx);
                app.voice.files.remove();
                app.say("Voice files removed", tx);
            }),
        )],
    ));
    parts
}

#[cfg(target_os = "android")]
fn outside(app: &App, pal: &Pal, kit: &Kit, ready: bool) -> El {
    use crate::platform::assist;
    let chosen = app.standing.chosen;
    let listening = app.standing.listening;
    let flip = move |app: &mut App, tx: &mut Tx| {
        app.background(move || {
            use crate::platform::permissions;
            let heard = listening || permissions::check("microphone") || permissions::request("microphone");
            let shown = listening
                || !heard
                || permissions::check("notifications")
                || permissions::request("notifications");
            let problem = match heard {
                false => "Orryn needs the microphone for this",
                true if !assist::listen(!listening) && !listening => "Choose Orryn as the phone's assistant first",
                true if !shown => "Orryn is listening. Allow notifications to turn it off from any app",
                true => "",
            };
            (problem.into(), None)
        });
        app.tap(tx);
    };
    let mut lines = vec![
        line(
            pal,
            "Your phone's assistant",
            if chosen {
                "Hold the power button or swipe from a corner to open Orryn"
            } else {
                "Choose Orryn to open it over any app"
            },
            button(
                pal,
                "assist-choose",
                if chosen { "Change" } else { "Choose" },
                if chosen { Kind::Secondary } else { Kind::Primary },
            )
            .on_press(|app: &mut App, tx: &mut Tx| {
                assist::choose();
                app.tap(tx);
            }),
        ),
    ];
    if ready {
        lines.push(line(
            pal,
            "Hey Orryn in other apps",
            "The microphone stays on, with a notification that turns it off",
            Switch::new(listening)
                .label("Hey Orryn in other apps")
                .hide_label()
                .on_toggle_tx(flip)
                .build(kit)
                .key("switch-assist-listen"),
        ));
    }
    if app.standing.tile {
        lines.push(line(
            pal,
            "Quick settings button",
            "Talk from the panel at the top of the screen",
            button(pal, "assist-tile", "Add", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                assist::tile();
                app.tap(tx);
            }),
        ));
    }
    group(pal, "Outside the app", "", lines)
}

fn languages(app: &App, pal: &Pal, settings: &AppSettings) -> El {
    let chosen = &settings.languages;
    let name = |one: &'static crate::voice::Language| if one.code == "hi" { "Hindi and Urdu" } else { one.name };
    let mut shown: Vec<&'static crate::voice::Language> = Vec::new();
    for one in crate::voice::LANGUAGES {
        if one.code != "ur" && !shown.iter().any(|seen| seen.code == one.code) {
            shown.push(one);
        }
    }
    let value = match chosen.as_slice() {
        [] => "Automatic".to_string(),
        [one] => shown.iter().find(|tongue| tongue.code == one).map_or(one.clone(), |tongue| name(tongue).to_string()),
        many => format!("{} languages", many.len()),
    };
    let set = |change: fn(&mut Vec<String>, &str), code: &'static str| {
        move |app: &mut App, tx: &mut Tx| {
            {
                let mut state = app.state.write();
                change(&mut state.settings.languages, code);
                state.save_settings();
            }
            app.tap(tx);
            tx.request_poll();
        }
    };
    fold(app, pal, "Languages you speak", value, || {
        let mut pills = row().w_full().gap(8.0).flex_wrap().child(
            pill(pal, "language-auto", "Automatic", chosen.is_empty()).on_press(set(|list, _| list.clear(), "")),
        );
        for one in shown {
            let on = chosen.iter().any(|code| code == one.code);
            pills = pills.child(pill(pal, format!("language-{}", one.code), name(one), on).on_press(set(
                |list, code| match list.iter().position(|one| one == code) {
                    Some(at) => drop(list.remove(at)),
                    None => list.push(code.to_string()),
                },
                one.code,
            )));
        }
        pills
    })
}

fn replies(pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    vec![
        group(
            pal,
            "",
            "",
            [
                switch(
                    pal,
                    kit,
                    "Rich replies",
                    "Tables, charts, quizzes and timers you can use",
                    settings.show_cards,
                    |s| s.show_cards = !s.show_cards,
                ),
                switch(pal, kit, "Stream replies", "Words appear as they are written", settings.stream_replies, |s| {
                    s.stream_replies = !s.stream_replies
                }),
                switch(
                    pal,
                    kit,
                    "Follow-up ideas",
                    "Suggests next questions, and slows the next reply a little",
                    settings.follow_ups,
                    |s| s.follow_ups = !s.follow_ups,
                ),
            ],
        ),
        group(
            pal,
            "Message box",
            "",
            [switch(pal, kit, "Show usage", "How much context, CPU and GPU is in use", settings.show_usage, |s| {
                s.show_usage = !s.show_usage
            })],
        ),
    ]
}

fn web(pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    let mut parts = vec![group(
        pal,
        "",
        "The model searches only when it needs to. With this off, Orryn stays offline in chat.",
        [switch(pal, kit, "Web search", "", settings.web_search, |s| s.web_search = !s.web_search)],
    )];
    parts.push(group(
        pal,
        "Orryn's browser",
        "Turning this off deletes the sign-ins it kept.",
        [switch(pal, kit, "Keep browser sign-ins", "", settings.keep_logins, |s| {
            s.keep_logins = !s.keep_logins;
            if !s.keep_logins {
                crate::browse::wipe();
            }
        })],
    ));
    if MOBILE {
        parts.push(group(pal, "", "", [system(pal, "internet", "Wi-Fi and mobile data")]));
    }
    parts
}

fn sample(shade: Pal, width: f32, height: f32) -> El {
    let bar = |w: f32, color| el().w(w).h(5.0).radius(2.5).fill(color);
    col()
        .size(width, height)
        .padding(10.0)
        .gap(7.0)
        .fill(shade.bg)
        .child(row().w_full().justify_end().child(el().w(width * 0.42).h(11.0).radius(5.5).fill(shade.bubble)))
        .child(bar(width * 0.55, shade.muted.alpha(0.7)))
        .child(bar(width * 0.38, shade.muted.alpha(0.45)))
        .child(el().grow(1.0))
        .child(
            row()
                .w_full()
                .h(14.0)
                .px(4.0)
                .radius(7.0)
                .center_y()
                .justify_end()
                .fill(shade.card)
                .border(1.0, shade.border)
                .child(el().size(7.0, 7.0).radius(3.5).fill(shade.accent)),
        )
}

fn themes(pal: &Pal, settings: &AppSettings, width: f32) -> El {
    let tile = ((width - 32.0 - 24.0) / 3.0).min(150.0);
    let height = 78.0;
    let mut tiles = row().w_full().px(16.0).py(16.0).gap(12.0);
    let light = !settings.follow_system && !settings.dark_mode;
    let night = !settings.follow_system && settings.dark_mode;
    for (name, follow, dark, on) in [
        ("System", true, settings.dark_mode, settings.follow_system),
        ("Light", false, false, light),
        ("Dark", false, true, night),
    ] {
        let picture = if follow {
            row()
                .size(tile - 6.0, height)
                .child(col().size((tile - 6.0) / 2.0, height).clip_x().child(sample(Pal::new(false), tile - 6.0, height)))
                .child(
                    col()
                        .size((tile - 6.0) / 2.0, height)
                        .clip_x()
                        .child(sample(Pal::new(true), tile - 6.0, height).ml(-(tile - 6.0) / 2.0)),
                )
        } else {
            sample(Pal::new(dark), tile - 6.0, height)
        };
        tiles = tiles.child(
            col()
                .key(format!("theme-{name}"))
                .role("radio")
                .label(name)
                .checked(on)
                .focusable(true)
                .w(tile)
                .gap(8.0)
                .items_center()
                .press_scale(0.97)
                .on_press(move |app: &mut App, tx: &mut Tx| app.set_theme(follow, dark, tx))
                .child(
                    el().padding(2.0)
                        .radius(14.0)
                        .border(if on { 2.0 } else { 1.0 }, if on { pal.accent } else { pal.border })
                        .child(el().radius(11.0).clip_rounded(11.0).child(picture)),
                )
                .child(if on { strong(name, 12.5, pal.text) } else { label(name, 12.5, pal.muted) }),
        );
    }
    tiles
}

fn keys(pal: &Pal, shown: &str) -> El {
    let mut caps = row().gap(4.0).center_y();
    for key in shown.split(' ') {
        caps = caps.child(
            row()
                .h(24.0)
                .min_w(24.0)
                .px(7.0)
                .radius(7.0)
                .center()
                .fill(pal.raised)
                .border(1.0, pal.border_strong.alpha(0.6))
                .child(label(key, 12.0, pal.secondary)),
        );
    }
    caps
}

fn general(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings, width: f32) -> Vec<El> {
    let mut parts = vec![group(pal, "Theme", "", [themes(pal, settings, width)])];
    if MOBILE {
        parts.push(group(
            pal,
            "",
            "",
            [
                switch(pal, kit, "Haptics", "A small tap you can feel", settings.haptics, |s| s.haptics = !s.haptics),
                system(pal, "display", "Brightness and text size"),
            ],
        ));
        return parts;
    }
    let toggle = Switch::new(app.login.load(Ordering::Relaxed))
        .label("Open at login")
        .hide_label()
        .on_toggle_tx(|app: &mut App, tx: &mut Tx| app.toggle_login(tx))
        .build(kit)
        .key("switch-login");
    parts.push(group(
        pal,
        "",
        "",
        [pressable(
            pal,
            line(pal, "Open at login", "Start Orryn when you sign in to this computer", toggle),
            "Open at login",
        )
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_login(tx))],
    ));
    let main = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    let shift = if cfg!(target_os = "macos") { "⇧" } else { "Shift" };
    parts.push(group(
        pal,
        "Keyboard shortcuts",
        "",
        [
            line(pal, "Bring Orryn forward", "", keys(pal, &format!("{main} {shift} Space"))),
            line(pal, "Hold to talk", "", keys(pal, super::super::TALK_KEYS)),
            line(pal, "Hold to dictate", "", keys(pal, super::super::DICTATE_KEYS)),
            line(pal, "Search everything", "", keys(pal, &format!("{main} K"))),
            line(pal, "New chat", "", keys(pal, &format!("{main} N"))),
            line(pal, "Fold the sidebar", "", keys(pal, &format!("{main} B"))),
        ],
    ));
    parts
}

fn alerts(pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    vec![group(
        pal,
        "",
        "",
        [
            switch(
                pal,
                kit,
                "Model notifications",
                "When a download moves on or finishes",
                settings.notify_on_model_ready,
                |s| s.notify_on_model_ready = !s.notify_on_model_ready,
            ),
            line(
                pal,
                "Test notification",
                "",
                button(pal, "test-notify", "Send", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                    if MOBILE && !tools::check_permission(tools::DevicePerm::Notifications) {
                        app.grant(tools::DevicePerm::Notifications, tx);
                        return;
                    }
                    crate::notify::test_ping();
                    app.say("Sent", tx);
                }),
            ),
            system(pal, "notifications", mobile("Sounds and channels", "System notification settings")),
        ],
    )]
}

fn permissions(app: &App, pal: &Pal) -> Vec<El> {
    let (allowed, waiting): (Vec<_>, Vec<_>) = app.permissions.iter().partition(|(_, ok)| *ok);
    let mut parts = Vec::new();
    if waiting.is_empty() {
        parts.push(group(
            pal,
            "",
            "Your data stays on this device.",
            [line(pal, "Everything is allowed", "", icon(&icons::CHECK, 18.0).color(pal.success))],
        ));
    } else {
        let asks = if cfg!(target_os = "windows") {
            "Windows asks once. Your data stays on this device."
        } else if MOBILE {
            "Android asks for each one. Your data stays on this device."
        } else {
            "macOS asks for each one. Your data stays on this device."
        };
        let lines = waiting.iter().map(|&&(perm, _)| {
            pressable(
                pal,
                line(pal, perm.label(), perm.subtitle(), label("Allow", 13.5, pal.accent)),
                perm.label(),
            )
            .on_press(move |app: &mut App, tx: &mut Tx| app.grant(perm, tx))
        });
        parts.push(group(pal, "Not allowed yet", asks, lines));
        parts.push(
            button(pal, "perm-all", "Allow all", Kind::Primary)
                .w_full()
                .h(44.0)
                .radius(22.0)
                .on_press(|app: &mut App, tx: &mut Tx| app.grant_all(tx)),
        );
        if !allowed.is_empty() {
            let lines = allowed
                .iter()
                .map(|&&(perm, _)| line(pal, perm.label(), "", icon(&icons::CHECK, 18.0).color(pal.success)));
            parts.push(group(pal, "Allowed", "", lines));
        }
    }
    let title = mobile("Android app settings", "System privacy settings");
    parts.push(group(
        pal,
        "",
        "Change your mind there at any time.",
        [leads(pal, title, "").on_press(|_: &mut App| {
            tools::open_app_settings();
        })],
    ));
    parts
}

fn storage(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings, width: f32) -> Vec<El> {
    let (saved, device) = {
        let state = app.state.read();
        let saved = state
            .model_status
            .values()
            .filter(|s| **s == crate::models::ModelStatus::Downloaded)
            .count();
        (saved, state.device.clone())
    };
    let (models, partial) = app.disk;
    let voice = if app.voice.files.now() == Setup::Ready { crate::voice::download_size() } else { 0 };
    let total = device.total_disk_bytes.max(1);
    let other = total.saturating_sub(device.free_disk_bytes).saturating_sub(models + partial + voice);
    let shares = [
        ("Models", models + partial, pal.accent),
        ("Voice", voice, pal.success),
        ("Everything else", other, pal.muted.alpha(0.55)),
        ("Free", device.free_disk_bytes, pal.raised),
    ];
    let room = width - 32.0;
    let mut bar = row().w_full().h(14.0).gap(2.0).radius(7.0).clip_rounded(7.0);
    let mut key = row().w_full().gap(16.0).flex_wrap();
    for (name, bytes, color) in shares {
        if bytes == 0 {
            continue;
        }
        let part = (bytes as f64 / total as f64) as f32;
        bar = bar.child(el().w((part * (room - 8.0)).max(3.0)).h(14.0).shrink().fill(color));
        key = key.child(
            row()
                .gap(7.0)
                .center_y()
                .child(el().size(8.0, 8.0).radius(4.0).fill(color))
                .child(label(name, 12.5, pal.secondary))
                .child(label(human_bytes(bytes), 12.5, pal.muted)),
        );
    }
    let own = human_bytes(models + partial + voice);
    let picture = col()
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(
            col()
                .gap(2.0)
                .child(display(own, 28.0, pal.text))
                .child(label("used by Orryn on this device", 13.0, pal.muted)),
        )
        .child(bar)
        .child(key);
    let mut kept = vec![fact(pal, "Models", if saved == 1 { "1 saved".into() } else { format!("{saved} saved") })];
    if partial > 0 {
        kept.push(line(
            pal,
            "Incomplete downloads",
            human_bytes(partial),
            button(pal, "clean-partials", "Clean up", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| {
                if app.library.downloading().is_some() {
                    app.say("Wait for the download to finish", tx);
                    return;
                }
                let (_, freed) = crate::models::cleanup_all_partials();
                {
                    let mut state = app.state.write();
                    state.refresh_device();
                    state.reindex_local_models();
                }
                app.refresh_disk();
                app.say(format!("Freed {}", human_bytes(freed)), tx);
            }),
        ));
    }
    if MOBILE {
        kept.push(system(pal, "storage", "Space used on this phone"));
    } else {
        kept.push(system(pal, "models", "Open the models folder"));
    }
    let mut downloads = vec![
        choice(
            app,
            pal,
            "Connections",
            &[
                ("Automatic", 0),
                ("4", 4),
                ("16", 16),
                ("32", 32),
                ("64", 64),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                ("128", 128),
            ],
            settings.download_connections as u64,
            |s, value| s.download_connections = value as usize,
        ),
        choice(
            app,
            pal,
            "Speed limit",
            &[
                ("Unlimited", 0),
                ("1 MB/s", 1),
                ("5 MB/s", 5),
                ("10 MB/s", 10),
                ("25 MB/s", 25),
                ("50 MB/s", 50),
            ],
            settings.download_limit_mb,
            |s, value| s.download_limit_mb = value,
        ),
        choice(
            app,
            pal,
            "At the same time",
            &[("1", 1), ("2", 2), ("3", 3), ("5", 5)],
            settings.download_parallel as u64,
            |s, value| s.download_parallel = value as usize,
        ),
        switch(pal, kit, "Resume when Orryn opens", "", settings.download_resume, |s| {
            s.download_resume = !s.download_resume
        }),
    ];
    if MOBILE {
        downloads.push(system(pal, "battery", "Keep long downloads running"));
    }
    vec![
        group(pal, "", "", [picture]),
        group(pal, "", "", kept),
        group(pal, "Downloads", "Automatic adds connections while that makes a download faster.", downloads),
    ]
}

pub fn update_word(app: &App) -> String {
    match app.update.phase() {
        Phase::Available(version) => format!("{version} ready"),
        Phase::Downloading(_, percent) => format!("{percent}%"),
        Phase::Installing(_) => "Installing".into(),
        Phase::Ready(_) => "Restart".into(),
        _ => String::new(),
    }
}

fn updates(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    if !supported() {
        return Vec::new();
    }
    let mine = concat!("Orryn ", env!("CARGO_PKG_VERSION")).to_string();
    let (title, hint, action) = match app.update.phase() {
        Phase::Idle => (mine, "Look for a newer version".to_string(), "Check now"),
        Phase::Checking => (mine, "Checking".into(), ""),
        Phase::Current => (mine, "This is the newest version".into(), "Check again"),
        Phase::Available(version) => (format!("Orryn {version}"), "A new version is available".into(), "Update"),
        Phase::Downloading(version, percent) => (format!("Orryn {version}"), format!("Downloading, {percent}%"), ""),
        Phase::Installing(version) => (format!("Orryn {version}"), "Installing".into(), ""),
        Phase::Ready(version) => (format!("Orryn {version}"), "Restart to finish".into(), "Restart"),
        Phase::Failed(error) => (mine, error, "Try again"),
    };
    let strong_action = matches!(action, "Update" | "Restart");
    let mut card = row()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .center_y()
        .child(logo::logo(pal, "update-logo", 40.0, action.is_empty()))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(display(title, 20.0, pal.text).w_full().wrap())
                .child(label(hint, 13.0, pal.muted).w_full().wrap()),
        );
    if !action.is_empty() {
        let look = if strong_action { Kind::Primary } else { Kind::Secondary };
        card = card.child(
            button(pal, "update-action", action, look)
                .on_press(|app: &mut App, tx: &mut Tx| app.update_action(tx)),
        );
    }
    vec![
        group(pal, "", "", [card]),
        group(
            pal,
            "",
            mobile(
                "Orryn asks GitHub when it opens and twice a day.",
                "Orryn asks GitHub when it opens.",
            ),
            [
                switch(pal, kit, "Check for updates", "", settings.check_updates, |s| {
                    s.check_updates = !s.check_updates;
                    crate::update::watch(s.check_updates);
                }),
                super::rows::link(pal, "What's new", "", crate::support::NEWS),
            ],
        ),
    ]
}
