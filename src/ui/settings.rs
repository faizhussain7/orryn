use std::sync::atomic::Ordering;

use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Switch};

use super::theme::{
    Kind, Pal, button, chip, display, divider, label, panel, pill, section_title, strong,
};
use super::{App, COLUMN, Layout, MOBILE, icons};
use crate::device::human_bytes;
use crate::state::AppSettings;
use crate::thinking::Thinking;
use crate::tools;
use crate::update::{Phase, SUPPORTED};

fn line(pal: &Pal, title: &str, hint: impl Into<String>, control: El) -> El {
    row()
        .w_full()
        .min_h(56.0)
        .px(10.0)
        .py(6.0)
        .gap(12.0)
        .radius(14.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 14.0, pal.text).w_full().wrap())
                .child(label(hint, 12.0, pal.muted).w_full().wrap()),
        )
        .child(control.shrink())
}

fn pressable(pal: &Pal, row: El, name: &str) -> El {
    row.key(format!("row-{name}"))
        .role("button")
        .label(name)
        .focusable(true)
        .hover(pal.raised.alpha(0.6))
        .press_fill(pal.raised)
        .press_scale(0.985)
}

fn switch_line(
    pal: &Pal,
    kit: &Kit,
    title: &'static str,
    hint: &str,
    value: bool,
    flip: fn(&mut AppSettings),
) -> El {
    let control = Switch::new(value)
        .label(title)
        .hide_label()
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| app.flip(flip, tx))
        .build(kit)
        .key(format!("switch-{title}"));
    pressable(pal, line(pal, title, hint, control), title)
        .on_press(move |app: &mut App, tx: &mut Tx| app.flip(flip, tx))
}

fn assistant(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    let tools_hint = if app.tools_available() {
        "Let the model use this device when you ask"
    } else {
        "The active model cannot call tools"
    };
    panel(pal)
        .shrink()
        .child(switch_line(
            pal,
            kit,
            "Memory",
            "Use what you saved in the vault",
            settings.use_memory,
            |s| s.use_memory = !s.use_memory,
        ))
        .child(switch_line(
            pal,
            kit,
            "Device tools",
            tools_hint,
            settings.use_tools,
            |s| s.use_tools = !s.use_tools,
        ))
        .child(switch_line(
            pal,
            kit,
            "Web search",
            "Questions may be sent to the internet",
            settings.web_search,
            |s| s.web_search = !s.web_search,
        ))
        .child(switch_line(
            pal,
            kit,
            "Rich replies",
            "Tables, charts, steps and checklists",
            settings.show_cards,
            |s| s.show_cards = !s.show_cards,
        ))
        .child(choice(
            pal,
            "Thinking",
            "Auto thinks only for harder questions, code, files and pages",
            &[("Auto", 0), ("Always", 1), ("Never", 2)],
            settings.thinking as u64,
            |s, value| {
                s.thinking = match value {
                    1 => Thinking::On,
                    2 => Thinking::Off,
                    _ => Thinking::Auto,
                }
            },
        ))
        .child(choice(
            pal,
            "Thinking length",
            "Stops long thoughts and moves on to the answer",
            &[
                ("No limit", 0),
                ("Short", 512),
                ("Medium", 2048),
                ("Long", 8192),
            ],
            settings.thinking_limit as u64,
            |s, value| s.thinking_limit = value as usize,
        ))
        .child(switch_line(
            pal,
            kit,
            "Usage in the message box",
            "Shows how much context, CPU and GPU is in use",
            settings.show_usage,
            |s| s.show_usage = !s.show_usage,
        ))
        .child(switch_line(
            pal,
            kit,
            "Follow-up ideas",
            "Suggests next questions. Slows the next reply",
            settings.follow_ups,
            |s| s.follow_ups = !s.follow_ups,
        ))
}

fn theme_choice(pal: &Pal, settings: &AppSettings) -> El {
    let choices = [
        ("System", true, settings.dark_mode, settings.follow_system),
        (
            "Light",
            false,
            false,
            !settings.follow_system && !settings.dark_mode,
        ),
        (
            "Dark",
            false,
            true,
            !settings.follow_system && settings.dark_mode,
        ),
    ];
    let mut pills = row().gap(6.0);
    for (name, follow, dark, on) in choices {
        pills = pills.child(
            pill(pal, format!("theme-{name}"), name, on)
                .on_press(move |app: &mut App, tx: &mut Tx| app.set_theme(follow, dark, tx)),
        );
    }
    col()
        .w_full()
        .gap(8.0)
        .child(label("Theme", 13.0, pal.text))
        .child(pills)
}

fn choice(
    pal: &Pal,
    title: &'static str,
    hint: &'static str,
    options: &[(&str, u64)],
    current: u64,
    set: fn(&mut AppSettings, u64),
) -> El {
    let mut pills = row().w_full().gap(6.0).flex_wrap();
    for &(name, value) in options {
        pills = pills.child(
            pill(pal, format!("{title}-{value}"), name, value == current).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    {
                        let mut state = app.state.write();
                        set(&mut state.settings, value);
                        state.settings.apply_downloads();
                        state.save_settings();
                    }
                    app.tap(tx);
                    tx.request_poll();
                },
            ),
        );
    }
    col()
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(8.0)
        .child(label(title, 14.0, pal.text))
        .child(label(hint, 12.0, pal.muted).w_full().wrap())
        .child(pills)
}

fn downloads(pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    panel(pal)
        .shrink()
        .child(choice(
            pal,
            "Connections",
            "Automatic keeps adding connections while that makes the download faster",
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
        ))
        .child(choice(
            pal,
            "Speed limit",
            "Shared by every download",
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
        ))
        .child(choice(
            pal,
            "Downloads at the same time",
            "The rest wait in a queue",
            &[("1", 1), ("2", 2), ("3", 3), ("5", 5)],
            settings.download_parallel as u64,
            |s, value| s.download_parallel = value as usize,
        ))
        .child(switch_line(
            pal,
            kit,
            "Resume when Orryn opens",
            "Continue paused and interrupted downloads by themselves",
            settings.download_resume,
            |s| s.download_resume = !s.download_resume,
        ))
}

fn system(pal: &Pal) -> El {
    let screens: &[(&str, &str, &str)] = if MOBILE {
        &[
            ("notifications", "Notifications", "Sounds and channels"),
            ("battery", "Battery", "Keep long downloads running"),
            ("internet", "Internet", "Wi-Fi and mobile data"),
            ("storage", "Storage", "Space used on this phone"),
            ("display", "Display", "Brightness and text size"),
        ]
    } else {
        &[
            ("models", "Models folder", "Where model files are kept"),
            ("notifications", "Notifications", "System alert settings"),
        ]
    };
    let mut card = panel(pal).shrink();
    for &(screen, title, hint) in screens {
        let chevron = icon(&icons::NEXT, 18.0).color(pal.muted);
        card = card.child(
            pressable(pal, line(pal, title, hint, chevron), title).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    if !tools::open_system(screen) {
                        app.say("That screen is not available here", tx);
                    }
                },
            ),
        );
    }
    card
}

fn permissions(app: &App, pal: &Pal) -> El {
    let granted = app.permissions.iter().filter(|(_, ok)| *ok).count();
    let total = app.permissions.len();
    let mut card = panel(pal)
        .shrink()
        .child(line(
            pal,
            "Enable all agent tools",
            "Grant Android access once. Your data stays on this device.",
            button(
                pal,
                "perm-all",
                if granted == total {
                    "All set"
                } else {
                    "Allow all"
                },
                if granted == total {
                    Kind::Secondary
                } else {
                    Kind::Primary
                },
            )
            .on_press(|app: &mut App, tx: &mut Tx| app.grant_all(tx)),
        ))
        .child(divider(pal));
    for &(perm, ok) in &app.permissions {
        let control = if ok {
            chip("Allowed", pal.success, pal.success.alpha(0.14))
        } else {
            chip("Allow", pal.accent, pal.accent_soft)
        };
        let entry = line(pal, perm.label(), perm.subtitle(), control);
        card = card.child(if ok {
            entry
        } else {
            pressable(pal, entry, perm.label())
                .on_press(move |app: &mut App, tx: &mut Tx| app.grant(perm, tx))
        });
    }
    let chevron = icon(&icons::NEXT, 18.0).color(pal.muted);
    let manage = line(
        pal,
        "Android app settings",
        "Change denied permissions there.",
        chevron,
    );
    card.child(divider(pal))
        .child(
            pressable(pal, manage, "Android app settings").on_press(|_: &mut App| {
                tools::open_app_settings();
            }),
        )
}

fn access(app: &App, pal: &Pal, settings: &AppSettings) -> El {
    let (alerts, blocked) = {
        let access = app.access.lock();
        (access.alerts, access.blocked.clone())
    };
    let allowed = || chip("Allowed", pal.success, pal.success.alpha(0.14));
    let mut card = panel(pal).shrink();
    card = if cfg!(target_os = "macos") {
        let blocked = blocked.filter(|_| settings.files_asked);
        let hint = match &blocked {
            Some(names) if names.is_empty() => {
                "Orryn can read Desktop, Documents and Downloads when you ask. It never changes them"
                    .to_string()
            }
            Some(names) => format!("macOS is blocking {}", names.join(", ")),
            None => "macOS asks once each for Desktop, Documents and Downloads".to_string(),
        };
        let control = match &blocked {
            Some(names) if names.is_empty() => allowed(),
            Some(_) => button(pal, "allow-files", "Open settings", Kind::Primary)
                .on_press(|app: &mut App, tx: &mut Tx| app.allow_files(tx)),
            None => button(pal, "allow-files", "Allow", Kind::Primary)
                .on_press(|app: &mut App, tx: &mut Tx| app.allow_files(tx)),
        };
        card.child(line(pal, "Files", hint, control))
    } else {
        card.child(line(
            pal,
            "Files",
            "This system does not ask. Orryn reads your files only when you ask, and never changes them",
            allowed(),
        ))
    };
    let control = match alerts {
        Some(now) if now.is_allowed() => allowed(),
        Some(rune_notify::Permission::Denied) => {
            button(pal, "allow-alerts", "Open settings", Kind::Secondary)
                .on_press(|app: &mut App, tx: &mut Tx| app.allow_alerts(tx))
        }
        Some(rune_notify::Permission::Unavailable) => {
            chip("Not available", pal.secondary, pal.raised)
        }
        _ => button(pal, "allow-alerts", "Allow", Kind::Primary)
            .on_press(|app: &mut App, tx: &mut Tx| app.allow_alerts(tx)),
    };
    card.child(line(
        pal,
        "Notifications",
        "Tells you when a reply or a model is ready",
        control,
    ))
}

fn desktop(app: &App, pal: &Pal, kit: &Kit, settings: &AppSettings) -> El {
    let login = app.login.load(Ordering::Relaxed);
    let toggle = Switch::new(login)
        .label("Open at login")
        .hide_label()
        .on_toggle_tx(|app: &mut App, tx: &mut Tx| app.toggle_login(tx))
        .build(kit)
        .key("switch-login");
    let mut card = panel(pal).shrink().child(
        pressable(
            pal,
            line(
                pal,
                "Open at login",
                "Start Orryn when you sign in to this computer",
                toggle,
            ),
            "Open at login",
        )
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_login(tx)),
    );
    if !SUPPORTED {
        return card;
    }
    card = card.child(switch_line(
        pal,
        kit,
        "Check for updates",
        "Ask GitHub for a newer version when Orryn opens",
        settings.check_updates,
        |s| s.check_updates = !s.check_updates,
    ));
    let (hint, action) = match app.update.phase() {
        Phase::Idle => (
            concat!("You have ", env!("CARGO_PKG_VERSION")).to_string(),
            "Check now",
        ),
        Phase::Checking => ("Checking".to_string(), ""),
        Phase::Current => (
            concat!(env!("CARGO_PKG_VERSION"), " is the newest version").to_string(),
            "Check now",
        ),
        Phase::Available(version) => (format!("Version {version} is available"), "Update"),
        Phase::Downloading(version, percent) => (format!("Downloading {version}, {percent}%"), ""),
        Phase::Installing(version) => (format!("Installing {version}"), ""),
        Phase::Ready(version) => (format!("Version {version} is installed"), "Restart"),
        Phase::Failed(error) => (error, "Try again"),
    };
    let control = if action.is_empty() {
        el()
    } else {
        button(pal, "update-action", action, Kind::Secondary)
            .on_press(|app: &mut App, tx: &mut Tx| app.update_action(tx))
    };
    card.child(line(pal, "Updates", hint, control))
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);
    let (settings, device, engine_ready, engine_label, saved, facts) = {
        let state = app.state.read();
        (
            state.settings.clone(),
            state.device.clone(),
            state.engine_ready,
            state.engine_label.clone(),
            state
                .model_status
                .values()
                .filter(|s| **s == crate::models::ModelStatus::Downloaded)
                .count(),
            state.memories.len(),
        )
    };
    let (model_bytes, partial_bytes) = app.disk;

    let mut page = col()
        .w(width)
        .gap(10.0)
        .pt(14.0 + layout.under_bar)
        .pb(14.0 + layout.over_dock)
        .shrink();
    if layout.wide {
        page = page.child(display("Settings", 28.0, pal.text));
    }

    page = page
        .child(section_title(pal, "Assistant"))
        .child(assistant(app, pal, kit, &settings));

    let mut appearance = panel(pal).shrink().child(theme_choice(pal, &settings));
    if MOBILE {
        appearance = appearance.child(switch_line(
            pal,
            kit,
            "Haptics",
            "Tactile confirmation on actions",
            settings.haptics,
            |s| s.haptics = !s.haptics,
        ));
    }
    appearance = appearance.child(switch_line(
        pal,
        kit,
        "Stream replies",
        "Show tokens as they arrive",
        settings.stream_replies,
        |s| s.stream_replies = !s.stream_replies,
    ));
    page = page
        .child(section_title(pal, "Appearance and feel"))
        .child(appearance);

    page = page.child(section_title(pal, "Alerts")).child(
        panel(pal)
            .shrink()
            .child(switch_line(
                pal,
                kit,
                "Model notifications",
                "Progress and completion alerts",
                settings.notify_on_model_ready,
                |s| s.notify_on_model_ready = !s.notify_on_model_ready,
            ))
            .child(line(
                pal,
                "Test alert",
                "Send a sample notification now",
                button(pal, "test-notify", "Test", Kind::Secondary).on_press(
                    |app: &mut App, tx: &mut Tx| {
                        if MOBILE && !tools::check_permission(tools::DevicePerm::Notifications) {
                            app.grant(tools::DevicePerm::Notifications, tx);
                            return;
                        }
                        crate::notify::test_ping();
                        app.say("Sent", tx);
                    },
                ),
            )),
    );

    if MOBILE {
        page = page
            .child(section_title(pal, "Device permissions"))
            .child(permissions(app, pal));
    } else {
        page = page
            .child(section_title(pal, "Permissions"))
            .child(access(app, pal, &settings));
    }
    page = page.child(section_title(pal, "System")).child(system(pal));
    if !MOBILE {
        page = page
            .child(section_title(pal, "Startup and updates"))
            .child(desktop(app, pal, kit, &settings));
    }

    let tile = |name: &str, value: String| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .child(label(name, 11.0, pal.muted))
            .child(strong(value, 15.0, pal.text).truncate())
    };
    let mut storage = panel(pal)
        .shrink()
        .child(line(
            pal,
            engine_label.strip_suffix(" ready").unwrap_or(&engine_label),
            device.summary(),
            if engine_ready {
                chip("Ready", pal.success, pal.success.alpha(0.14))
            } else {
                chip("Idle", pal.secondary, pal.raised)
            },
        ))
        .child(divider(pal))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(tile("Models", format!("{saved} saved")))
                .child(tile("Model disk", human_bytes(model_bytes)))
                .child(tile(
                    "Vault",
                    if facts == 1 {
                        "1 fact".into()
                    } else {
                        format!("{facts} facts")
                    },
                )),
        );
    if partial_bytes > 0 {
        storage = storage.child(divider(pal)).child(line(
            pal,
            "Incomplete downloads",
            human_bytes(partial_bytes),
            button(pal, "clean-partials", "Clean up", Kind::Danger).on_press(
                |app: &mut App, tx: &mut Tx| {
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
                },
            ),
        ));
    }
    page = page
        .child(section_title(pal, "Downloads"))
        .child(downloads(pal, kit, &settings));

    page = page
        .child(section_title(pal, "Engine and storage"))
        .child(storage);

    page = page
        .child(section_title(pal, "About"))
        .child(panel(pal).shrink().child(line(
            pal,
            "MFH Apps and MFH APP Studio",
            concat!(
                "Orryn ",
                env!("CARGO_PKG_VERSION"),
                ", built with Rust and Rune"
            ),
            chip("On-device", pal.accent, pal.accent_soft),
        )));
    page = page.child(el().h(8.0));

    col()
        .key("settings-scroll")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page)
}
