use rune::{El, Tx, col, el, icon, row};
use rune_kit::{ProgressCircle, RollingText};

use super::super::bits::{SPACE, TICK, level, tick};
use super::super::motion::{MOVE, step, swap};
use super::super::theme::{Pal, divider, label, strong, style};
use super::super::{App, cards, icons};
use super::{GAP, Scene, file};
use crate::genui::GenUiAction;
use crate::surface::{Kind, Node, grouped, number, pair};

const FIGURE: f32 = 32.0;
const TILE_FIGURE: f32 = 23.0;
const WORDS: f32 = 16.0;
const BRIEF: usize = 10;
const CHIP: f32 = 130.0;
const ASIDE: f32 = 16.0;
const LEAST_FIGURE: f32 = 15.0;
const LETTER: f32 = 0.6;
const LONG: f32 = 40.0;

pub(super) fn act(element: El, action: GenUiAction) -> El {
    element.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
}

pub(in super::super) fn letters(text: &str) -> f32 {
    text.chars().map(|c| if c as u32 >= 0x1100 { 1.0 } else { LETTER }).sum()
}

fn fitting(text: &str, size: f32, width: f32) -> f32 {
    (width / letters(text).max(LETTER)).clamp(LEAST_FIGURE, size)
}

pub(super) fn tidy(value: f32) -> String {
    let text = if value.fract().abs() < 0.005 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}").trim_end_matches('0').to_string()
    };
    grouped(&text)
}

pub(super) fn joined(value: &str, unit: &str) -> String {
    match unit.chars().next() {
        None => value.to_string(),
        Some('$' | '€' | '£' | '₹' | '¥') => format!("{unit}{value}"),
        Some('%' | '°') => format!("{value}{unit}"),
        _ => format!("{value} {unit}"),
    }
}

fn crossed(text: String, size: f32, color: rune::Color, on: bool) -> El {
    let end = text.len();
    let words = label(text, size, color);
    if on { words.strike(0, end, None) } else { words }
}

fn said(words: String, pal: &Pal) -> El {
    rune::text(words).font(style(15.0, 500.0)).color(pal.text)
}

impl Scene<'_> {
    pub(super) fn framed(&self, key: &str, content: El) -> El {
        let root = key.rsplit_once('.').is_some_and(|(parent, _)| parent == self.scope);
        if root {
            super::panel(self.pal).key(format!("{key}-frame")).shrink().child(content)
        } else {
            content
        }
    }

    pub(super) fn inner(&self, key: &str, width: f32) -> f32 {
        let root = key.rsplit_once('.').is_some_and(|(parent, _)| parent == self.scope);
        if root { width - 34.0 } else { width }
    }

    pub(super) fn heading(&self, title: &str) -> El {
        strong(title, 15.0, self.pal.text).w_full().wrap_anywhere()
    }

    pub(super) fn figure(&self, key: &str, text: String, size: f32, color: rune::Color) -> El {
        let short = text.chars().count() <= 14;
        if short && text.chars().any(|c| c.is_ascii_digit()) {
            RollingText::new(format!("{key}-n"), text)
                .font(style(size, 600.0))
                .color(color)
                .build(self.kit)
        } else {
            strong(text, size, color).w_full().wrap_anywhere()
        }
    }

    pub(super) fn track(&self, key: &str, percent: f32, width: f32, height: f32, color: rune::Color) -> El {
        level(self.pal, key, percent, width, height, color)
    }

    fn stated(&self, node: &Node) -> String {
        let raw = node.arg(1);
        let value = self.text(raw);
        if value.trim().is_empty() {
            return String::new();
        }
        let value = if raw.contains('{') { grouped(&value) } else { value };
        joined(&value, &self.text(&node.unit))
    }

    pub(super) fn tile_size(&self, nodes: &[Node], tile: f32) -> f32 {
        nodes
            .iter()
            .filter(|node| node.kind == Kind::Stat)
            .map(|node| fitting(&self.stated(node), TILE_FIGURE, tile))
            .fold(TILE_FIGURE, f32::min)
    }

    pub(super) fn stat(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let value = self.stated(node);
        if value.is_empty() {
            return el().key(key);
        }
        let tile = self.tiled.get();
        let width = if tile.is_some() { width } else { self.inner(key, width) };
        let brief = number(&value).is_some() || value.chars().count() <= BRIEF;
        let counted = brief && value.chars().any(|c| c.is_ascii_digit()) && letters(&value) * LEAST_FIGURE <= width;
        let size = match tile {
            _ if !counted => WORDS,
            Some(size) => size,
            None => FIGURE,
        };
        let size = fitting(&value, size, width);
        let color = self.tone(&node.tone);
        let words = if letters(&value) * size <= width {
            self.figure(key, value, size, color)
        } else {
            strong(value, size, color).w_full().wrap_anywhere()
        };
        let hint = (!node.arg(2).is_empty()).then(|| {
            let hint = self.text(node.arg(2));
            let color = cards::trend(pal, &hint);
            label(hint, 13.0, color).w_full().wrap_anywhere()
        });
        let name = label(self.text(node.arg(0)), 13.0, pal.muted).w_full().wrap_anywhere();
        let told = col().gap(2.0).child(words).child(name).children(hint);
        let points = node.trend.as_ref().map(|trend| super::sparkline(&self.text(trend))).unwrap_or_default();
        if points.len() < 2 {
            return told.key(key).w_full();
        }
        if tile.is_some() {
            return told.key(key).w_full().child(self.spark(key, &points, 28.0));
        }
        let beside = (width * 0.42).floor();
        row()
            .key(key)
            .w_full()
            .gap(SPACE)
            .items_end()
            .child(told.grow(1.0).min_w(0.0))
            .child(row().w(beside).shrink().child(self.spark(key, &points, 52.0)))
    }

    fn spark(&self, key: &str, points: &[f32], height: f32) -> El {
        let pal = self.pal;
        let high = points.iter().copied().fold(f32::MIN, f32::max);
        let low = points.iter().copied().fold(f32::MAX, f32::min).min(high * 0.6);
        let span = (high - low).max(f32::EPSILON);
        let bars = points.iter().enumerate().map(|(at, point)| {
            el().key(format!("{key}-spark{at}"))
                .grow(1.0)
                .h(4.0 + (height - 4.0) * (point - low) / span)
                .motion(MOVE)
                .radius(3.0)
                .fill(if at + 1 == points.len() { pal.accent } else { pal.border_strong })
        });
        row().w_full().h(height).gap(3.0).items_end().children(bars)
    }

    pub(super) fn ring(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let percent = self.percent(node);
        let mut tint = self.kit.clone();
        tint.c.icon_muted = if node.tone.is_empty() { pal.accent } else { self.tone(&node.tone) };
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(1.0)
            .child(self.figure(key, format!("{percent:.0}%"), 20.0, pal.text))
            .child(label(self.text(node.arg(0)), 13.0, pal.muted).w_full().wrap_anywhere());
        row().key(key).w_full().gap(SPACE).center_y().child(ProgressCircle::new(percent / 100.0).size(44.0).build(&tint).shrink()).child(words)
    }

    pub(super) fn progress(&self, node: &Node, key: &str, width: f32, color: rune::Color) -> El {
        let pal = self.pal;
        let percent = self.percent(node);
        let color = if node.tone.is_empty() { color } else { self.tone(&node.tone) };
        let name = label(self.text(node.arg(0)), 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere();
        let value = self.figure(key, format!("{percent:.0}%"), 14.0, pal.text).shrink();
        col()
            .key(key)
            .w_full()
            .gap(7.0)
            .child(row().w_full().gap(GAP).items_end().child(name).child(value))
            .child(self.track(key, percent, width, 8.0, color))
    }

    pub(super) fn rating(&self, node: &Node, key: &str) -> El {
        const STAR: f32 = 16.0;
        let pal = self.pal;
        let shown = self.text(node.arg(1));
        let value = number(&shown).map_or(0.0, |(value, _)| value as f32);
        let mut stars = row().gap(3.0).center_y().shrink();
        for star in 0..5 {
            let part = ((value - star as f32).clamp(0.0, 1.0) * 2.0).round() / 2.0;
            let mut one = el()
                .size(STAR, STAR)
                .child(icon(&icons::STAR, STAR).absolute(0.0, 0.0).color(pal.border_strong));
            if part > 0.0 {
                one = one.child(
                    el().absolute(0.0, 0.0)
                        .size(STAR * part, STAR)
                        .clip_rounded(0.0)
                        .child(icon(&icons::STAR, STAR).absolute(0.0, 0.0).color(pal.accent)),
                );
            }
            stars = stars.child(one);
        }
        row()
            .key(key)
            .w_full()
            .gap(10.0)
            .center_y()
            .child(label(self.text(node.arg(0)), 13.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
            .child(stars)
            .child(strong(shown, 13.0, pal.text).shrink())
    }

    pub(super) fn callout(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let (color, glyph) = match node.tone.as_str() {
            "good" | "success" | "green" => (pal.success, Some(&icons::CHECK)),
            "bad" | "danger" | "red" => (pal.danger, Some(&icons::ALERT)),
            "warn" | "warning" | "yellow" | "orange" => (pal.accent, Some(&icons::ALERT)),
            _ => (pal.muted, None),
        };
        let (title, words) = (self.text(node.arg(0)), self.text(node.arg(1)));
        let head = |words: El| row().w_full().gap(7.0).center_y().children(glyph.map(|glyph| icon(glyph, 15.0).color(color).shrink())).child(words.grow(1.0).min_w(0.0));
        let told = col().key(key).w_full().gap(3.0);
        if words.is_empty() {
            return told.child(head(said(title, pal).wrap_anywhere()));
        }
        let words = if letters(&words) > LONG { label(words, 14.5, pal.text) } else { said(words, pal) };
        told.child(head(label(title, 13.0, color).wrap_anywhere())).child(words.w_full().wrap_anywhere())
    }

    pub(super) fn facts(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let rows: Vec<(String, String)> = node
            .lines
            .iter()
            .filter_map(|line| pair(line).map(|(name, value)| (self.text(name), self.text(value))))
            .collect();
        if rows.is_empty() {
            return el().key(key);
        }
        let width = self.inner(key, width);
        let mut list = col().key(key).w_full();
        let title = self.text(node.arg(0));
        if !title.is_empty() {
            list = list.child(self.heading(&title).pb(4.0));
        }
        let copies = |line: El, at: usize, name: &str, value: String| {
            let line = line.key(format!("{key}-kv{at}")).role("button").label(format!("Copy {name}")).focusable(true);
            act(line.hover_brightness(1.15).press_scale(0.99), GenUiAction::CopyText(value))
        };
        let share = ((width - ASIDE * (rows.len() - 1) as f32) / rows.len() as f32).floor();
        let short = |(name, value): &(String, String)| {
            letters(name) * 13.0 <= share && letters(value) * 15.0 <= share && crate::place::of(value).is_none()
        };
        if (2..=4).contains(&rows.len()) && rows.iter().all(short) {
            let parts = rows.into_iter().enumerate().map(|(at, (name, value))| {
                let part = col().w(share).gap(1.0).child(strong(value.clone(), 15.0, pal.text)).child(label(name.clone(), 13.0, pal.muted));
                copies(part, at, &name, value)
            });
            return self.framed(key, list.child(row().w_full().gap(ASIDE).children(parts)));
        }
        for (at, (name, value)) in rows.into_iter().enumerate() {
            if at > 0 {
                list = list.child(divider(pal));
            }
            list = list.child(copies(file::fact(pal, &name, &value, pal.text, width).w_full().py(10.0), at, &name, value));
        }
        self.framed(key, list)
    }

    pub(super) fn plan(&self, node: &Node, key: &str) -> El {
        let given = self.text(node.arg(0)).parse::<usize>().unwrap_or(0);
        let steps: Vec<(String, String, bool)> = node
            .lines
            .iter()
            .enumerate()
            .map(|(at, line)| (self.text(line), String::new(), at < given))
            .collect();
        self.path(&steps, key)
    }

    pub(super) fn steps(&self, nodes: &[&Node], key: &str) -> El {
        let steps: Vec<(String, String, bool)> = nodes
            .iter()
            .map(|node| {
                let done = matches!(node.tone.as_str(), "done" | "complete" | "completed" | "good");
                (self.text(node.arg(0)), self.text(node.arg(1)), done)
            })
            .collect();
        self.path(&steps, key)
    }

    fn path(&self, steps: &[(String, String, bool)], key: &str) -> El {
        let pal = self.pal;
        if steps.is_empty() {
            return el().key(key);
        }
        let id = |at: usize| format!("{key}-step{at}");
        let done: Vec<bool> = steps
            .iter()
            .enumerate()
            .map(|(at, (.., given))| given ^ self.app.checked.contains(&id(at)))
            .collect();
        let current = done.iter().position(|done| !done);
        let mut list = col().key(key).w_full().gap(2.0);
        for (at, (title, detail, _)) in steps.iter().enumerate() {
            let (on, now) = (done[at], current == Some(at));
            let mark = if on {
                tick(pal, true, true)
            } else {
                let ink = if now { pal.accent } else { pal.muted };
                let edge = if now { pal.accent } else { pal.border_strong };
                row().size(TICK, TICK).radius(TICK / 2.0).center().shrink().border(1.5, edge).child(strong((at + 1).to_string(), 11.5, ink))
            };
            let words = if now { strong(title.clone(), 14.5, pal.text) } else { label(title.clone(), 14.5, if on { pal.muted } else { pal.secondary }) };
            let told = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(words.w_full().wrap_anywhere())
                .children((!detail.is_empty()).then(|| label(detail.clone(), 13.5, if on { pal.muted } else { pal.secondary }).w_full().wrap_anywhere()));
            let line = row()
                .key(id(at))
                .role("checkbox")
                .label(title.clone())
                .checked(on)
                .focusable(true)
                .w_full()
                .min_h(40.0)
                .py(6.0)
                .gap(SPACE)
                .items_start()
                .press_scale(0.99)
                .transition(step())
                .child(mark)
                .child(told);
            list = list.child(act(line, GenUiAction::ToggleCheck(id(at))));
        }
        self.framed(key, list)
    }

    pub(super) fn checks(&self, nodes: &[&Node], key: &str) -> El {
        let pal = self.pal;
        let on: Vec<bool> = nodes.iter().map(|node| self.on(&node.id)).collect();
        let count = on.iter().filter(|on| **on).count();
        let names: Vec<String> = nodes.iter().map(|node| self.text(node.args.first().unwrap_or(&node.id))).collect();
        let small = names.len() > 2 && names.iter().all(|name| letters(name) * 14.0 <= CHIP);
        let turn = |line: El, at: usize| {
            let (state, next) = (self.state_key(&nodes[at].id), u8::from(!on[at]).to_string());
            line.key(format!("{key}-check{at}")).role("checkbox").label(names[at].clone()).checked(on[at]).focusable(true).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.values.insert(state.clone(), next.clone());
                    app.tap(tx);
                },
            )
        };
        let mut list = col().key(key).w_full().gap(if small { 10.0 } else { 0.0 });
        if nodes.len() > 2 {
            let words = if count == nodes.len() { "All done".into() } else { format!("{count} of {} done", nodes.len()) };
            list = list.child(label(words, 13.0, pal.muted).role("status"));
        }
        if small {
            let chips = names.iter().enumerate().map(|(at, name)| {
                let ink = if on[at] { pal.muted } else { pal.text };
                let chip = row()
                    .h(40.0)
                    .px(16.0)
                    .gap(7.0)
                    .center_y()
                    .shrink()
                    .radius(20.0)
                    .border(1.0, if on[at] { pal.raised } else { pal.border_strong })
                    .fill(if on[at] { pal.raised } else { rune::Color::TRANSPARENT })
                    .press_scale(0.96)
                    .children(on[at].then(|| icon(&icons::CHECK, 14.0).color(pal.accent).transition(swap())))
                    .child(crossed(name.clone(), 14.0, ink, on[at]));
                turn(chip, at)
            });
            return list.child(row().w_full().gap(GAP).flex_wrap().children(chips));
        }
        let lines = names.iter().enumerate().map(|(at, name)| {
            let words = crossed(name.clone(), 14.5, if on[at] { pal.muted } else { pal.text }, on[at]);
            let line = row().w_full().min_h(40.0).py(4.0).gap(SPACE).center_y().press_scale(0.99).child(tick(pal, on[at], false));
            turn(line.child(words.grow(1.0).min_w(0.0).wrap_anywhere()), at)
        });
        list.children(lines)
    }

    pub(super) fn deck(&self, node: &Node, key: &str, width: f32) -> El {
        let wide = (width * 0.78).clamp(180.0, 280.0);
        let before = self.tiled.replace(None);
        let inside = self.inside.replace(false);
        let mut line = row().key(format!("{key}-deck")).w_full().gap(10.0).items_stretch().scroll_x();
        for (at, child) in node.children.iter().enumerate() {
            let place = format!("{key}.{at}");
            let content = if child.kind == Kind::Card {
                self.card(child, &place, wide)
            } else {
                super::panel(self.pal).child(self.node(child, &place, wide - 34.0))
            };
            line = line.child(content.w(wide).shrink());
        }
        self.tiled.set(before);
        self.inside.set(inside);
        let mut deck = col().key(key).w_full().gap(10.0);
        let title = self.text(node.arg(0));
        if !title.is_empty() {
            deck = deck.child(self.heading(&title));
        }
        deck.child(line)
    }

}
