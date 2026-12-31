use std::sync::atomic::Ordering;

use rune::{El, Tx, col, el, icon, row};
use rune_kit::{Kit, Switch};

use super::super::theme::{Kind, Pal, button, display, label, pill, strong};
use super::super::{App, Disk, MOBILE, Sheet, icons, logo};
use super::rows::{choice, fact, fold, group, leads, line, pressable, switch, system};
use super::{Page, about, activity, backup, cloud, devices, mcp, mobile, personalize, routines, skills};
use crate::access::Access;
use crate::bounds::Memory;
use crate::device::human_bytes;
use crate::chat::short_model_name;
use crate::llm::graphics;
use crate::models::{ModelId, ModelInfo};
use crate::screen::show::Pace;
use crate::state::AppSettings;
use crate::thinking::Thinking;
use crate::tools;
use crate::update::{Phase, supported};
use crate::voice::{LANGUAGES, Setup, VOICES};

pub fn page(app: &App, pal: &Pal, kit: &Kit, page: Page, width: f32) -> El {
    let settings = app.state.read().settings.clone();
    let body = col().w_full().shrink().gap(24.0);
    let parts = match page {
        Page::Personalize => personalize::page(app, pal, kit),
        Page::Assistant => assistant(app, pal, kit, &settings),
        Page::Voice => voice(app, pal, kit, &settings, width),
        Page::Routines => routines::page(app, pal, kit),
        Page::Cloud => cloud::page(app, pal, kit, width),
        Page::Devices => devices::page(app, pal, kit),
        Page::Mcp => mcp::page(app, pal, kit),
        Page::Skills => skills::page(app, pal, kit),
        Page::Activity => activity::page(app, pal, kit),
        Page::Replies => replies(pal, kit, &settings),
        Page::Web => web(pal, kit, &settings),
        Page::General => general(app, pal, kit, &settings, width),
        Page::Alerts => alerts(pal, kit, &settings),
        Page::Permissions => permissions(app, pal),
        Page::Backup => backup::page(app, pal, kit),
        Page::Storage => storage(app, pal, kit, &settings, width),
        Page::Updates => updates(app, pal, kit, &settings),
        Page::Help => about::help(app, pal),
        Page::Support => about::support(app, pal, width),
        Page::About => about::about(app, pal),
    };
    body.children(parts)
}

fn commands(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    group(
        pal,
        "Commands",
        if MOBILE {
            "Android already keeps commands away from other apps. A command that uses more memory than this is stopped."
        } else if cfg!(target_os = "windows") {
            "Windows can lock a command only to a folder inside your own folder. A command that uses more memory than this is stopped."
        } else {
            "A locked command cannot read your keys or passwords either. A command that uses more memory than this is stopped."
        },
        [
            switch(
                pal,
                kit,
                "Keep commands in their folder",
                "They change files only in the folder they work in. Orryn asks before one goes beyond it",
                settings.lock_commands,
                |s| s.lock_commands = !s.lock_commands,
            ),
            choice(
                app,
                pal,
                "Memory for commands",
                &Memory::ALL.map(|(memory, name)| (name, memory as u64)),
                settings.command_memory as u64,
                |s, value| s.command_memory = Memory::ALL[value as usize].0,
            ),
        ],
    )
}

fn assistant(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> Vec<El> {
    let tools_hint = if app.tools_built_in() {
        ""
    } else {
        "The model you use was not made for tools, so it may miss some requests"
    };
    let modes = Access::ALL.map(|mode| {
        let on = settings.access == mode;
        let mark = if on {
            icon(&icons::CHECK, 18.0).color(pal.accent)
        } else {
            el().size(18.0, 18.0)
        };
        pressable(pal, line(pal, mode.label(), mode.about(), mark), mode.label())
            .role("radio")
            .checked(on)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.set_choice(|s, value| s.access = Access::ALL[value as usize], mode as u64, tx);
            })
    });
    vec![
        group(
            pal,
            "",
            "Memory uses what you saved in the vault. Tools let the model use this device when you ask.",
            [
                switch(pal, kit, "Memory", "", settings.use_memory, |s| s.use_memory = !s.use_memory),
                super::super::recall::setting(app, pal),
                switch(pal, kit, "Device tools", tools_hint, settings.use_tools, |s| s.use_tools = !s.use_tools),
            ],
        ),
        group(
            pal,
            "When Orryn acts",
            "",
            modes.into_iter().chain([switch(pal, kit, "Plan first", super::super::composer::PLANS, settings.plan_first, |s| {
                s.plan_first = !s.plan_first;
            })]),
        ),
        super::house::section(app, pal, kit),
        commands(app, pal, kit, settings),
        group(
            pal,
            "Working in other apps",
            if MOBILE {
                "You see each step on the screen. Touch the screen to take over. Stop is on the bar at the top."
            } else {
                "You see each step on the screen. Orryn waits while you use the mouse or the keyboard. Press Esc twice to stop it."
            },
            [choice(
                app,
                pal,
                "Speed of its pointer",
                &Pace::ALL.map(|(pace, name)| (name, pace as u64)),
                settings.pointer as u64,
                |s, value| s.pointer = Pace::ALL[value as usize].0,
            )],
        ),
        group(
            pal,
            "Looking ahead",
            "It looks at your calendar, your chats and your memory on this device, and only reads. Nothing happens until you press.",
            [switch(
                pal,
                kit,
                "Offer help by itself",
                "Cards on the home page, such as getting ready for a meeting or going on with something unfinished",
                settings.look_ahead,
                |s| s.look_ahead = !s.look_ahead,
            )],
        ),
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
                    |s, value| s.thinking = Thinking::ALL[value as usize],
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
        helpers(app, pal, kit, settings),
    ]
}

fn helpers(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    let mut rows = vec![switch(
        pal,
        kit,
        "Use helpers",
        "For a separate job, such as reading a whole long file or changing a set of files, a helper works on its own and hands back a short result",
        settings.helpers,
        |s| s.helpers = !s.helpers,
    )];
    let others: Vec<ModelInfo> = super::super::downloaded(app)
        .into_iter()
        .filter(|model| settings.active_model.as_ref() != Some(&model.id))
        .collect();
    let note = if !settings.helpers {
        ""
    } else if others.is_empty() {
        "Helpers use the model you chat with. Download a second model to be able to choose that one."
    } else {
        "Helpers ask you the same questions as Orryn does before they change anything. Another model is opened for the job and then closed again, so that takes longer."
    };
    if settings.helpers && !others.is_empty() {
        rows.push(helper_model(app, pal, &others));
    }
    group(pal, "Helpers", note, rows)
}

fn helper_model(app: &App, pal: &Pal, others: &[ModelInfo]) -> El {
    const SAME: &str = "Same model";
    let chosen = app.state.read().helper_model().filter(|model| others.iter().any(|other| other.id == model.id));
    let shown = chosen.as_ref().map_or_else(|| SAME.to_string(), |model| short_model_name(&model.name));
    let set = |id: Option<ModelId>| {
        move |app: &mut App, tx: &mut Tx| {
            {
                let mut state = app.state.write();
                state.settings.helper_model.clone_from(&id);
                state.save_settings();
            }
            app.tap(tx);
            tx.request_poll();
        }
    };
    fold(app, pal, "Helper model", shown, || {
        let same = pill(pal, "helper-same", SAME, chosen.is_none()).on_press(set(None));
        others.iter().fold(row().w_full().gap(8.0).flex_wrap().child(same), |pills, model| {
            let on = chosen.as_ref().is_some_and(|chosen| chosen.id == model.id);
            let name = short_model_name(&model.name);
            pills.child(pill(pal, format!("helper-{}", model.id), name, on).on_press(set(Some(model.id.clone()))))
        })
    })
}

fn voice(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings, width: f32) -> Vec<El> {
    let files = app.voice.files.now();
    let size = human_bytes(app.voice.needs());
    let ready = files == Setup::Ready;
    let (title, hint, control) = match files {
        Setup::Ready => (
            "Talk with Orryn",
            match app.state.read().in_cloud() {
                Some((account, model)) if account.stays(model) => "Your voice stays on this device. Your words go to your own other device",
                Some(_) => "Your voice stays on this device. Your words go to the cloud model you chose",
                None => "What you say stays on this device",
            }
            .to_string(),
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
                    app.voice.get_files(&app.wake());
                    tx.request_poll();
                },
            ),
        ),
    };
    let mut parts = vec![group(pal, "", "", [line(pal, title, hint, control)])];
    #[cfg(target_os = "android")]
    parts.push(outside(app, pal));
    if !ready {
        return parts;
    }
    parts.push(group(
        pal,
        "Orryn's voice",
        "",
        [
            switch(
                pal,
                kit,
                "Speak answers",
                "In the assistant, answers are spoken as well as written",
                settings.speak_answers,
                |s| s.speak_answers = !s.speak_answers,
            ),
            voices(app, pal, settings, width),
            choice(
                app,
                pal,
                "Speed",
                &[("Slower", 1), ("Normal", 0), ("Faster", 2)],
                u64::from(settings.voice_pace),
                |s, value| s.voice_pace = value as u8,
            ),
        ],
    ));
    parts.push(group(
        pal,
        "Languages",
        "On Automatic, Orryn hears which language you speak and answers in it.",
        [languages(app, pal, settings), pack(app, pal)],
    ));
    let mut free = vec![
        switch(
            pal,
            kit,
            "Hey Orryn",
            "Say “Hey Orryn” and what you want in one go. The microphone stays on while Orryn is open",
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
    #[cfg(target_os = "android")]
    free.insert(1, everywhere(app, pal, kit));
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
            format!("{} on this device", human_bytes(app.voice.files.kept())),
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
fn everywhere(app: &App, pal: &Pal, kit: &Kit) -> El {
    use crate::platform::assist;
    const NAME: &str = "Hey Orryn in every app";
    if !app.standing.chosen {
        let choose = button(pal, "assist-choose-name", "Choose", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
            assist::choose();
            app.tap(tx);
        });
        return line(pal, NAME, "Choose Orryn as your phone's assistant first", choose);
    }
    let listening = app.standing.listening;
    let flip = move |app: &mut App, tx: &mut Tx| {
        if !listening {
            let mut state = app.state.write();
            state.settings.hey_orryn = true;
            state.save_settings();
        }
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
    line(
        pal,
        NAME,
        "Also when Orryn is closed. The microphone stays on, with a notification that turns it off",
        Switch::new(listening)
            .label(NAME)
            .hide_label()
            .on_toggle_tx(flip)
            .build(kit)
            .key("switch-assist-listen"),
    )
}

#[cfg(target_os = "android")]
fn outside(app: &App, pal: &Pal) -> El {
    use crate::platform::assist;
    let chosen = app.standing.chosen;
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

fn voices(app: &App, pal: &Pal, settings: &AppSettings, width: f32) -> El {
    const GAP: f32 = 8.0;
    let room = width - 34.0;
    let across = (room / 150.0).floor().clamp(2.0, 5.0);
    let side = (room - GAP * (across - 1.0)) / across - 0.5;
    let trying = app.voice.trying();
    let mut tiles = row().w_full().px(16.0).pb(16.0).gap(GAP).flex_wrap();
    for (number, name) in (0u8..).zip(VOICES) {
        let on = settings.voice_number == number;
        let playing = trying == Some(number);
        let (ink, back) = if on { (pal.accent, pal.accent_soft) } else { (pal.text, pal.raised.alpha(0.55)) };
        let glyph = if playing { &icons::STOP_FULL } else { &icons::PLAY };
        tiles = tiles.child(
            row()
                .key(format!("voice-{number}"))
                .role("radio")
                .a11y_selected(on)
                .label(format!("{name} voice"))
                .help(if playing { "Stop" } else { "Hear and use this voice" })
                .focusable(true)
                .w(side)
                .h(48.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(24.0)
                .fill(back)
                .hover_brightness(1.08)
                .press_scale(0.97)
                .on_press(move |app: &mut App, tx: &mut Tx| app.try_voice(number, tx))
                .child(
                    row()
                        .size(32.0, 32.0)
                        .radius(16.0)
                        .center()
                        .shrink()
                        .fill(if playing { pal.accent } else { pal.card })
                        .child(icon(glyph, 16.0).color(if playing { pal.accent_fg } else { ink })),
                )
                .child(label(name, 14.0, ink).grow(1.0).min_w(0.0))
                .children(on.then(|| icon(&icons::CHECK, 16.0).color(pal.accent).shrink())),
        );
    }
    let hint = "Tap one to hear it. The last one you tap is the one Orryn uses";
    col().w_full().shrink().child(line(pal, "Voice", hint, el())).child(tiles)
}

fn pack(app: &App, pal: &Pal) -> El {
    let pack = &app.voice.pack;
    let size = human_bytes(pack.left() + pack.kept());
    let (hint, control) = match pack.now() {
        Setup::Ready => (
            format!("{size} on this device"),
            button(pal, "pack-remove", "Remove", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| {
                app.close_voice(tx);
                app.voice.pack.remove();
                app.say("Language pack removed", tx);
            }),
        ),
        Setup::Getting(part) => (
            format!("{}% of {size}", (part * 100.0) as u32),
            button(pal, "pack-stop", "Cancel", Kind::Secondary).on_press(|app: &mut App| app.voice.pack.stop()),
        ),
        other => (
            match other {
                Setup::Failed(problem) => problem,
                _ => format!("Needed to understand these languages well. {size} once"),
            },
            button(pal, "pack-get", "Download", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                app.voice.pack.get(app.wake());
                tx.request_poll();
            }),
        ),
    };
    line(pal, "Hindi, Urdu, Arabic, Persian and Indian languages", hint, control)
}

impl App {
    fn try_voice(&mut self, number: u8, tx: &mut Tx) {
        if self.voice.trying() == Some(number) {
            self.voice.hush();
            return self.tap(tx);
        }
        self.set_choice(|s, value| s.voice_number = value as u8, u64::from(number), tx);
        let wake = self.wake();
        self.voice.preview(number, &wake);
    }
}

fn languages(app: &App, pal: &Pal, settings: &AppSettings) -> El {
    let chosen = &settings.languages;
    let value = match chosen.as_slice() {
        [] => "Automatic".to_string(),
        [one] => crate::voice::name(one).unwrap_or(one).to_string(),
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
        for one in LANGUAGES {
            let on = chosen.iter().any(|code| code == one.code);
            pills = pills.child(pill(pal, format!("language-{}", one.code), one.name, on).on_press(set(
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
        "The model searches only when it needs to. With this off, Orryn never searches in chat. Search words go to DuckDuckGo, and to Google News and Wikipedia when they fit.",
        [
            switch(pal, kit, "Web search", "", settings.web_search, |s| s.web_search = !s.web_search),
            switch(pal, kit, "Second search", "When DuckDuckGo gives nothing, the words go to Marginalia Search", settings.second_search, |s| {
                s.second_search = !s.second_search
            }),
        ],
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

fn sizes(pal: &Pal, settings: &AppSettings, width: f32) -> El {
    let side = (width - 14.0 - 4.0 * 4.0) / crate::state::SIZES.len() as f32 - 0.5;
    let mut line = row().w_full().padding(6.0).gap(4.0);
    for (size, name) in crate::state::SIZES {
        let on = settings.size == size;
        line = line.child(
            col()
                .key(format!("size-{size}"))
                .role("radio")
                .a11y_selected(on)
                .label(format!("{name} text"))
                .focusable(true)
                .w(side)
                .h(72.0)
                .gap(4.0)
                .center()
                .radius(15.0)
                .fill(if on { pal.accent_soft } else { rune::Color::TRANSPARENT })
                .hover(if on { pal.accent_soft } else { pal.raised })
                .press_scale(0.97)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    {
                        let mut state = app.state.write();
                        state.settings.size = size;
                        state.save_settings();
                    }
                    app.tap(tx);
                })
                .child(
                    row().h(32.0).center().child(display(
                        "Aa",
                        20.0 * f32::from(size) / 100.0,
                        if on { pal.accent } else { pal.text },
                    )),
                )
                .child(label(name, 11.5, if on { pal.accent } else { pal.muted }).truncate()),
        );
    }
    line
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

fn graphics(pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    let hint = match graphics::card() {
        _ if settings.graphics && graphics::needs_restart() => "Starts after you open Orryn again".into(),
        Some(card) if settings.graphics => format!("{card} answers when the model fits in its memory"),
        _ => "Answers come faster on a separate graphics card, if this computer has one".into(),
    };
    group(pal, "Graphics card", "", [switch(pal, kit, "Use the graphics card", &hint, settings.graphics, |s| {
        s.graphics = !s.graphics;
        graphics::allow(s.graphics);
    })])
}

fn general(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings, width: f32) -> Vec<El> {
    let mut parts = vec![
        group(pal, "Theme", "", [themes(pal, settings, width)]),
        group(pal, "Text size", "Buttons and pictures grow with the text.", [sizes(pal, settings, width)]),
        group(pal, "Heat and battery", "", [switch(
            pal,
            kit,
            "Go easier when needed",
            "Answers slow down a little when this device is hot or its battery is low",
            settings.go_easy,
            |s| s.go_easy = !s.go_easy,
        )]),
    ];
    if cfg!(target_os = "windows") {
        parts.push(graphics(pal, kit, settings));
    }
    if MOBILE {
        parts.push(group(
            pal,
            "",
            "",
            [
                switch(pal, kit, "Haptics", "A small tap you can feel", settings.haptics, |s| s.haptics = !s.haptics),
                system(pal, "display", "Brightness and display"),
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
            switch(
                pal,
                kit,
                "Before a document expires",
                "60, 30 and 7 days before, for the dates in My documents",
                settings.expiry_alerts,
                |s| s.expiry_alerts = !s.expiry_alerts,
            ),
            switch(
                pal,
                kit,
                "Tips to set things up",
                "At most one a day in Orryn, and a dot on pages you have not opened",
                settings.reminders,
                |s| s.reminders = !s.reminders,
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
    let kept = match app.state.read().in_cloud() {
        Some((account, model)) if account.stays(model) => "What a question needs goes to your own other device, encrypted, and nowhere else.",
        Some(_) => "The cloud model you chose sees only what you allow in Cloud models.",
        None => "Your data stays on this device.",
    };
    let mut parts = Vec::new();
    if waiting.is_empty() {
        parts.push(group(
            pal,
            "",
            kept,
            [line(pal, "Everything is allowed", "", icon(&icons::CHECK, 18.0).color(pal.success))],
        ));
    } else {
        let asks = if cfg!(target_os = "windows") {
            "Windows asks once."
        } else if MOBILE {
            "Android asks for each one."
        } else {
            "macOS asks for each one."
        };
        let lines = waiting.iter().map(|&&(perm, _)| {
            pressable(
                pal,
                line(pal, perm.label(), perm.subtitle(), label("Allow", 13.5, pal.accent)),
                perm.label(),
            )
            .on_press(move |app: &mut App, tx: &mut Tx| app.grant(perm, tx))
        });
        parts.push(group(pal, "Not allowed yet", &format!("{asks} {kept}"), lines));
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
    let Disk { models, partial, update } = app.disk;
    let voice = app.voice.files.kept() + app.voice.pack.kept();
    let benches = app.bench.whole();
    let helper = if app.frozen { 0 } else { crate::meaning::shared().files.kept() };
    let total = device.total_disk_bytes.max(1);
    let other = total.saturating_sub(device.free_disk_bytes).saturating_sub(models + partial + voice + helper + update + benches);
    let shares = [
        ("Models", models + partial, pal.accent),
        ("Voice", voice, pal.success),
        ("Search by meaning", helper, pal.secondary),
        ("Downloaded update", update, pal.danger),
        ("Workbench", benches, pal.border_strong),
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
    let own = human_bytes(models + partial + voice + helper + update + benches);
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
    kept.extend(downloaded_update(app, pal));
    if benches > 0 {
        kept.push(line(
            pal,
            "Workbench",
            format!("{}, drafts, notes and copies from your chats", human_bytes(benches)),
            button(pal, "clear-benches", "Clear", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| app.clear_benches(tx)),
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

fn downloaded_update(app: &App, pal: &Pal) -> Option<El> {
    (app.disk.update > 0 && app.update.at_rest()).then(|| {
        line(
            pal,
            "Downloaded update",
            human_bytes(app.disk.update),
            button(pal, "clear-update", "Delete", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| {
                let freed = app.update.clear();
                app.state.write().refresh_device();
                app.refresh_disk();
                let said = match freed {
                    Some(freed) => format!("Freed {}", human_bytes(freed)),
                    None => "The update could not be deleted".into(),
                };
                app.say(said, tx);
            }),
        )
    })
}

pub fn update_word(app: &App) -> String {
    match app.update.phase() {
        Phase::Available(version) => format!("{version} ready"),
        Phase::Downloading(_, percent) => format!("{percent}%"),
        Phase::Installing(_) => "Installing".into(),
        Phase::Ready(version) if MOBILE => format!("{version} ready"),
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
        Phase::Ready(version) if MOBILE => {
            (format!("Orryn {version}"), "Installs while you are not using Orryn".into(), "Install now")
        }
        Phase::Ready(version) => (format!("Orryn {version}"), "Restart to finish".into(), "Restart"),
        Phase::Failed(error) => (mine, error, "Try again"),
    };
    let strong_action = matches!(action, "Update" | "Restart" | "Install now");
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
    let mut more = vec![
        switch(pal, kit, "Check for updates", "", settings.check_updates, |s| {
            s.check_updates = !s.check_updates;
            crate::update::watch(s.check_updates, s.auto_update);
        }),
        super::rows::link(pal, "What's new", "", crate::support::NEWS),
    ];
    if settings.check_updates {
        let when = mobile(
            "Downloads on Wi‑Fi and installs while you are not using Orryn",
            "Downloads by itself. The new version is there the next time you open Orryn",
        );
        more.insert(
            1,
            switch(pal, kit, "Install updates by itself", when, settings.auto_update, |s| {
                s.auto_update = !s.auto_update;
                crate::update::watch(s.check_updates, s.auto_update);
            }),
        );
    }
    more.extend(downloaded_update(app, pal));
    vec![
        group(pal, "", "", [card]),
        group(
            pal,
            "",
            mobile(
                "Orryn asks GitHub when it opens and twice a day.",
                "Orryn asks GitHub when it opens.",
            ),
            more,
        ),
    ]
}
