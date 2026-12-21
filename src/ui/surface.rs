use std::collections::HashMap;

use rune::{El, TextEdit, Tx, col, el, icon, row};
use rune_kit::{Kit, LineChart, ProgressCircle, Slider, Switch, TextInput};

use super::theme::{Kind as Look, Pal, bullet, button, chip, divider, label, panel, pill, strong};
use super::{App, cards, icons};
use crate::genui::{GenUiAction, Picture, TimelineStep, UiBlock};
use crate::surface::{
    Action, Kind, Node, blank_unfilled, defaults, fill, holds, number, repeat_values, repeats,
    series,
};

const GAP: f32 = 8.0;

struct Scene<'a> {
    app: &'a App,
    pal: &'a Pal,
    kit: &'a Kit,
    scope: &'a str,
    pictures: &'a [Picture],
    values: HashMap<String, String>,
    asks_input: bool,
    repeating: bool,
}

pub fn view(
    app: &App,
    pal: &Pal,
    kit: &Kit,
    nodes: &[Node],
    scope: &str,
    width: f32,
    pictures: &[Picture],
) -> El {
    let mut values = HashMap::new();
    defaults(nodes, &mut values);
    for (id, value) in &mut values {
        let key = format!("{scope}/{id}");
        if let Some(typed) = app.fields.get(&key) {
            value.clone_from(&typed.text);
        } else if let Some(set) = app.values.get(&key) {
            value.clone_from(set);
        }
    }
    let scene = Scene {
        app,
        pal,
        kit,
        scope,
        pictures,
        asks_input: !values.is_empty(),
        repeating: false,
        values,
    };
    col()
        .key(scope)
        .w_full()
        .gap(GAP)
        .shrink()
        .children(scene.list(nodes, scope, width))
}

impl Scene<'_> {
    fn list(&self, nodes: &[Node], path: &str, width: f32) -> Vec<El> {
        let mut elements = Vec::new();
        let mut at = 0;
        while at < nodes.len() {
            let key = format!("{path}.{at}");
            let node = &nodes[at];
            if node.kind == Kind::Step {
                let run = nodes[at..]
                    .iter()
                    .take_while(|n| n.kind == Kind::Step)
                    .count();
                elements.push(self.steps(&nodes[at..at + run], &key, width));
                at += run;
                continue;
            }
            at += 1;
            if node.kind == Kind::Each {
                if node.when.as_deref().is_none_or(|c| holds(c, &self.values)) {
                    elements.extend(self.repeat(node, &key, width));
                }
                continue;
            }
            if node.when.as_deref().is_none_or(|c| holds(c, &self.values)) {
                elements.push(self.node(node, &key, width));
            }
        }
        elements
    }

    fn repeat(&self, node: &Node, key: &str, width: f32) -> Vec<El> {
        if self.repeating {
            return Vec::new();
        }
        let items = repeats(&self.text(node.arg(1)));
        let mut elements = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let mut values = self.values.clone();
            repeat_values(node.arg(0), item, at, items.len(), &mut values);
            let scene = Scene {
                app: self.app,
                pal: self.pal,
                kit: self.kit,
                scope: self.scope,
                pictures: self.pictures,
                values,
                asks_input: self.asks_input,
                repeating: true,
            };
            elements.extend(scene.list(&node.children, &format!("{key}.e{at}"), width));
        }
        elements
    }

    fn text(&self, text: &str) -> String {
        blank_unfilled(&fill(text, &self.values))
    }

    fn column(&self, node: &Node, key: &str, width: f32) -> El {
        col()
            .key(key)
            .w_full()
            .gap(GAP)
            .shrink()
            .children(self.list(&node.children, key, width))
    }

    fn node(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let first = self.text(node.arg(0));
        match node.kind {
            Kind::Card => {
                let mut card = panel(pal).key(key).shrink().gap(10.0);
                if !first.is_empty() {
                    card = card.child(strong(first, 15.0, pal.text).w_full().wrap());
                }
                card.children(self.list(&node.children, key, width - 34.0))
            }
            Kind::Column | Kind::Tab => self.column(node, key, width),
            Kind::Row => {
                let small = |c: &Node| matches!(c.kind, Kind::Button | Kind::Badge | Kind::Link);
                let natural = node.children.iter().all(|c| {
                    small(c)
                        || matches!(c.kind, Kind::Text | Kind::Note)
                            && node.children.iter().any(small)
                });
                let wording = node
                    .children
                    .iter()
                    .any(|c| matches!(c.kind, Kind::Text | Kind::Note));
                if natural && wording {
                    let mut line = row().key(key).w_full().gap(GAP).center_y();
                    for (at, child) in node.children.iter().enumerate() {
                        let made = self.node(child, &format!("{key}.{at}"), width);
                        line = line.child(if matches!(child.kind, Kind::Text | Kind::Note) {
                            el().grow(1.0).shrink().min_w(0.0).child(made)
                        } else {
                            made
                        });
                    }
                    line
                } else if natural {
                    row()
                        .key(key)
                        .w_full()
                        .gap(GAP)
                        .flex_wrap()
                        .center_y()
                        .children(self.list(&node.children, key, width))
                } else {
                    self.tiles(node, key, width, node.children.len(), 128.0)
                }
            }
            Kind::Grid => {
                let columns = first.parse().unwrap_or(2usize);
                self.tiles(node, key, width, columns, 96.0)
            }
            Kind::Section => {
                let id = format!("{key}-open");
                let open = self.app.checked.contains(&id);
                let mark = if open { "−" } else { "+" };
                let head = row()
                    .key(id.clone())
                    .role("button")
                    .label(first.clone())
                    .focusable(true)
                    .w_full()
                    .py(4.0)
                    .gap(GAP)
                    .center_y()
                    .child(strong(first, 13.0, pal.text).grow(1.0).min_w(0.0).wrap())
                    .child(label(mark, 16.0, pal.accent))
                    .on_press(move |app: &mut App| {
                        if !app.checked.remove(&id) {
                            app.checked.insert(id.clone());
                        }
                    });
                let mut section = col().key(key).w_full().gap(GAP).shrink().child(head);
                if open {
                    section = section.children(self.list(&node.children, key, width));
                }
                section
            }
            Kind::Tabs => {
                let group = format!("{key}-tabs");
                let picked = self.app.picks.get(&group).copied().unwrap_or(0);
                let picked = picked.min(node.children.len().saturating_sub(1));
                let mut bar = row().w_full().gap(6.0).flex_wrap();
                for (index, tab) in node.children.iter().enumerate() {
                    let group = group.clone();
                    bar = bar.child(
                        pill(
                            pal,
                            format!("{key}-tab{index}"),
                            self.text(tab.arg(0)),
                            index == picked,
                        )
                        .on_press(move |app: &mut App, tx: &mut Tx| {
                            app.card_action(GenUiAction::SelectTab(group.clone(), index), tx)
                        }),
                    );
                }
                let mut tabs = col().key(key).w_full().gap(GAP).shrink().child(bar);
                if let Some(tab) = node.children.get(picked) {
                    tabs = tabs.child(self.column(tab, &format!("{key}-body{picked}"), width));
                }
                tabs
            }
            Kind::Title => strong(first, 15.0, pal.text).key(key).w_full().wrap(),
            Kind::Text => label(first, 13.0, pal.text).key(key).w_full().wrap(),
            Kind::Note => label(first, 11.5, pal.muted).key(key).w_full().wrap(),
            Kind::Badge => {
                let color = self.tone(&node.tone);
                chip(first, color, pal.raised).key(key).shrink()
            }
            Kind::Link => {
                let url = node.args.last().cloned().unwrap_or_default();
                let host = url
                    .split("//")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .unwrap_or_default();
                let name = format!("{first} ({host})");
                row()
                    .key(key)
                    .role("link")
                    .label(name.clone())
                    .focusable(true)
                    .py(2.0)
                    .child(label(name, 13.0, pal.accent).min_w(0.0).wrap())
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        app.card_action(GenUiAction::OpenUrl(url.clone()), tx)
                    })
            }
            Kind::Stat => {
                if self.text(node.arg(1)).trim().is_empty() {
                    return el().key(key);
                }
                let mut stat = col()
                    .key(key)
                    .w_full()
                    .px(14.0)
                    .py(12.0)
                    .gap(4.0)
                    .radius(14.0)
                    .fill(pal.raised)
                    .child(label(first, 11.5, pal.muted).w_full().wrap())
                    .child(
                        strong(self.text(node.arg(1)), 21.0, self.tone(&node.tone))
                            .w_full()
                            .wrap(),
                    );
                if !node.arg(2).is_empty() {
                    let hint = self.text(node.arg(2));
                    let color = cards::trend(pal, &hint);
                    stat = stat.child(label(hint, 11.5, color).w_full().wrap());
                }
                if let Some(trend) = &node.trend {
                    let points = sparkline(&self.text(trend));
                    if points.len() >= 2 {
                        let high = points.iter().cloned().fold(f32::MIN, f32::max);
                        let low = points.iter().cloned().fold(f32::MAX, f32::min);
                        let span = (high - low).max(f32::EPSILON);
                        let mut bars = row().w_full().h(26.0).gap(3.0).items_end();
                        for (at, point) in points.iter().enumerate() {
                            let last = at + 1 == points.len();
                            let tall = 5.0 + 21.0 * (point - low) / span;
                            bars = bars.child(
                                el()
                                    .key(format!("{key}-spark{at}"))
                                    .grow(1.0)
                                    .h(tall)
                                    .radius(2.0)
                                    .fill(if last { pal.accent } else { pal.border_strong }),
                            );
                        }
                        stat = stat.child(bars);
                    }
                }
                stat
            }
            Kind::Progress => {
                let percent = number(&self.text(node.arg(1)))
                    .map_or(0.0, |(value, _)| value as f32)
                    .clamp(0.0, 100.0);
                col()
                    .key(key)
                    .w_full()
                    .gap(5.0)
                    .child(
                        row()
                            .w_full()
                            .gap(GAP)
                            .child(label(first, 12.0, pal.text).grow(1.0).min_w(0.0).wrap())
                            .child(label(format!("{percent:.0}%"), 12.0, pal.muted)),
                    )
                    .child(
                        row().w(width).h(8.0).radius(4.0).fill(pal.raised).child(
                            el().size((width * percent / 100.0).max(8.0), 8.0)
                                .radius(4.0)
                                .fill(match node.tone.as_str() {
                                    "" => pal.accent,
                                    tone => self.tone(tone),
                                }),
                        ),
                    )
            }
            Kind::Ring => {
                let percent = number(&self.text(node.arg(1)))
                    .map_or(0.0, |(value, _)| value as f32)
                    .clamp(0.0, 100.0);
                let mut tint = self.kit.clone();
                tint.c.icon_muted = match node.tone.as_str() {
                    "" => pal.accent,
                    tone => self.tone(tone),
                };
                row()
                    .key(key)
                    .w_full()
                    .px(14.0)
                    .py(12.0)
                    .gap(12.0)
                    .center_y()
                    .radius(14.0)
                    .fill(pal.raised)
                    .child(
                        ProgressCircle::new(percent / 100.0)
                            .size(38.0)
                            .build(&tint)
                            .shrink(),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(strong(format!("{percent:.0}%"), 17.0, pal.text))
                            .child(label(first, 11.5, pal.muted).w_full().wrap()),
                    )
            }
            Kind::Rating => {
                let (value, _) = number(&self.text(node.arg(1))).unwrap_or_default();
                let mut stars = row().gap(3.0).center_y().shrink();
                for star in 1..=5 {
                    let on = value + 0.25 >= f64::from(star);
                    stars = stars.child(icon(&icons::STAR, 15.0).color(if on {
                        pal.accent
                    } else {
                        pal.border_strong
                    }));
                }
                row()
                    .key(key)
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .child(label(first, 13.0, pal.text).grow(1.0).min_w(0.0).wrap())
                    .child(stars)
                    .child(strong(self.text(node.arg(1)), 13.0, pal.text).shrink())
            }
            Kind::Callout => {
                let color = match node.tone.as_str() {
                    "" => pal.accent,
                    tone => self.tone(tone),
                };
                let mut words = col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(3.0)
                    .child(strong(first, 13.0, pal.text).w_full().wrap());
                if !node.arg(1).is_empty() {
                    words = words.child(
                        label(self.text(node.arg(1)), 12.5, pal.secondary)
                            .w_full()
                            .wrap(),
                    );
                }
                row()
                    .key(key)
                    .w_full()
                    .px(14.0)
                    .py(12.0)
                    .gap(10.0)
                    .radius(14.0)
                    .fill(color.alpha(0.11))
                    .child(icon(&icons::SPARK, 16.0).color(color).shrink())
                    .child(words)
            }
            Kind::Chart | Kind::Line => self.chart(node, key, first),
            Kind::Share => self.share(node, key, first, width),
            Kind::Table => {
                let mut rows: Vec<Vec<String>> = node
                    .lines
                    .iter()
                    .map(|line| {
                        line.trim_matches('|')
                            .split('|')
                            .map(|cell| self.text(cell.trim()))
                            .collect()
                    })
                    .filter(|cells: &Vec<String>| {
                        cells.iter().any(|c| c.chars().any(char::is_alphanumeric))
                    })
                    .collect();
                if rows.is_empty() {
                    return el().key(key);
                }
                let table = UiBlock::Table {
                    title: first,
                    headers: rows.remove(0),
                    rows,
                };
                cards::block(self.app, pal, self.kit, &table, key, width)
            }
            Kind::Step => self.steps(std::slice::from_ref(node), key, width),
            Kind::Facts => {
                let rows: Vec<(String, String)> = node
                    .lines
                    .iter()
                    .filter_map(|line| {
                        let (name, value) =
                            line.split_once(':').or_else(|| line.split_once('='))?;
                        Some((self.text(name.trim()), self.text(value.trim())))
                    })
                    .collect();
                if rows.is_empty() {
                    return el().key(key);
                }
                let block = UiBlock::KeyValue { title: first, rows };
                cards::block(self.app, pal, self.kit, &block, key, width)
            }
            Kind::Plan => {
                let steps: Vec<String> = node.lines.iter().map(|line| self.text(line)).collect();
                if steps.is_empty() {
                    return el().key(key);
                }
                let done = first.parse::<usize>().unwrap_or(0).min(steps.len());
                let block = UiBlock::Plan { steps, done };
                cards::block(self.app, pal, self.kit, &block, key, width)
            }
            Kind::Each => el().key(key),
            Kind::Picture => {
                let number = node.arg(0).parse::<usize>().unwrap_or(0);
                let index = number.wrapping_sub(1);
                match self.pictures.get(index) {
                    Some(picture) => {
                        let caption = match node.args.get(1) {
                            Some(caption) => self.text(caption),
                            None => picture.title.clone(),
                        };
                        let tile = cards::picture(
                            self.app,
                            pal,
                            self.kit,
                            picture,
                            key,
                            &caption,
                            width.min(640.0),
                        );
                        let all = self.pictures.to_vec();
                        tile.on_press(move |app: &mut App, tx: &mut Tx| {
                            app.card_action(GenUiAction::ViewPictures(all.clone(), index), tx)
                        })
                    }
                    None => el().key(key),
                }
            }
            Kind::Bullet => bullet(pal, first).key(key),
            Kind::Check => {
                let on = self.on(&node.id);
                let state = self.state_key(&node.id);
                let name = self.text(node.args.first().unwrap_or(&node.id));
                row()
                    .key(key)
                    .role("checkbox")
                    .label(name.clone())
                    .checked(on)
                    .focusable(true)
                    .w_full()
                    .py(3.0)
                    .gap(10.0)
                    .center_y()
                    .child(
                        el().size(16.0, 16.0)
                            .radius(5.0)
                            .shrink()
                            .fill(if on { pal.accent } else { pal.raised })
                            .border(1.0, pal.border_strong),
                    )
                    .child(label(name, 13.0, pal.text).grow(1.0).min_w(0.0).wrap())
                    .on_press(move |app: &mut App| {
                        app.values.insert(state.clone(), u8::from(!on).to_string());
                    })
            }
            Kind::Divider => divider(pal).key(key),
            Kind::Button => self.button(node, key, first),
            Kind::Input => {
                let state = self.state_key(&node.id);
                let field = self.app.fields.get(&state).unwrap_or(&self.app.blank);
                let name = self.text(node.args.first().unwrap_or(&node.id));
                let input = TextInput::new(field)
                    .label(name.clone())
                    .placeholder(match node.arg(1) {
                        "" => format!("Enter {}", name.to_lowercase()),
                        hint => self.text(hint),
                    })
                    .on_edit(move |app: &mut App| {
                        app.fields
                            .entry(state.clone())
                            .or_insert_with(|| TextEdit::new(""))
                    })
                    .build(self.kit)
                    .key(format!("{key}-field"))
                    .w_full();
                col()
                    .key(key)
                    .w_full()
                    .gap(5.0)
                    .child(label(name, 12.0, pal.secondary).w_full().wrap())
                    .child(input)
            }
            Kind::Slider => {
                let min = node.arg(1).parse().unwrap_or(0.0f32);
                let max = node.arg(2).parse().unwrap_or(100.0f32).max(min + 1.0);
                let value = self
                    .values
                    .get(&node.id)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(min);
                let step = node.args.get(4).and_then(|s| s.parse().ok());
                let step = step.unwrap_or(if max - min > 20.0 { 1.0 } else { 0.5f32 });
                let step = if (max - min).fract() == 0.0 && max - min >= 4.0 {
                    step.max(1.0)
                } else {
                    step
                };
                let state = self.state_key(&node.id);
                let name = self.text(node.arg(0));
                col()
                    .key(key)
                    .w_full()
                    .gap(4.0)
                    .child(
                        row()
                            .w_full()
                            .gap(GAP)
                            .child(
                                label(name.clone(), 12.0, pal.secondary)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .wrap(),
                            )
                            .child(strong(
                                self.text(&format!("{{{}}}", node.id)),
                                13.0,
                                pal.text,
                            )),
                    )
                    .child(
                        Slider::new(format!("{key}-slide"), value)
                            .range(min..=max)
                            .step(step)
                            .label(name)
                            .hide_label()
                            .width(width)
                            .on_change(move |app: &mut App, value, _| {
                                let rounded = (f64::from(value) * 100.0).round() / 100.0;
                                app.values.insert(state.clone(), rounded.to_string());
                            })
                            .build(self.kit),
                    )
            }
            Kind::Toggle => {
                let on = self.on(&node.id);
                let state = self.state_key(&node.id);
                let name = self.text(node.args.first().unwrap_or(&node.id));
                row()
                    .key(key)
                    .w_full()
                    .gap(GAP)
                    .center_y()
                    .child(
                        label(name.clone(), 13.0, pal.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap(),
                    )
                    .child(
                        Switch::new(on)
                            .label(name)
                            .hide_label()
                            .on_toggle(move |app: &mut App| {
                                app.values.insert(state.clone(), u8::from(!on).to_string());
                            })
                            .build(self.kit)
                            .key(format!("{key}-switch")),
                    )
            }
            Kind::Choose => {
                let state = self.state_key(&node.id);
                let picked = self.values.get(&node.id).cloned().unwrap_or_default();
                let mut options = row().w_full().gap(6.0).flex_wrap();
                for (index, option) in node.args.iter().skip(1).enumerate() {
                    let state = state.clone();
                    let value = option.clone();
                    options = options.child(
                        pill(
                            pal,
                            format!("{key}-opt{index}"),
                            self.text(option),
                            *option == picked,
                        )
                        .on_press(move |app: &mut App| {
                            app.values.insert(state.clone(), value.clone());
                        }),
                    );
                }
                col()
                    .key(key)
                    .w_full()
                    .gap(5.0)
                    .child(
                        label(self.text(node.arg(0)), 12.0, pal.secondary)
                            .w_full()
                            .wrap(),
                    )
                    .child(options)
            }
        }
    }

    fn tiles(&self, node: &Node, key: &str, width: f32, wanted: usize, least: f32) -> El {
        let fit = (((width + GAP) / (least + GAP)).floor() as usize).max(1);
        let columns = wanted.clamp(1, 4).min(fit);
        let tile = ((width - GAP * (columns - 1) as f32) / columns as f32).floor();
        let mut grid = row().key(key).w_full().gap(GAP).flex_wrap().items_start();
        for (index, child) in self.list(&node.children, key, tile).into_iter().enumerate() {
            grid = grid.child(col().key(format!("{key}-cell{index}")).w(tile).child(child));
        }
        grid
    }

    fn tone(&self, tone: &str) -> rune::Color {
        match tone {
            "good" | "success" | "green" => self.pal.success,
            "bad" | "danger" | "red" => self.pal.danger,
            "accent" | "primary" => self.pal.accent,
            _ => self.pal.text,
        }
    }

    fn state_key(&self, id: &str) -> String {
        format!("{}/{id}", self.scope)
    }

    fn on(&self, id: &str) -> bool {
        self.values.get(id).is_some_and(|v| v == "1" || v == "true")
    }

    fn lines(&self, node: &Node, key: &str, title: &str) -> Option<El> {
        let rows: Vec<(String, Vec<f32>)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, cells) = line.split_once(':').or_else(|| line.split_once('='))?;
                let cells = self.text(cells);
                let values: Option<Vec<f32>> = series(&cells)
                    .into_iter()
                    .map(|cell| number(cell).map(|(value, _)| value as f32))
                    .collect();
                Some((self.text(name.trim().trim_matches('"')), values?))
            })
            .collect();
        let count = rows.iter().map(|(_, values)| values.len()).min()?;
        if count < 2 || rows.len() < 2 {
            return None;
        }
        let mut chart = LineChart::new(format!("{key}-line"))
            .label(title)
            .labels(rows.iter().map(|(name, _)| name.clone()))
            .height(170.0);
        let mut names = row().w_full().gap(12.0).flex_wrap();
        for at in 0..count.min(5) {
            let color = self.shade(at);
            let name = match node.args.get(at + 1) {
                Some(name) => self.text(name),
                None => format!("Line {}", at + 1),
            };
            let values: Vec<f32> = rows.iter().map(|(_, values)| values[at]).collect();
            chart = chart.series_colored(name.clone(), values, color);
            names = names.child(self.legend(name, color));
        }
        let mut card = col().key(key).w_full().gap(GAP).shrink();
        if !title.is_empty() {
            card = card.child(strong(title, 13.0, self.pal.text).w_full().wrap());
        }
        Some(card.child(chart.build(self.kit).w_full()).child(names))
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

    fn legend(&self, name: String, color: rune::Color) -> El {
        row()
            .gap(6.0)
            .center_y()
            .child(el().size(9.0, 9.0).radius(3.0).shrink().fill(color))
            .child(label(name, 12.0, self.pal.secondary))
    }

    fn share(&self, node: &Node, key: &str, title: String, width: f32) -> El {
        let parts: Vec<(String, String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) = line.rsplit_once(':').or_else(|| line.rsplit_once('='))?;
                let shown = self.text(value.trim().trim_matches('"'));
                let (value, _) = number(&shown)?;
                (value > 0.0).then(|| {
                    (
                        self.text(name.trim().trim_matches('"')),
                        shown,
                        value as f32,
                    )
                })
            })
            .collect();
        let total: f32 = parts.iter().map(|(_, _, value)| value).sum();
        let mut card = col().key(key).w_full().gap(10.0).shrink();
        if !title.is_empty() {
            card = card.child(strong(title, 13.0, self.pal.text).w_full().wrap());
        }
        if total <= 0.0 {
            return card;
        }
        let gaps = 3.0 * (parts.len() - 1) as f32;
        let mut bar = row().w(width).h(14.0).gap(3.0);
        let mut names = col().w_full().gap(6.0);
        for (at, (name, shown, value)) in parts.into_iter().enumerate() {
            let part = value / total;
            let color = self.shade(at);
            bar = bar.child(
                el().size(((width - gaps) * part).max(2.0), 14.0)
                    .radius(4.0)
                    .fill(color),
            );
            let percent = format!("{:.0}%", part * 100.0);
            let mut line = row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(el().size(9.0, 9.0).radius(3.0).shrink().fill(color))
                .child(label(name, 12.5, self.pal.text).grow(1.0).min_w(0.0).wrap());
            if !shown.ends_with('%') {
                line = line.child(label(shown, 12.0, self.pal.muted).shrink());
            }
            names = names.child(line.child(strong(percent, 12.5, self.pal.text).shrink()));
        }
        card.child(bar).child(names)
    }

    fn chart(&self, node: &Node, key: &str, title: String) -> El {
        if node.kind == Kind::Line
            && let Some(lines) = self.lines(node, key, &title)
        {
            return lines;
        }
        let mut unit = String::new();
        let points: Vec<(String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) = line
                    .rsplit_once('=')
                    .or_else(|| line.rsplit_once(':'))
                    .or_else(|| line.rsplit_once(' '))?;
                let value = self.text(value.trim().trim_matches('"'));
                let (value, found) = number(&value)?;
                if unit.is_empty() {
                    unit = found;
                }
                Some((self.text(name.trim().trim_matches('"')), value as f32))
            })
            .collect();
        let mut card = col().key(key).w_full().gap(GAP).shrink();
        if !title.is_empty() {
            card = card.child(strong(title.clone(), 13.0, self.pal.text).w_full().wrap());
        }
        if points.is_empty() {
            return card;
        }
        if node.kind == Kind::Line && points.len() > 1 {
            let (names, values): (Vec<String>, Vec<f32>) = points.into_iter().unzip();
            card.child(
                LineChart::new(format!("{key}-line"))
                    .label(title.clone())
                    .labels(names)
                    .series(title, values)
                    .height(150.0)
                    .build(self.kit)
                    .w_full(),
            )
        } else {
            card.child(cards::chart(
                self.kit,
                key,
                &title,
                &unit,
                points.into_iter(),
            ))
        }
    }

    fn steps(&self, nodes: &[Node], key: &str, width: f32) -> El {
        let block = UiBlock::Timeline {
            title: "Steps".into(),
            steps: nodes
                .iter()
                .map(|node| TimelineStep {
                    title: self.text(node.arg(0)),
                    detail: self.text(node.arg(1)),
                    status: node.tone.clone(),
                })
                .collect(),
        };
        cards::block(self.app, self.pal, self.kit, &block, key, width)
    }

    fn button(&self, node: &Node, key: &str, name: String) -> El {
        let look = if node.tone == "primary" {
            Look::Primary
        } else {
            Look::Secondary
        };
        let action = match &node.action {
            Some(Action::Copy(text)) => GenUiAction::CopyText(self.text(text)),
            Some(Action::Open(url)) => GenUiAction::OpenUrl(self.text(url)),
            Some(Action::Remember(fact)) => GenUiAction::SaveMemory(self.text(fact)),
            Some(Action::Set(id, value)) => {
                let next = crate::surface::evaluate(
                    value.trim_start_matches('{').trim_end_matches('}'),
                    &self.values,
                )
                .map_or_else(|| self.text(value), |v| v.show());
                GenUiAction::SetValue(self.state_key(id), next)
            }
            Some(Action::Ask(prompt)) => GenUiAction::SendPrompt(self.ask(prompt)),
            None => GenUiAction::SendPrompt(self.ask(&name)),
        };
        button(self.pal, key, name, look)
            .shrink()
            .on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
    }

    fn ask(&self, prompt: &str) -> String {
        let filled = self.text(prompt);
        if !self.asks_input || prompt.contains('{') {
            return filled;
        }
        let mut chosen: Vec<String> = self
            .values
            .iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(id, value)| format!("{id}: {value}"))
            .collect();
        if chosen.is_empty() {
            return filled;
        }
        chosen.sort();
        format!("{filled} ({})", chosen.join(", "))
    }
}

fn sparkline(text: &str) -> Vec<f32> {
    text.split([',', ' ', '|'])
        .filter_map(|cell| number(cell.trim()).map(|(value, _)| value as f32))
        .collect()
}
