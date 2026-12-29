use rune::{El, Tx, col, el, icon, row};
use rune_kit::{Kit, Spinner, Switch};

use super::super::motion::{LOOP, chevron, unfold};
use super::super::theme::{Kind, Pal, button, label, pill};
use super::super::{App, icons};
use super::heading;
use crate::state::AppSettings;

pub fn card(pal: &Pal, rows: impl IntoIterator<Item = El>) -> El {
    let mut card = col()
        .w_full()
        .shrink()
        .radius(20.0)
        .clip_rounded(20.0)
        .fill(pal.card)
        .border(1.0, pal.border);
    for (at, line) in rows.into_iter().enumerate() {
        if at > 0 {
            card = card.child(
                row()
                    .w_full()
                    .px(16.0)
                    .child(el().grow(1.0).h(1.0).fill(pal.border.alpha(0.7))),
            );
        }
        card = card.child(line);
    }
    card
}

pub fn group(pal: &Pal, title: &str, note: &str, rows: impl IntoIterator<Item = El>) -> El {
    let mut group = col().w_full().shrink().gap(8.0);
    if !title.is_empty() {
        group = group.child(heading(pal, title));
    }
    group = group.child(card(pal, rows));
    if !note.is_empty() {
        group = group.child(label(note, 12.5, pal.muted).w_full().wrap().px(4.0));
    }
    group
}

pub fn line(pal: &Pal, title: impl Into<String>, hint: impl Into<String>, control: El) -> El {
    let hint = hint.into();
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(label(title, 14.0, pal.text).w_full().wrap());
    if !hint.is_empty() {
        words = words.child(label(hint, 12.5, pal.muted).w_full().wrap());
    }
    row()
        .w_full()
        .min_h(52.0)
        .px(16.0)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .child(words)
        .child(control.shrink())
}

pub fn named(pal: &Pal, title: &'static str, input: El) -> El {
    col().w_full().gap(6.0).child(label(title, 12.5, pal.muted).w_full().wrap()).child(input)
}

pub fn tile(pal: &Pal, glyph: &'static rune::Icon, size: f32, ink: rune::Color) -> El {
    row()
        .size(size, size)
        .radius(size * 0.28)
        .center()
        .shrink()
        .fill(pal.raised)
        .child(icon(glyph, size * 0.5).color(ink))
}

pub fn opener(pal: &Pal, key: &str, lead: El, title: &str, words: String, ink: rune::Color, open: bool) -> El {
    row()
        .key(format!("{key}-open"))
        .role("button")
        .label(format!("{title}, {words}"))
        .focusable(true)
        .w_full()
        .min_h(64.0)
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .hover(pal.raised.alpha(0.5))
        .child(lead)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 14.0, pal.text).w_full().truncate())
                .child(label(words, 12.5, ink).w_full().wrap().max_lines(3)),
        )
        .child(chevron(pal, key, open))
}

pub fn pressable(pal: &Pal, row: El, name: &str) -> El {
    row.key(format!("row-{name}"))
        .role("button")
        .label(name)
        .focusable(true)
        .hover(pal.raised.alpha(0.5))
        .press_fill(pal.raised)
}

pub fn fact(pal: &Pal, title: &str, value: impl Into<String>) -> El {
    row()
        .w_full()
        .min_h(48.0)
        .px(16.0)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .child(label(title, 14.0, pal.text).shrink())
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .justify_end()
                .child(label(value, 13.5, pal.muted).min_w(0.0).wrap()),
        )
}

pub fn leads(pal: &Pal, title: &'static str, hint: impl Into<String>) -> El {
    let next = icon(&icons::NEXT, 14.0).color(pal.muted);
    pressable(pal, line(pal, title, hint, next), title)
}

pub fn system(pal: &Pal, screen: &'static str, title: &'static str) -> El {
    leads(pal, title, "").on_press(move |app: &mut App, tx: &mut Tx| {
        if !crate::tools::open_system(screen) {
            app.say("That screen is not available here", tx);
        }
    })
}

pub fn link(pal: &Pal, title: &'static str, hint: &str, to: &'static str) -> El {
    leads(pal, title, hint).on_press(move |app: &mut App, tx: &mut Tx| app.visit(to, tx))
}

pub fn waits(
    pal: &Pal,
    kit: &Kit,
    words: &str,
    page: Option<String>,
    cancel: impl Fn(&mut App) + Send + Sync + 'static,
) -> El {
    let again = page.map(|page| {
        button(pal, "waits-browser", "Open again", Kind::Secondary)
            .on_press(move |app: &mut App, tx: &mut Tx| app.visit(&page, tx))
    });
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(Spinner::new().fps(LOOP).build(kit).size(14.0, 14.0))
        .child(label(words, 13.0, pal.secondary).grow(1.0).min_w(0.0).wrap())
        .children(again)
        .child(button(pal, "waits-cancel", "Cancel", Kind::Ghost).on_press(move |app: &mut App, tx: &mut Tx| {
            cancel(app);
            tx.request_poll();
        }))
}

pub fn switch(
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

pub fn fold(app: &App, pal: &Pal, title: &'static str, value: impl Into<String>, inside: impl FnOnce() -> El) -> El {
    let open = app.unfolded == Some(title);
    let value = value.into();
    let head = pressable(
        pal,
        line(
            pal,
            title,
            "",
            row()
                .gap(8.0)
                .center_y()
                .child(label(value.clone(), 13.5, if open { pal.accent } else { pal.muted }))
                .child(chevron(pal, title, open)),
        ),
        title,
    )
    .label(format!("{title}, {value}"))
    .on_press(move |app: &mut App, tx: &mut Tx| {
        app.unfolded = if app.unfolded == Some(title) { None } else { Some(title) };
        app.tap(tx);
    });
    let mut fold = col().w_full().shrink().child(head);
    if open {
        fold = fold.child(
            col()
                .key(format!("inside-{title}"))
                .w_full()
                .px(16.0)
                .pt(2.0)
                .pb(16.0)
                .gap(10.0)
                .transition(unfold())
                .child(inside()),
        );
    }
    fold
}

pub fn choice(
    app: &App,
    pal: &Pal,
    title: &'static str,
    options: &[(&str, u64)],
    current: u64,
    set: fn(&mut AppSettings, u64),
) -> El {
    let shown = options
        .iter()
        .find(|(_, value)| *value == current)
        .map_or_else(|| current.to_string(), |(name, _)| (*name).to_string());
    fold(app, pal, title, shown, || {
        let mut pills = row().w_full().gap(8.0).flex_wrap();
        for &(name, value) in options {
            pills = pills.child(
                pill(pal, format!("{title}-{value}"), name, value == current)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.set_choice(set, value, tx)),
            );
        }
        pills
    })
}

impl App {
    pub fn visit(&mut self, page: &str, tx: &mut Tx) {
        if !crate::support::visit(page) {
            tx.copy(page.to_string());
            self.say("No browser could be opened. Link copied", tx);
        }
    }

    pub fn set_choice(&mut self, set: fn(&mut AppSettings, u64), value: u64, tx: &mut Tx) {
        {
            let mut state = self.state.write();
            set(&mut state.settings, value);
            state.settings.apply_downloads();
            state.save_settings();
        }
        self.tap(tx);
        tx.request_poll();
    }
}
