use rune::{ColorScheme, El, ScrollSpec, Tx, col, el, row};
use rune_kit::{Kit, Switch};

use super::theme::{
    Kind, Pal, button, chip, display, divider, label, panel, section_title, strong,
};
use super::{App, COLUMN, Layout, MOBILE};
use crate::device::human_bytes;
use crate::state::AppSettings;
use crate::tools;

fn line(pal: &Pal, title: &str, hint: impl Into<String>, control: El) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 13.0, pal.text).w_full().wrap())
                .child(label(hint, 11.5, pal.muted).w_full().wrap()),
        )
        .child(control.shrink())
}

fn toggle(kit: &Kit, name: &str, value: bool, flip: fn(&mut AppSettings)) -> El {
    Switch::new(value)
        .label(name)
        .hide_label()
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| {
            let dark = {
                let mut state = app.state.write();
                flip(&mut state.settings);
                state.save_settings();
                state.settings.dark_mode
            };
            tx.set_color_scheme(if dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            });
            app.tap(tx);
        })
        .build(kit)
        .key(format!("switch-{name}"))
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
            button(
                pal,
                format!("perm-{}", perm.key()),
                "Allow",
                Kind::Secondary,
            )
            .on_press(move |app: &mut App, tx: &mut Tx| app.grant(perm, tx))
        };
        card = card.child(line(pal, perm.label(), perm.subtitle(), control));
    }
    card.child(divider(pal)).child(line(
        pal,
        "Android app settings",
        "Change denied permissions there.",
        button(pal, "perm-system", "Open", Kind::Ghost).on_press(|_: &mut App| {
            tools::open_app_settings();
        }),
    ))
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

    let mut page = col().w(width).gap(10.0).py(14.0).shrink();
    if layout.wide {
        page = page.child(display("Settings", 28.0, pal.text));
    }

    if MOBILE {
        page = page
            .child(section_title(pal, "Device permissions"))
            .child(permissions(app, pal));
    }

    let mut appearance = panel(pal).shrink().child(line(
        pal,
        "Dark mode",
        if settings.dark_mode {
            "Black background"
        } else {
            "White background"
        },
        toggle(kit, "Dark mode", settings.dark_mode, |s| {
            s.dark_mode = !s.dark_mode
        }),
    ));
    if MOBILE {
        appearance = appearance.child(line(
            pal,
            "Haptics",
            "Tactile confirmation on actions",
            toggle(kit, "Haptics", settings.haptics, |s| s.haptics = !s.haptics),
        ));
    }
    appearance = appearance.child(line(
        pal,
        "Stream replies",
        "Show tokens as they arrive",
        toggle(kit, "Stream replies", settings.stream_replies, |s| {
            s.stream_replies = !s.stream_replies
        }),
    ));
    page = page
        .child(section_title(pal, "Appearance and feel"))
        .child(appearance);

    page = page.child(section_title(pal, "Alerts")).child(
        panel(pal)
            .shrink()
            .child(line(
                pal,
                "Model notifications",
                "Progress and completion alerts",
                toggle(
                    kit,
                    "Model notifications",
                    settings.notify_on_model_ready,
                    |s| s.notify_on_model_ready = !s.notify_on_model_ready,
                ),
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
                    app.state.write().refresh_device();
                    app.refresh_disk();
                    app.say(format!("Freed {}", human_bytes(freed)), tx);
                },
            ),
        ));
    }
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
