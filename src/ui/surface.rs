use std::collections::HashMap;

use rune::{El, TextEdit, Tx, col, el, row};
use rune_kit::{Kit, LineChart, Slider, Switch, TextInput};

use super::theme::{Kind as Look, Pal, bullet, button, chip, divider, label, panel, pill, strong};
use super::{App, cards};
use crate::genui::{GenUiAction, Picture, TimelineStep, UiBlock};
use crate::surface::{Action, Kind, Node, blank_unfilled, defaults, fill, holds, number};

const GAP: f32 = 8.0;

struct Scene<'a> {
    app: &'a App,
    pal: &'a Pal,
    kit: &'a Kit,
    scope: &'a str,
    pictures: &'a [Picture],
    values: HashMap<String, String>,
    asks_input: bool,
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
            if node.when.as_deref().is_none_or(|c| holds(c, &self.values)) {
                elements.push(self.node(node, &key, width));
            }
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
                    card = card.child(strong(first, 14.0, pal.text).w_full().wrap());
                }
                card.children(self.list(&node.children, key, width - 34.0))
            }
            Kind::Column | Kind::Tab => self.column(node, key, width),
            Kind::Row => {
                let natural = node
                    .children
                    .iter()
                    .all(|c| matches!(c.kind, Kind::Button | Kind::Badge | Kind::Link));
                if natural {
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
                let mut stat = col()
                    .key(key)
                    .w_full()
                    .padding(10.0)
                    .gap(3.0)
                    .radius(10.0)
                    .fill(pal.raised)
                    .child(label(first, 11.0, pal.muted).w_full().wrap())
                    .child(
                        strong(self.text(node.arg(1)), 17.0, self.tone(&node.tone))
                            .w_full()
                            .wrap(),
                    );
                if !node.arg(2).is_empty() {
                    stat = stat.child(
                        label(self.text(node.arg(2)), 11.0, pal.muted)
                            .w_full()
                            .wrap(),
                    );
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
                        row().w(width).h(6.0).radius(3.0).fill(pal.raised).child(
                            el().size(width * percent / 100.0, 6.0)
                                .radius(3.0)
                                .fill(self.tone(&node.tone)),
                        ),
                    )
            }
            Kind::Chart | Kind::Line => self.chart(node, key, first),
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
                    .placeholder(self.text(node.arg(1)))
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

    fn chart(&self, node: &Node, key: &str, title: String) -> El {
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
