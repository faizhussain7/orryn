use rune::{Color, Cycle, El, Tx, col, el, icon, row};
use rune_kit::{Kit, Switch};

use super::motion::{MOVE, chevron, swap};
use super::theme::{Pal, label};
use super::{App, icons};

pub const ROW: f32 = 44.0;
pub const TICK: f32 = 22.0;
pub const SPACE: f32 = 12.0;

const PARTS: usize = 24;
const SWEEP: f32 = 2.4;
const LIT: &[(f32, f32)] = &[(0.0, 0.0), (0.12, 1.0), (0.26, 0.0), (1.0, 0.0)];

pub fn sweep(pal: &Pal, key: &str, width: f32, height: f32) -> El {
    let part = width / PARTS as f32;
    let parts = (0..PARTS).map(|at| {
        let light = Cycle { period: SWEEP, phase: at as f32 / PARTS as f32 * 0.74, stops: LIT, still: 0.5, fps: Cycle::DISPLAY_RATE };
        el().key(format!("{key}-{at}")).size(part + 0.5, height).fill(pal.accent).cycle(light)
    });
    row().key(key).w(width).h(height).a11y_hidden().children(parts)
}

pub fn tick(pal: &Pal, on: bool, round: bool) -> El {
    let mark = row()
        .size(TICK, TICK)
        .radius(if round { TICK / 2.0 } else { 7.0 })
        .center()
        .shrink()
        .fill(if on { pal.accent } else { Color::TRANSPARENT })
        .border(1.5, if on { pal.accent } else { pal.border_strong });
    mark.children(on.then(|| icon(&icons::CHECK, 14.0).color(pal.accent_fg).transition(swap())))
}

pub fn level(pal: &Pal, key: &str, percent: f32, width: f32, height: f32, color: Color) -> El {
    let part = (width * percent.clamp(0.0, 100.0) / 100.0).max(if percent > 0.0 { height } else { 0.0 });
    row()
        .w(width)
        .h(height)
        .radius(height / 2.0)
        .fill(pal.raised)
        .child(el().key(format!("{key}-fill")).size(part, height).radius(height / 2.0).motion(MOVE).fill(color))
}

pub struct Level {
    pub name: String,
    pub value: String,
    pub part: f32,
    pub lead: bool,
}

pub fn levels(pal: &Pal, key: &str, all: &[Level], width: f32) -> El {
    let room = |words: fn(&Level) -> &String, share: f32| {
        let longest = all.iter().map(|one| super::surface::letters(words(one)) * 14.0).fold(36.0, f32::max);
        longest.min(width * share).ceil()
    };
    let (left, right) = (room(|one| &one.name, 0.38), room(|one| &one.value, 0.3));
    let track = (width - left - right - 2.0 * SPACE).max(40.0);
    let lines = all.iter().enumerate().map(|(at, one)| {
        let color = if one.lead { pal.accent } else { pal.border_strong };
        row()
            .key(format!("{key}-level{at}"))
            .w_full()
            .min_h(32.0)
            .gap(SPACE)
            .center_y()
            .child(label(one.name.clone(), 14.0, pal.secondary).w(left).shrink().wrap_anywhere())
            .child(level(pal, &format!("{key}-level{at}"), one.part * 100.0, track, 8.0, color).shrink())
            .child(row().w(right).shrink().justify_end().child(super::theme::strong(one.value.clone(), 14.0, pal.text).wrap_anywhere()))
    });
    col().w_full().children(lines)
}

const BAR: f32 = 44.0;
const BAR_EDGE: f32 = 4.0;
const BAR_WORDS: f32 = 13.5;

pub fn bar_fits(names: &[String], width: f32) -> bool {
    let share = (width - 2.0 * BAR_EDGE) / names.len().max(1) as f32;
    (2..=5).contains(&names.len()) && names.iter().all(|name| super::surface::letters(name) * BAR_WORDS + 12.0 <= share)
}

pub fn bar(pal: &Pal, key: &str, names: &[String], picked: Option<usize>, width: f32, pick: impl Fn(El, usize) -> El) -> El {
    let share = (width - 2.0 * BAR_EDGE) / names.len().max(1) as f32;
    let tall = BAR - 2.0 * BAR_EDGE;
    let marker = picked.map(|at| {
        el().key(format!("{key}-marker"))
            .absolute(BAR_EDGE + share * at as f32, BAR_EDGE)
            .size(share, tall)
            .radius(tall / 2.0)
            .motion(MOVE)
            .fill(pal.border_strong)
            .a11y_hidden()
    });
    let parts = names.iter().enumerate().map(|(at, name)| {
        let on = picked == Some(at);
        let ink = if on { pal.text } else { pal.muted };
        let part = row()
            .key(format!("{key}-part{at}"))
            .role("button")
            .label(name.clone())
            .a11y_selected(on)
            .focusable(true)
            .size(share, tall)
            .radius(tall / 2.0)
            .center()
            .shrink()
            .press_scale(0.97)
            .child(super::theme::strong(name.clone(), BAR_WORDS, ink).truncate());
        pick(part, at)
    });
    row().key(key).w(width).h(BAR).px(BAR_EDGE).center_y().radius(BAR / 2.0).fill(pal.raised).children(marker).children(parts)
}

pub fn option(pal: &Pal, key: impl Into<String>, words: impl Into<String>, tag: Option<String>) -> El {
    let words = words.into();
    row()
        .key(key)
        .role("button")
        .label(words.clone())
        .focusable(true)
        .w_full()
        .min_h(48.0)
        .px(16.0)
        .py(10.0)
        .gap(SPACE)
        .center_y()
        .radius(15.0)
        .border(1.0, pal.border_strong)
        .hover(pal.raised)
        .press_scale(0.985)
        .child(label(words, 14.5, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
        .children(tag.map(|tag| label(tag, 13.0, pal.muted).shrink()))
}

pub fn fold(pal: &Pal, key: impl Into<String>, words: impl Into<String>, open: bool) -> El {
    let (key, words) = (key.into(), words.into());
    row()
        .key(key.clone())
        .role("button")
        .label(words.clone())
        .focusable(true)
        .w_full()
        .min_h(ROW)
        .gap(SPACE)
        .center_y()
        .child(label(words, 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
        .child(chevron(pal, &key, open))
}

pub fn fold_now(pal: &Pal, key: impl Into<String>, words: impl Into<String>, now: impl Into<String>, most: f32, open: bool) -> El {
    let (key, words, now) = (key.into(), words.into(), now.into());
    row()
        .key(key.clone())
        .role("button")
        .label(format!("{words}: {now}"))
        .focusable(true)
        .w_full()
        .min_h(ROW)
        .gap(SPACE)
        .center_y()
        .child(label(words, 14.0, pal.text).grow(1.0).min_w(0.0).truncate())
        .child(label(now, 14.0, pal.muted).max_w(most).truncate())
        .child(chevron(pal, &key, open))
}

pub fn flips(line: El, id: String) -> El {
    line.on_press(move |app: &mut App| {
        if !app.checked.remove(&id) {
            app.checked.insert(id.clone());
        }
    })
}

pub fn switched(kit: &Kit, pal: &Pal, key: &str, words: &str, on: bool, turn: impl Fn(&mut App, &mut Tx) + Clone + 'static) -> El {
    let (press, slide) = (turn.clone(), turn);
    row()
        .key(key)
        .w_full()
        .min_h(ROW)
        .gap(SPACE)
        .center_y()
        .on_press(move |app: &mut App, tx: &mut Tx| press(app, tx))
        .child(label(words, 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
        .child(
            Switch::new(on)
                .label(words)
                .hide_label()
                .on_toggle_tx(move |app: &mut App, tx| slide(app, tx))
                .build(kit)
                .key(format!("{key}-switch"))
                .shrink(),
        )
}

pub fn settled(pal: &Pal, mark: El, about: &str, words: &str, more: Option<El>) -> El {
    let mut told = col().grow(1.0).min_w(0.0).gap(2.0);
    if !about.is_empty() {
        told = told.child(label(about, 13.0, pal.muted).w_full().wrap_anywhere());
    }
    row()
        .w_full()
        .min_h(ROW)
        .gap(SPACE)
        .center_y()
        .child(mark)
        .child(told.child(super::theme::strong(words, 14.0, pal.text).w_full().wrap_anywhere()))
        .children(more)
}
