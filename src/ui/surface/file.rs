use rune::{Color, El, col, icon, row};

use super::super::icons;
use super::super::theme::{Kind as Look, Pal, button, label, strong};
use super::Scene;
use super::blocks::{act, letters};
use crate::genui::GenUiAction;
use crate::place::{self, Place};
use crate::surface::Node;

const WORDS: f32 = 13.0;
const SPACE: f32 = 12.0;

fn mark(pal: &Pal, folder: bool, size: f32) -> El {
    row()
        .size(size, size)
        .radius(size * 0.3)
        .center()
        .fill(pal.accent_soft)
        .child(icon(if folder { &icons::FOLDER } else { &icons::FILE }, size * 0.5).color(pal.accent))
}

fn named(pal: &Pal, place: &Place, note: &str) -> El {
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(strong(place.name.clone(), 13.5, pal.text).w_full().wrap_anywhere());
    if !place.within.is_empty() {
        words = words.child(label(place.within.clone(), 12.0, pal.muted).w_full().wrap_anywhere());
    }
    if !note.is_empty() {
        words = words.child(label(note, 12.5, pal.secondary).w_full().wrap_anywhere());
    }
    words
}

pub fn found(pal: &Pal, path: &str, note: &str) -> El {
    let place = place::named(path);
    row()
        .gap(10.0)
        .center_y()
        .child(mark(pal, place.folder, 32.0))
        .child(named(pal, &place, note))
}

pub fn fact(pal: &Pal, name: &str, value: &str, color: Color, width: f32) -> El {
    let title = label(name, 12.5, pal.muted);
    if let Some(place) = place::of(value) {
        let line = row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(mark(pal, place.folder, 32.0))
            .child(named(pal, &place, ""));
        return col().gap(6.0).child(title.w_full().wrap_anywhere()).child(line);
    }
    let words = label(value, WORDS, color).wrap_anywhere();
    if (letters(name) + letters(value)) * WORDS + SPACE > width {
        col().gap(3.0).child(title.w_full().wrap_anywhere()).child(words.w_full())
    } else {
        row().gap(SPACE).child(title.grow(1.0)).child(words.shrink())
    }
}

impl Scene<'_> {
    pub(super) fn file(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let path = self.text(node.arg(0));
        if path.trim().is_empty() {
            return col().key(key);
        }
        let mut place = place::named(&path);
        let on = self.text(&node.on);
        let on_this_device = on.is_empty();
        if !on.is_empty() {
            place.within = if place.within.is_empty() { on.clone() } else { format!("{on} · {}", place.within) };
        }
        let open = act(
            button(pal, format!("{key}-open"), "Open", Look::Secondary).label(format!("Open {}", place.name)),
            GenUiAction::OpenFile { path: path.clone(), on },
        );
        let mut actions = row().w_full().gap(super::GAP).flex_wrap().child(open);
        if on_this_device && crate::personal::papers::scan(&path) {
            actions = actions.child(act(
                button(pal, format!("{key}-keep"), "Save to My documents", Look::Secondary)
                    .label(format!("Save {} to My documents", place.name)),
                GenUiAction::KeepFile { path: path.clone() },
            ));
        }
        if !crate::personal::papers::kept(&path) {
            actions = actions.child(act(
                button(pal, format!("{key}-path"), "Copy path", Look::Ghost).label(format!("Copy the path of {}", place.name)),
                GenUiAction::CopyText(path.clone()),
            ));
        }
        let body = col()
            .key(key)
            .w_full()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(mark(pal, place.folder, 40.0))
                    .child(named(pal, &place, &self.text(node.arg(1)))),
            )
            .child(actions);
        self.framed(key, body)
    }
}
