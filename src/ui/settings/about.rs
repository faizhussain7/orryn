use std::collections::HashMap;
use std::sync::LazyLock;

use rune::{Color, El, Icon, Tx, col, icon, row};

use super::super::theme::{Kind, Pal, button, display, label, pill, strong};
use super::super::{App, MOBILE, logo};
use super::rows::{fact, fold, group, leads, line, link, pressable};
use crate::support;

type Codes = HashMap<String, &'static Icon>;

static CODES: LazyLock<Codes> = LazyLock::new(|| {
    support::AMOUNTS
        .map(support::upi_link)
        .into_iter()
        .chain([support::PAYPAL_LINK.to_string()])
        .enumerate()
        .filter_map(|(at, link)| {
            let code = crate::qr::draw(&link)?;
            let name: &'static str = Box::leak(format!("o-pay-{at}").into_boxed_str());
            let body: &'static str = Box::leak(code.body.into_boxed_str());
            let icon: &'static Icon = Box::leak(Box::new(Icon { name, view: code.side, body }));
            Some((link, icon))
        })
        .collect()
});

fn code(pal: &Pal, to: &str, name: &str, size: f32) -> El {
    let ink = Color { r: 0.006, g: 0.006, b: 0.006, a: 1.0 };
    let mut tile = col()
        .key(format!("code-{name}"))
        .role("img")
        .label(format!("{name} code to scan"))
        .size(size, size)
        .radius(20.0)
        .center()
        .shrink()
        .fill(Color::WHITE)
        .border(1.0, pal.border);
    if let Some(glyph) = CODES.get(to) {
        tile = tile.child(icon(glyph, size - 12.0).key(glyph.name).color(ink));
    }
    tile
}

fn copy(pal: &Pal, title: &'static str, value: &'static str) -> El {
    pressable(pal, line(pal, title, value, label("Copy", 13.5, pal.accent)), title).on_press(
        move |app: &mut App, tx: &mut Tx| {
            tx.copy(value.to_string());
            app.say(format!("{title} copied"), tx);
        },
    )
}

fn amounts(app: &App, pal: &Pal) -> El {
    let mut pills = row().w_full().gap(8.0).flex_wrap().justify_center();
    for amount in support::AMOUNTS {
        let name = if amount == 0 { "Any".to_string() } else { format!("₹{amount}") };
        pills = pills.child(pill(pal, format!("amount-{amount}"), name, app.coffee == amount).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.coffee = amount;
                app.tap(tx);
            },
        ));
    }
    pills
}

fn pay_upi(app: &mut App, tx: &mut Tx) {
    if !support::pay_with_upi(app.coffee) {
        tx.copy(support::UPI_ID.to_string());
        app.say("No UPI app found. UPI ID copied", tx);
    }
}

fn pay_paypal(app: &mut App, tx: &mut Tx) {
    if !support::open_paypal() {
        tx.copy(support::PAYPAL_LINK.to_string());
        app.say("Could not open PayPal. Link copied", tx);
    }
}

pub fn support(app: &App, pal: &Pal, width: f32) -> Vec<El> {
    let wide = |name: &str, title: &str, kind: Kind| button(pal, name, title, kind).w_full().h(44.0).radius(22.0);
    let link = support::upi_link(app.coffee);
    let intro = label("Orryn is free. If it helps you, you can buy me a coffee.", 14.0, pal.secondary)
        .w_full()
        .wrap();
    let head = |title: &str, note: &str| {
        col()
            .w_full()
            .gap(3.0)
            .items_center()
            .child(display(title, 20.0, pal.text))
            .child(label(note, 13.0, pal.muted))
    };
    let shell = || col().w_full().padding(20.0).gap(16.0).items_center();
    if MOBILE {
        let sum = if app.coffee == 0 { "Pay with UPI".to_string() } else { format!("Pay ₹{} with UPI", app.coffee) };
        let upi = shell()
            .child(head("UPI", "Your UPI app opens with the amount filled in"))
            .child(amounts(app, pal))
            .child(wide("pay-upi", &sum, Kind::Primary).on_press(pay_upi));
        let paypal = shell()
            .child(head("PayPal", "You choose the amount there"))
            .child(wide("pay-paypal", "Open PayPal", Kind::Secondary).on_press(pay_paypal));
        let size = (width - 96.0).min(240.0);
        let centre = |tile: El| row().w_full().justify_center().child(tile);
        return vec![
            intro,
            group(pal, "", "", [upi, paypal]),
            group(
                pal,
                "Pay from another phone",
                "",
                [
                    fold(app, pal, "UPI code", "", || centre(code(pal, &link, "UPI", size))),
                    fold(app, pal, "PayPal code", "", || centre(code(pal, support::PAYPAL_LINK, "PayPal", size))),
                ],
            ),
            group(
                pal,
                "",
                "",
                [copy(pal, "UPI ID", support::UPI_ID), copy(pal, "UPI number", support::UPI_NUMBER)],
            ),
        ];
    }
    let beside = width >= 500.0;
    let size = if beside { ((width - 16.0) / 2.0 - 40.0).min(220.0) } else { 220.0 };
    let upi = group(
        pal,
        "",
        "",
        [shell()
            .child(head("UPI", "Scan with any UPI app"))
            .child(code(pal, &link, "UPI", size))
            .child(amounts(app, pal))],
    );
    let paypal = group(
        pal,
        "",
        "",
        [shell()
            .child(head("PayPal", "Scan with your phone's camera"))
            .child(code(pal, support::PAYPAL_LINK, "PayPal", size))
            .child(button(pal, "pay-paypal", "Open PayPal here", Kind::Secondary).on_press(pay_paypal))],
    );
    let codes = if beside {
        row()
            .w_full()
            .gap(16.0)
            .items_stretch()
            .child(upi.grow(1.0).w(0.0))
            .child(paypal.grow(1.0).w(0.0))
    } else {
        col().w_full().gap(16.0).child(upi).child(paypal)
    };
    vec![
        intro,
        codes,
        group(
            pal,
            "",
            "",
            [copy(pal, "UPI ID", support::UPI_ID), copy(pal, "UPI number", support::UPI_NUMBER)],
        ),
    ]
}

pub fn help(app: &App, pal: &Pal) -> Vec<El> {
    let device = app.state.read().device.short_summary();
    let (form, mail) = (device.clone(), device);
    vec![
        group(
            pal,
            "Something wrong?",
            "Both fill in your version and device. Anyone can read a GitHub report, so leave private chats out.",
            [
                leads(pal, "Report it on GitHub", "").on_press(move |app: &mut App, tx: &mut Tx| {
                    if !support::report_on_github(&form) {
                        app.say("No browser could be opened", tx);
                    }
                }),
                leads(pal, "Email the developer", "").on_press(move |app: &mut App, tx: &mut Tx| {
                    if !support::report_by_email(&mail) {
                        tx.copy(support::EMAIL.to_string());
                        app.say("No mail app found. Address copied", tx);
                    }
                }),
            ],
        ),
        group(
            pal,
            "",
            "",
            [leads(pal, "Known issues", "").on_press(|app: &mut App, tx: &mut Tx| {
                if !support::browse_issues() {
                    app.say("No browser could be opened", tx);
                }
            })],
        ),
    ]
}

fn built_with(pal: &Pal) -> El {
    let blue = if pal.dark { Color { r: 0.089, g: 0.451, b: 0.982, a: 1.0 } } else { Color { r: 0.01, g: 0.13, b: 0.52, a: 1.0 } };
    row()
        .key("built-with-rune")
        .role("button")
        .label("Built with Rune")
        .focusable(true)
        .w_full()
        .padding(16.0)
        .gap(20.0)
        .center_y()
        .hover(pal.raised.alpha(0.5))
        .press_fill(pal.raised)
        .on_press(|app: &mut App, tx: &mut Tx| {
            if !support::visit(support::RUNE) {
                tx.copy(support::RUNE.to_string());
                app.say("No browser could be opened. Link copied", tx);
            }
        })
        .child(logo::rune_word(3.0, blue, pal.text))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong("Drawn with Rune", 14.0, pal.text))
                .child(
                    label("The Rust interface framework behind every screen here", 12.5, pal.muted)
                        .w_full()
                        .wrap(),
                ),
        )
}

pub fn about(app: &App, pal: &Pal) -> Vec<El> {
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    let device = app.state.read().device.clone();
    let hero = col()
        .w_full()
        .py(12.0)
        .gap(14.0)
        .items_center()
        .child(if app.frozen {
            logo::logo(pal, "about-logo", 84.0, false)
        } else {
            logo::drawn(pal, "about-logo", 84.0)
        })
        .child(
            col()
                .gap(4.0)
                .items_center()
                .child(display("Orryn", 38.0, pal.text))
                .child(label("Your private super AI", 14.0, pal.secondary)),
        );
    let info = format!("Orryn {VERSION}, {}, {}", support::platform(), device.short_summary());
    vec![
        hero,
        group(
            pal,
            "",
            "",
            [
                fact(pal, "Version", VERSION),
                fact(pal, "Made by", "MFH Apps and MFH APP Studio"),
                fact(pal, "This device", format!("{}, {} GB memory", device.model, device.ram_tier_gb)),
                fact(pal, "System", support::platform()),
                pressable(
                    pal,
                    line(pal, "App information", "", label("Copy", 13.5, pal.accent)),
                    "Copy app information",
                )
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    tx.copy(info.clone());
                    app.say("App information copied", tx);
                }),
            ],
        ),
        group(
            pal,
            "Built with",
            "",
            [
                built_with(pal),
                link(pal, "llama.cpp", "Runs the models", support::LLAMA),
                link(pal, "sherpa-onnx", "Hearing and voice", support::SHERPA),
            ],
        ),
        group(
            pal,
            "",
            "Copyright © 2026 Mohammed Faiz Hussain. The code is MIT licensed.",
            [
                link(pal, "Source code", "", support::HOME),
                link(pal, "Privacy and security", "", support::PRIVACY),
                link(pal, "Licences", "", support::NOTICES),
            ],
        ),
    ]
}
