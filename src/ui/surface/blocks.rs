use std::time::Duration;

use rune::{El, Tx, col, el, icon, row};
use rune_kit::{LineChart, RollingText};

use super::super::motion::{MOVE, step};
use super::super::theme::{Pal, divider, label, strong, style};
use super::super::{App, cards, icons};
use super::{GAP, Scene, file};
use crate::genui::GenUiAction;
use crate::surface::{Kind, Node, grouped, moment, number, pair, same, series};
use crate::timers::{clock, now, span};

const SHORT_NAME: usize = 6;
const MOST_COLUMNS: usize = 10;
const FIGURE: f32 = 32.0;
const TILE_FIGURE: f32 = 21.0;
const TILE_PAD: f32 = 14.0;
const LEAST_FIGURE: f32 = 15.0;
const LETTER: f32 = 0.6;

pub(super) fn act(element: El, action: GenUiAction) -> El {
    element.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
}

pub(super) fn letters(text: &str) -> f32 {
    text.chars().map(|c| if c as u32 >= 0x1100 { 1.0 } else { LETTER }).sum()
}

fn fitting(text: &str, size: f32, width: f32) -> f32 {
    (width / letters(text).max(LETTER)).clamp(LEAST_FIGURE, size)
}

fn tidy(value: f32) -> String {
    let text = if value.fract().abs() < 0.005 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}").trim_end_matches('0').to_string()
    };
    grouped(&text)
}

fn joined(value: &str, unit: &str) -> String {
    match unit.chars().next() {
        None => value.to_string(),
        Some('$' | '€' | '£' | '₹' | '¥') => format!("{unit}{value}"),
        Some('%' | '°') => format!("{value}{unit}"),
        _ => format!("{value} {unit}"),
    }
}

fn tick(pal: &Pal, on: bool, round: bool) -> El {
    let mark = row()
        .size(20.0, 20.0)
        .radius(if round { 10.0 } else { 6.0 })
        .center()
        .shrink()
        .fill(if on { pal.accent } else { rune::Color::TRANSPARENT })
        .border(1.5, if on { pal.accent } else { pal.border_strong });
    if on {
        mark.child(
            icon(&icons::CHECK, 13.0)
                .color(pal.accent_fg)
                .transition(super::super::motion::swap()),
        )
    } else {
        mark
    }
}

fn crossed(text: String, size: f32, color: rune::Color, on: bool) -> El {
    let end = text.len();
    let words = label(text, size, color);
    if on { words.strike(0, end, None) } else { words }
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
        strong(title, 13.5, self.pal.text).w_full().wrap_anywhere()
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
        let part = (width * percent.clamp(0.0, 100.0) / 100.0).max(if percent > 0.0 { height } else { 0.0 });
        row().w(width).h(height).radius(height / 2.0).fill(self.pal.raised).child(
            el().key(format!("{key}-fill"))
                .size(part, height)
                .radius(height / 2.0)
                .motion(MOVE)
                .fill(color),
        )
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
            .map(|node| fitting(&self.stated(node), TILE_FIGURE, tile - 2.0 * TILE_PAD))
            .fold(TILE_FIGURE, f32::min)
    }

    pub(super) fn stat(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let value = self.stated(node);
        if value.is_empty() {
            return el().key(key);
        }
        let tile = self.tiled.get();
        let mut stat = col().key(key).w_full().gap(if tile.is_some() { 4.0 } else { 2.0 });
        let (size, width) = match tile {
            Some(size) => {
                stat = stat.grow(1.0).px(TILE_PAD).py(12.0).radius(14.0).fill(pal.raised);
                (size, width - 2.0 * TILE_PAD)
            }
            None => (FIGURE, self.inner(key, width)),
        };
        let size = fitting(&value, size, width);
        let color = self.tone(&node.tone);
        let words = if letters(&value) * size <= width {
            self.figure(key, value, size, color)
        } else {
            strong(value, size, color).w_full().wrap_anywhere()
        };
        stat = stat
            .child(label(self.text(node.arg(0)), 12.0, pal.muted).w_full().wrap_anywhere())
            .child(words);
        if !node.arg(2).is_empty() {
            let hint = self.text(node.arg(2));
            let color = cards::trend(pal, &hint);
            stat = stat.child(label(hint, 12.0, color).w_full().wrap_anywhere());
        }
        let points = node.trend.as_ref().map(|trend| super::sparkline(&self.text(trend))).unwrap_or_default();
        if points.len() >= 2 {
            stat = stat.child(self.spark(key, &points, if tile.is_some() { 28.0 } else { 44.0 }));
        }
        stat
    }

    fn spark(&self, key: &str, points: &[f32], height: f32) -> El {
        let pal = self.pal;
        let high = points.iter().copied().fold(f32::MIN, f32::max);
        let low = points.iter().copied().fold(f32::MAX, f32::min).min(high * 0.6);
        let span = (high - low).max(f32::EPSILON);
        let mut bars = row().w_full().h(height).gap(3.0).items_end().mt(4.0);
        for (at, point) in points.iter().enumerate() {
            let last = at + 1 == points.len();
            bars = bars.child(
                el().key(format!("{key}-spark{at}"))
                    .grow(1.0)
                    .h(4.0 + (height - 4.0) * (point - low) / span)
                    .motion(MOVE)
                    .radius(3.0)
                    .fill(if last { pal.accent } else { pal.border_strong }),
            );
        }
        bars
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
            "good" | "success" | "green" => (pal.success, &icons::CHECK),
            "bad" | "danger" | "red" => (pal.danger, &icons::ALERT),
            "warn" | "warning" | "yellow" | "orange" => (pal.accent, &icons::ALERT),
            _ => (pal.accent, &icons::SPARK),
        };
        let mut words = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .child(strong(self.text(node.arg(0)), 13.0, pal.text).w_full().wrap_anywhere());
        if !node.arg(1).is_empty() {
            words = words.child(label(self.text(node.arg(1)), 13.0, pal.secondary).w_full().wrap_anywhere());
        }
        row()
            .key(key)
            .w_full()
            .px(14.0)
            .py(12.0)
            .gap(10.0)
            .radius(14.0)
            .fill(color.alpha(0.10))
            .child(icon(glyph, 17.0).color(color).shrink())
            .child(words)
    }

    pub(super) fn table(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let mut rows: Vec<Vec<String>> = node
            .lines
            .iter()
            .map(|line| line.trim_matches('|').split('|').map(|cell| self.text(cell.trim())).collect())
            .filter(|cells: &Vec<String>| cells.iter().any(|c| c.chars().any(char::is_alphanumeric)))
            .collect();
        if rows.is_empty() {
            return el().key(key);
        }
        let width = self.inner(key, width);
        let head = rows.remove(0);
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(head.len()).max(1);
        let plain = |cell: &str| cell.trim_end_matches('*').trim_end().to_string();
        let numeric: Vec<bool> = (0..columns)
            .map(|at| at > 0 && !rows.is_empty() && rows.iter().all(|row| row.get(at).is_none_or(|cell| number(&plain(cell)).is_some() || cell == "—" || cell == "-")))
            .collect();
        let cell_w = ((width - 12.0 * (columns - 1) as f32) / columns as f32).floor().max(84.0);
        let sort = format!("{key}-sort");
        let picked = self.app.picks.get(&sort).copied().unwrap_or(0);
        let mut shown: Vec<&Vec<String>> = rows.iter().collect();
        if picked > 0 {
            let of = |row: &Vec<String>| row.get((picked - 1) / 2).map(|cell| plain(cell)).unwrap_or_default();
            shown.sort_by(|a, b| {
                let (a, b) = (of(a), of(b));
                match (number(&a), number(&b)) {
                    (Some((x, _)), Some((y, _))) => x.total_cmp(&y),
                    _ => a.to_lowercase().cmp(&b.to_lowercase()),
                }
            });
            if picked % 2 == 0 {
                shown.reverse();
            }
        }
        let place = |cell: El, at: usize| {
            let holder = row().w(cell_w).shrink();
            if numeric[at] { holder.justify_end() } else { holder }.child(cell.max_w(cell_w))
        };
        let mut top = row().gap(12.0).pb(8.0);
        for at in 0..columns {
            let name = head.get(at).cloned().unwrap_or_default();
            let up = at * 2 + 1;
            let (mark, next) = match picked {
                now if now == up => (" ↑", up + 1),
                now if now == up + 1 => (" ↓", 0),
                _ => ("", up),
            };
            let color = if mark.is_empty() { pal.muted } else { pal.accent };
            top = top.child(act(
                place(label(format!("{name}{mark}"), 12.0, color).wrap_anywhere(), at)
                    .key(format!("{key}-head{at}"))
                    .role("button")
                    .label(format!("Sort by {name}"))
                    .focusable(true),
                GenUiAction::SelectTab(sort.clone(), next),
            ));
        }
        let mut body = col().child(top);
        for cells in shown {
            let mut line = row().gap(12.0).py(9.0).items_start();
            for at in 0..columns {
                let cell = cells.get(at).map_or("", String::as_str);
                let best = cell.ends_with('*');
                let text = plain(cell);
                let words = if best {
                    strong(text, 13.0, pal.accent)
                } else {
                    label(text, 13.0, if at == 0 { pal.secondary } else { pal.text })
                };
                line = line.child(place(words.wrap_anywhere(), at));
            }
            let name = cells.first().cloned().unwrap_or_default();
            body = body.child(divider(pal)).child(line.key(format!("{key}-row-{name}")).motion(MOVE));
        }
        let title = self.text(node.arg(0));
        let copy: Vec<String> = std::iter::once(&head).chain(&rows).map(|row| row.join(" | ")).collect();
        let bar = row()
            .w_full()
            .gap(GAP)
            .center_y()
            .child(self.heading(&title).grow(1.0).min_w(0.0))
            .child(act(
                row()
                    .key(format!("{key}-copy"))
                    .role("button")
                    .label("Copy table")
                    .help("Copy table")
                    .focusable(true)
                    .size(28.0, 28.0)
                    .radius(9.0)
                    .center()
                    .shrink()
                    .hover(pal.raised)
                    .press_scale(0.92)
                    .child(icon(&icons::COPY, 14.0).color(pal.muted)),
                GenUiAction::CopyText(copy.join("\n")),
            ));
        let table = col()
            .key(key)
            .w_full()
            .gap(6.0)
            .child(bar)
            .child(row().key(format!("{key}-grid")).w_full().scroll_x().child(body));
        self.framed(key, table)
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
        for (at, (name, value)) in rows.into_iter().enumerate() {
            if at > 0 {
                list = list.child(divider(pal));
            }
            list = list.child(act(
                file::fact(pal, &name, &value, pal.text, width)
                    .key(format!("{key}-kv{at}"))
                    .role("button")
                    .label(format!("Copy {name}"))
                    .focusable(true)
                    .w_full()
                    .py(9.0)
                    .hover_brightness(1.15)
                    .press_scale(0.99),
                GenUiAction::CopyText(value),
            ));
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

    pub(super) fn steps(&self, nodes: &[Node], key: &str) -> El {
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
        let mut list = col().key(key).w_full();
        for (at, (title, detail, _)) in steps.iter().enumerate() {
            let (on, now) = (done[at], current == Some(at));
            let mark = if on {
                tick(pal, true, true).size(24.0, 24.0).min_h(24.0).radius(12.0)
            } else {
                row()
                    .size(24.0, 24.0)
                    .min_h(24.0)
                    .radius(12.0)
                    .center()
                    .shrink()
                    .fill(if now { pal.accent_soft } else { pal.raised })
                    .child(strong((at + 1).to_string(), 12.0, if now { pal.accent } else { pal.muted }))
            };
            let mut rail = col().w(24.0).shrink().items_center().child(mark);
            if at + 1 < steps.len() {
                rail = rail.child(
                    el().w(2.0)
                        .grow(1.0)
                        .min_h(12.0)
                        .my(4.0)
                        .radius(1.0)
                        .fill(if on { pal.accent.alpha(0.55) } else { pal.border }),
                );
            }
            let color = if on { pal.muted } else { pal.text };
            let mut words = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .pt(3.0)
                .min_h(if at + 1 < steps.len() { 44.0 } else { 24.0 })
                .pb(if at + 1 < steps.len() { 14.0 } else { 2.0 })
                .child(strong(title.clone(), 13.5, color).w_full().wrap_anywhere());
            if !detail.is_empty() {
                words = words.child(label(detail.clone(), 13.0, pal.secondary).w_full().wrap_anywhere());
            }
            list = list.child(act(
                row()
                    .key(id(at))
                    .role("checkbox")
                    .label(title.clone())
                    .checked(on)
                    .focusable(true)
                    .w_full()
                    .gap(12.0)
                    .items_stretch()
                    .transition(step())
                    .child(rail)
                    .child(words),
                GenUiAction::ToggleCheck(id(at)),
            ));
        }
        self.framed(key, list)
    }

    pub(super) fn checks(&self, nodes: &[Node], key: &str, width: f32) -> El {
        let pal = self.pal;
        let on: Vec<bool> = nodes.iter().map(|node| self.on(&node.id)).collect();
        let count = on.iter().filter(|on| **on).count();
        let mut list = col().key(key).w_full();
        if nodes.len() > 2 {
            list = list.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .pb(6.0)
                    .child(self.track(key, count as f32 / nodes.len() as f32 * 100.0, width - 60.0, 5.0, pal.accent))
                    .child(
                        row().grow(1.0).justify_end().child(label(format!("{count} of {}", nodes.len()), 12.0, pal.muted)),
                    ),
            );
        }
        for (at, node) in nodes.iter().enumerate() {
            let on = on[at];
            let state = self.state_key(&node.id);
            let name = self.text(node.args.first().unwrap_or(&node.id));
            list = list.child(
                row()
                    .key(format!("{key}-check{at}"))
                    .role("checkbox")
                    .label(name.clone())
                    .checked(on)
                    .focusable(true)
                    .w_full()
                    .min_h(36.0)
                    .gap(12.0)
                    .center_y()
                    .press_scale(0.99)
                    .child(tick(pal, on, false))
                    .child(
                        crossed(name, 13.5, if on { pal.muted } else { pal.text }, on)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap_anywhere(),
                    )
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        app.values.insert(state.clone(), u8::from(!on).to_string());
                        app.tap(tx);
                    }),
            );
        }
        list
    }

    pub(super) fn quiz(&self, node: &Node, key: &str, right: &str) -> El {
        let pal = self.pal;
        let picked = self.values.get(&node.id).cloned().unwrap_or_default();
        let answered = !picked.is_empty();
        let mut list = col()
            .key(key)
            .w_full()
            .gap(GAP)
            .child(strong(self.text(node.arg(0)), 14.0, pal.text).w_full().wrap_anywhere().pb(2.0));
        for (at, option) in node.args.iter().skip(1).enumerate() {
            let text = self.text(option);
            let correct = same(option, right);
            let mine = same(option, &picked);
            let (fill, edge, color, glyph) = match (answered, correct, mine) {
                (true, true, _) => (pal.success.alpha(0.13), pal.success, pal.text, Some(&icons::CHECK)),
                (true, false, true) => (pal.danger.alpha(0.13), pal.danger, pal.text, Some(&icons::CLOSE)),
                (true, ..) => (rune::Color::TRANSPARENT, pal.border, pal.muted, None),
                _ => (pal.raised.alpha(0.6), pal.border, pal.text, None),
            };
            let mut line = row()
                .key(format!("{key}-opt{at}"))
                .role("button")
                .a11y_selected(mine)
                .label(text.clone())
                .focusable(!answered)
                .w_full()
                .min_h(44.0)
                .px(14.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .radius(14.0)
                .fill(fill)
                .border(1.0, edge)
                .child(label(text, 13.5, color).grow(1.0).min_w(0.0).wrap_anywhere());
            if let Some(glyph) = glyph {
                line = line.child(icon(glyph, 16.0).color(edge).shrink().transition(super::super::motion::swap()));
            }
            if !answered {
                let (state, value) = (self.state_key(&node.id), option.clone());
                line = line.hover_brightness(1.1).press_scale(0.985).on_press(move |app: &mut App, tx: &mut Tx| {
                    app.values.insert(state.clone(), value.clone());
                    app.tap(tx);
                });
            }
            list = list.child(line);
        }
        if answered {
            let good = same(&picked, right);
            let mut words = String::from(if good { "Correct." } else { "Not quite." });
            if !good {
                words.push_str(&format!(" The answer is {}.", self.text(right)));
            }
            if !node.why.is_empty() {
                words.push(' ');
                words.push_str(&self.text(&node.why));
            }
            list = list.child(
                label(words, 13.0, if good { pal.success } else { pal.secondary })
                    .key(format!("{key}-why"))
                    .w_full()
                    .wrap_anywhere()
                    .transition(step()),
            );
        }
        list
    }

    pub(super) fn timer(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let name = self.text(node.arg(0));
        let Some(total) = span(&self.text(node.arg(1))) else {
            return el().key(key);
        };
        let id = self.state_key(&format!("timer-{name}"));
        let timer = self.app.timers.get(&id);
        let left = timer.map_or(total, |timer| timer.left(now()));
        let running = timer.is_some_and(|timer| timer.running());
        let percent = 100.0 - left.as_secs_f32() / total.as_secs_f32() * 100.0;
        let round = |suffix: &str, glyph: &'static rune::Icon, title: &str, strong: bool| {
            row()
                .key(format!("{key}-{suffix}"))
                .role("button")
                .label(title)
                .help(title)
                .focusable(true)
                .size(44.0, 44.0)
                .radius(22.0)
                .center()
                .shrink()
                .fill(if strong { pal.accent } else { pal.raised })
                .press_scale(0.93)
                .child(icon(glyph, 18.0).color(if strong { pal.accent_fg } else { pal.text }))
        };
        let (title, glyph) = if running { ("Pause", &icons::PAUSE) } else { ("Start", &icons::PLAY) };
        let mut line = row().w_full().gap(10.0).center_y().child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(name.clone(), 12.5, pal.muted).w_full().wrap_anywhere())
                .child(self.figure(key, clock(left), 32.0, if running { pal.accent } else { pal.text })),
        );
        if timer.is_some() {
            let id = id.clone();
            line = line.child(round("reset", &icons::RETRY, "Reset", false).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.timers.cancel(&id);
                    app.tap(tx);
                },
            ));
        }
        let line = line.child(round("go", glyph, title, true).on_press(move |app: &mut App, tx: &mut Tx| {
            if app.timers.get(&id).is_some() {
                app.timers.toggle(&id, now());
            } else {
                app.timers.start(&id, &name, total, now());
            }
            app.tap(tx);
            tx.request_poll();
        }));
        let width = self.inner(key, width);
        self.framed(
            key,
            col()
                .key(key)
                .w_full()
                .gap(12.0)
                .child(line)
                .child(self.track(key, percent, width, 5.0, pal.accent)),
        )
    }

    pub(super) fn countdown(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let Some(at) = moment(&self.text(node.arg(1))) else {
            return el().key(key);
        };
        let left = (at - chrono::Local::now()).to_std().unwrap_or(Duration::ZERO);
        let minutes = left.as_secs().div_ceil(60);
        let mut parts = row().w_full().gap(GAP);
        for (value, name) in [(minutes / 1440, "days"), (minutes / 60 % 24, "hours"), (minutes % 60, "minutes")] {
            parts = parts.child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .items_center()
                    .py(12.0)
                    .gap(2.0)
                    .radius(14.0)
                    .fill(pal.raised)
                    .child(self.figure(&format!("{key}-{name}"), value.to_string(), 24.0, pal.text))
                    .child(label(name, 12.0, pal.muted)),
            );
        }
        self.framed(
            key,
            col()
                .key(key)
                .w_full()
                .gap(10.0)
                .child(self.heading(&self.text(node.arg(0))))
                .child(parts),
        )
    }

    pub(super) fn deck(&self, node: &Node, key: &str, width: f32) -> El {
        let wide = (width * 0.78).clamp(180.0, 280.0);
        let before = self.tiled.replace(None);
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
        let mut deck = col().key(key).w_full().gap(10.0);
        let title = self.text(node.arg(0));
        if !title.is_empty() {
            deck = deck.child(self.heading(&title));
        }
        deck.child(line)
    }

    fn hover(&self, key: &str) -> Option<usize> {
        self.app.picks.get(&format!("{key}-at")).copied()
    }

    pub(super) fn chart(&self, node: &Node, key: &str, width: f32) -> El {
        let title = self.text(node.arg(0));
        if node.kind == Kind::Line
            && let Some(lines) = self.lines(node, key, &title)
        {
            return self.framed(key, lines);
        }
        let mut unit = self.text(&node.unit);
        let points: Vec<(String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) =
                    line.rsplit_once('=').or_else(|| line.rsplit_once(':')).or_else(|| line.rsplit_once(' '))?;
                let value = self.text(value.trim().trim_matches('"'));
                let sign = value.trim().chars().next().filter(|c| "$€£₹¥".contains(*c));
                let (value, found) = number(&value)?;
                if unit.is_empty() {
                    unit = sign.map_or(found, String::from);
                }
                Some((self.text(name.trim().trim_matches('"')), value as f32))
            })
            .collect();
        let mut card = col().key(key).w_full().gap(10.0).shrink();
        if points.is_empty() {
            return card.child(self.heading(&title));
        }
        if node.kind == Kind::Line && points.len() > 1 {
            let (names, values): (Vec<String>, Vec<f32>) = points.into_iter().unzip();
            return self.framed(key, card.child(self.heading(&title)).child(self.line(key, &title, names, vec![(title.clone(), values)], unit)));
        }
        if points.iter().any(|(_, value)| *value < 0.0) {
            card = card.child(self.heading(&title));
            return self.framed(key, card.child(cards::chart(self.kit, key, &title, &unit, points.into_iter())));
        }
        let width = self.inner(key, width);
        let columns = points.len() > 2
            && points.len() <= MOST_COLUMNS
            && points.iter().all(|(name, _)| name.chars().count() <= SHORT_NAME);
        card = if columns {
            self.columns(card, key, &title, &unit, &points)
        } else {
            self.bars(card.child(self.heading(&title)), key, &unit, &points, width)
        };
        self.framed(key, card)
    }

    fn columns(&self, card: El, key: &str, title: &str, unit: &str, points: &[(String, f32)]) -> El {
        const TALL: f32 = 116.0;
        let pal = self.pal;
        let most = points.iter().map(|(_, value)| *value).fold(f32::EPSILON, f32::max);
        let top = points.iter().position(|(_, value)| *value == most).unwrap_or(0);
        let at = self.hover(key).filter(|at| *at < points.len()).unwrap_or(top);
        let (name, value) = &points[at];
        let head = row()
            .w_full()
            .gap(GAP)
            .items_end()
            .child(self.heading(title).grow(1.0).min_w(0.0))
            .child(label(name.clone(), 12.0, pal.muted).shrink())
            .child(self.figure(key, joined(&tidy(*value), unit), 17.0, pal.text).shrink());
        let mut bars = row().w_full().gap(if points.len() > 7 { 6.0 } else { 10.0 }).items_end();
        for (index, (name, value)) in points.iter().enumerate() {
            let on = index == at;
            bars = bars.child(act(
                col()
                    .key(format!("{key}-col{index}"))
                    .role("button")
                    .label(format!("{name}, {}", joined(&tidy(*value), unit)))
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(TALL + 24.0)
                    .justify_end()
                    .items_center()
                    .gap(8.0)
                    .child(
                        el().key(format!("{key}-bar{index}"))
                            .w_full()
                            .h((TALL * value / most).max(4.0))
                            .motion(MOVE)
                            .radius(7.0)
                            .fill(if on { pal.accent } else { pal.border_strong }),
                    )
                    .child(label(name.clone(), 11.5, if on { pal.text } else { pal.muted }).truncate()),
                GenUiAction::SelectTab(format!("{key}-at"), index),
            ));
        }
        card.child(head).child(bars)
    }

    fn bars(&self, card: El, key: &str, unit: &str, points: &[(String, f32)], width: f32) -> El {
        let pal = self.pal;
        let most = points.iter().map(|(_, value)| *value).fold(f32::EPSILON, f32::max);
        let mut list = col().w_full().gap(12.0);
        for (index, (name, value)) in points.iter().enumerate() {
            let strongest = (*value - most).abs() < f32::EPSILON;
            list = list.child(
                col()
                    .key(format!("{key}-line{index}"))
                    .w_full()
                    .gap(6.0)
                    .child(
                        row()
                            .w_full()
                            .gap(GAP)
                            .child(label(name.clone(), 13.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
                            .child(strong(joined(&tidy(*value), unit), 13.0, pal.text).shrink()),
                    )
                    .child(self.track(
                        &format!("{key}-bar{index}"),
                        value / most * 100.0,
                        width,
                        6.0,
                        if strongest { pal.accent } else { pal.border_strong },
                    )),
            );
        }
        card.child(list)
    }

    fn lines(&self, node: &Node, key: &str, title: &str) -> Option<El> {
        let rows: Vec<(String, Vec<f32>)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, cells) = line.split_once(':').or_else(|| line.split_once('='))?;
                let cells = self.text(cells);
                let values: Option<Vec<f32>> =
                    series(&cells).into_iter().map(|cell| number(cell).map(|(value, _)| value as f32)).collect();
                Some((self.text(name.trim().trim_matches('"')), values?))
            })
            .collect();
        let count = rows.iter().map(|(_, values)| values.len()).min()?;
        if count < 2 || rows.len() < 2 {
            return None;
        }
        let names = rows.iter().map(|(name, _)| name.clone()).collect();
        let all = (0..count.min(5))
            .map(|at| {
                let name = match node.args.get(at + 1) {
                    Some(name) => self.text(name),
                    None => format!("Line {}", at + 1),
                };
                (name, rows.iter().map(|(_, values)| values[at]).collect())
            })
            .collect();
        let mut card = col().key(key).w_full().gap(10.0).shrink();
        if !title.is_empty() {
            card = card.child(self.heading(title));
        }
        Some(card.child(self.line(key, title, names, all, self.text(&node.unit))))
    }

    fn line(&self, key: &str, title: &str, names: Vec<String>, all: Vec<(String, Vec<f32>)>, unit: String) -> El {
        let place = format!("{key}-at");
        let mut chart = LineChart::new(format!("{key}-line"))
            .label(title)
            .labels(names)
            .height(168.0)
            .format(move |value| joined(&tidy(value), &unit))
            .hovered(self.hover(key))
            .on_hover(move |app: &mut App, at| match at {
                Some(at) => drop(app.picks.insert(place.clone(), at)),
                None => drop(app.picks.remove(&place)),
            });
        for (at, (name, values)) in all.into_iter().enumerate() {
            chart = chart.series_colored(name, values, self.shade(at));
        }
        chart.build(self.kit).w_full()
    }

    fn shade(&self, at: usize) -> rune::Color {
        let pal = self.pal;
        match at % 6 {
            0 => pal.accent,
            1 => pal.success,
            2 => pal.secondary,
            3 => pal.danger,
            4 => pal.accent.alpha(0.5),
            _ => pal.muted,
        }
    }

    pub(super) fn share(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let mut parts: Vec<(String, String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) = line.rsplit_once(':').or_else(|| line.rsplit_once('='))?;
                let shown = self.text(value.trim().trim_matches('"'));
                let (value, _) = number(&shown)?;
                (value > 0.0).then(|| (self.text(name.trim().trim_matches('"')), shown, value as f32))
            })
            .collect();
        parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        let total: f32 = parts.iter().map(|(.., value)| value).sum();
        let mut card = col().key(key).w_full().gap(12.0).shrink();
        let title = self.text(node.arg(0));
        if !title.is_empty() {
            card = card.child(self.heading(&title));
        }
        if total <= 0.0 {
            return card;
        }
        let width = self.inner(key, width);
        let gaps = 3.0 * (parts.len() - 1) as f32;
        let mut bar = row().w(width).h(16.0).gap(3.0);
        let mut names = col().w_full();
        for (at, (name, shown, value)) in parts.into_iter().enumerate() {
            let part = value / total;
            let color = self.shade(at);
            bar = bar.child(
                el().key(format!("{key}-part-{name}"))
                    .size(((width - gaps) * part).max(3.0), 16.0)
                    .motion(MOVE)
                    .radius(5.0)
                    .fill(color),
            );
            let mut line = row()
                .w_full()
                .py(7.0)
                .gap(10.0)
                .center_y()
                .child(el().size(9.0, 9.0).radius(4.5).shrink().fill(color))
                .child(label(name, 13.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere());
            if !shown.ends_with('%') && (total - 100.0).abs() > 0.5 {
                line = line.child(label(grouped(&shown), 13.0, pal.muted).shrink());
            }
            names = names.child(line.child(strong(format!("{:.0}%", part * 100.0), 13.0, pal.text).shrink()));
        }
        self.framed(key, card.child(bar).child(names))
    }
}
