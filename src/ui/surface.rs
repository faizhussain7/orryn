mod blocks;
pub mod file;

use std::cell::Cell;
use std::collections::HashMap;

use rune::{El, TextEdit, Tx, col, el, row};
use rune_kit::{Kit, ProgressCircle, Slider, Switch, TextInput};

use super::motion::{chevron, step, unfold};
use super::theme::{Kind as Look, Pal, bullet, button, chip, display, divider, label, panel, pill, strong};
use super::{App, cards};
use crate::genui::{GenUiAction, Picture};
use crate::surface::{
    Action, Kind, Node, blank_unfilled, defaults, fill, grouped, holds, live, number, repeat_values,
    repeats,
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
    tiled: Cell<Option<f32>>,
    main: Cell<bool>,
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
    let typed = !values.is_empty();
    live(nodes, &mut values);
    let scene = Scene {
        app,
        pal,
        kit,
        scope,
        pictures,
        asks_input: typed,
        repeating: false,
        tiled: Cell::new(None),
        main: Cell::new(false),
        values,
    };
    col()
        .key(scope)
        .w_full()
        .gap(12.0)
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
            if matches!(node.kind, Kind::Step | Kind::Check) && node.when.is_none() {
                let run = nodes[at..].iter().take_while(|n| n.kind == node.kind && n.when.is_none()).count();
                let nodes = &nodes[at..at + run];
                elements.push(match node.kind {
                    Kind::Step => self.steps(nodes, &key),
                    _ => self.checks(nodes, &key, width),
                });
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
                elements.push(self.node(node, &key, width).transition(step()));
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
                tiled: Cell::new(self.tiled.get()),
                main: Cell::new(self.main.get()),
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

    fn card(&self, node: &Node, key: &str, width: f32) -> El {
        let title = self.text(node.arg(0));
        let mut card = panel(self.pal).key(key).shrink().gap(14.0);
        if !title.is_empty() {
            card = card.child(display(title, 19.0, self.pal.text).w_full().wrap_anywhere());
        }
        let buttons = node.children.iter().filter(|child| child.kind == Kind::Button).count();
        let before = self.main.replace(buttons == 1 && controls(&node.children));
        let card = card.children(self.list(&node.children, key, width - 34.0));
        self.main.set(before);
        card
    }

    fn node(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let first = self.text(node.arg(0));
        match node.kind {
            Kind::Card => self.card(node, key, width),
            Kind::Deck => self.deck(node, key, width),
            Kind::Timer => self.timer(node, key, width),
            Kind::Countdown => self.countdown(node, key),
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
                let head = row()
                    .key(id.clone())
                    .role("button")
                    .label(first.clone())
                    .focusable(true)
                    .w_full()
                    .min_h(40.0)
                    .gap(GAP)
                    .center_y()
                    .child(strong(first, 13.5, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
                    .child(chevron(pal, key, open))
                    .on_press(move |app: &mut App| {
                        if !app.checked.remove(&id) {
                            app.checked.insert(id.clone());
                        }
                    });
                let mut section = col().key(key).w_full().gap(GAP).shrink().child(head);
                if open {
                    section = section.child(
                        col()
                            .key(format!("{key}-inside"))
                            .w_full()
                            .gap(10.0)
                            .children(self.list(&node.children, key, width))
                            .transition(unfold()),
                    );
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
                let mut tabs = col().key(key).w_full().gap(12.0).shrink().child(bar);
                if let Some(tab) = node.children.get(picked) {
                    let body = format!("{key}-body{picked}");
                    let inside = self.column(tab, &format!("{body}.0"), self.inner(key, width));
                    let inside = inside.gap(10.0).transition(step());
                    tabs = tabs.child(self.framed(key, inside));
                }
                tabs
            }
            Kind::Title => display(first, 17.0, pal.text).key(key).w_full().wrap_anywhere(),
            Kind::Text => label(first, 13.5, pal.text).key(key).w_full().wrap_anywhere(),
            Kind::Note => label(first, 12.0, pal.muted).key(key).w_full().wrap_anywhere(),
            Kind::Badge => {
                let color = self.tone(&node.tone);
                chip(first, color, pal.raised).key(key).min_w(48.0).justify_center().shrink()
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
                    .child(label(name, 13.0, pal.accent).min_w(0.0).wrap_anywhere())
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        app.card_action(GenUiAction::OpenUrl(url.clone()), tx)
                    })
            }
            Kind::Stat => self.stat(node, key, width),
            Kind::Progress => {
                let percent = self.percent(node);
                let color = match node.tone.as_str() {
                    "" => pal.accent,
                    tone => self.tone(tone),
                };
                col()
                    .key(key)
                    .w_full()
                    .gap(7.0)
                    .child(
                        row()
                            .w_full()
                            .gap(GAP)
                            .items_end()
                            .child(label(first, 13.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
                            .child(self.figure(key, format!("{percent:.0}%"), 13.0, pal.text).shrink()),
                    )
                    .child(self.track(key, percent, width, 8.0, color))
            }
            Kind::Ring => {
                let percent = self.percent(node);
                let mut tint = self.kit.clone();
                tint.c.icon_muted = match node.tone.as_str() {
                    "" => pal.accent,
                    tone => self.tone(tone),
                };
                row()
                    .key(key)
                    .w_full()
                    .grow(1.0)
                    .px(14.0)
                    .py(12.0)
                    .gap(12.0)
                    .center_y()
                    .radius(14.0)
                    .fill(pal.raised)
                    .child(
                        ProgressCircle::new(percent / 100.0)
                            .size(42.0)
                            .build(&tint)
                            .shrink(),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(self.figure(key, format!("{percent:.0}%"), 18.0, pal.text))
                            .child(label(first, 12.0, pal.muted).w_full().wrap_anywhere()),
                    )
            }
            Kind::Rating => self.rating(node, key),
            Kind::Callout => self.callout(node, key),
            Kind::Chart | Kind::Line => self.chart(node, key, width),
            Kind::Share => self.share(node, key, width),
            Kind::Table => self.table(node, key, width),
            Kind::Step => self.steps(std::slice::from_ref(node), key),
            Kind::Facts => self.facts(node, key, width),
            Kind::File => self.file(node, key),
            Kind::Plan => self.plan(node, key),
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
            Kind::Check => self.checks(std::slice::from_ref(node), key, width),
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
                    .child(label(name, 13.0, pal.secondary).w_full().wrap_anywhere())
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
                            .items_end()
                            .child(
                                label(name.clone(), 13.0, pal.secondary)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .wrap_anywhere(),
                            )
                            .child(self.figure(key, self.amount(node, value), 16.0, pal.text).shrink()),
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
                        label(name.clone(), 13.5, pal.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap_anywhere(),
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
            Kind::Choose if node.right.is_some() => {
                self.quiz(node, key, node.right.as_deref().unwrap_or_default())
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
                        label(self.text(node.arg(0)), 13.0, pal.secondary)
                            .w_full()
                            .wrap_anywhere(),
                    )
                    .child(options)
            }
        }
    }

    fn tiles(&self, node: &Node, key: &str, width: f32, wanted: usize, least: f32) -> El {
        let fit = (((width + GAP) / (least + GAP)).floor() as usize).max(1);
        let columns = wanted.clamp(1, 4).min(fit);
        let tile = ((width - GAP * (columns - 1) as f32) / columns as f32).floor();
        let mut grid = row().key(key).w_full().gap(GAP).flex_wrap().items_stretch();
        let before = self.tiled.replace(Some(self.tile_size(&node.children, tile)));
        let children = self.list(&node.children, key, tile);
        self.tiled.set(before);
        for (index, child) in children.into_iter().enumerate() {
            grid = grid.child(col().key(format!("{key}-cell{index}")).w(tile).child(child));
        }
        grid
    }

    fn tone(&self, tone: &str) -> rune::Color {
        match tone {
            "good" | "success" | "green" => self.pal.success,
            "bad" | "danger" | "red" => self.pal.danger,
            "accent" | "primary" | "warn" | "warning" | "yellow" | "orange" => self.pal.accent,
            _ => self.pal.text,
        }
    }

    fn state_key(&self, id: &str) -> String {
        format!("{}/{id}", self.scope)
    }

    fn on(&self, id: &str) -> bool {
        self.values.get(id).is_some_and(|v| v == "1" || v == "true")
    }

    fn percent(&self, node: &Node) -> f32 {
        number(&self.text(node.arg(1)))
            .map_or(0.0, |(value, _)| value as f32)
            .clamp(0.0, 100.0)
    }

    fn amount(&self, node: &Node, value: f32) -> String {
        let shown = self.text(&format!("{{{}}}", node.id));
        let shown = if value >= 1000.0 { grouped(&shown) } else { shown };
        match node.unit.chars().next() {
            None => shown,
            Some('$' | '€' | '£' | '₹' | '¥') => format!("{}{shown}", node.unit),
            Some('%' | '°') => format!("{shown}{}", node.unit),
            _ => format!("{shown} {}", node.unit),
        }
    }

    fn button(&self, node: &Node, key: &str, name: String) -> El {
        let look = if node.tone == "primary" || self.main.get() {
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

fn controls(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| {
        matches!(node.kind, Kind::Input | Kind::Slider | Kind::Toggle | Kind::Choose) || controls(&node.children)
    })
}
