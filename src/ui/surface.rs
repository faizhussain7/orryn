mod blocks;
mod charts;
mod clocks;
pub mod file;
mod inputs;
mod order;
mod quiz;
mod table;

pub(super) use blocks::letters;

use std::cell::Cell;
use std::collections::HashMap;

use rune::{El, Tx, col, el, row};
use rune_kit::{Kit, Skeleton};

use super::bits::{SPACE, bar, bar_fits, fold};
use super::motion::{MOVE, step, unfold};
use super::theme::{Kind as Look, Pal, bullet, button, chip, display, divider, label, panel, pill, strong};
use super::{App, cards};
use crate::genui::{GenUiAction, Picture};
use crate::surface::{Action, Kind, Node, blank_unfilled, defaults, fill, holds, live, number, repeat_values, repeats};

const GAP: f32 = 8.0;
const APART: f32 = 16.0;
const FEW: usize = 2;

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
    inside: Cell<bool>,
    growing: Cell<bool>,
}

pub fn view(
    app: &App,
    pal: &Pal,
    kit: &Kit,
    nodes: &[Node],
    scope: &str,
    width: f32,
    pictures: &[Picture],
    growing: bool,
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
        inside: Cell::new(false),
        growing: Cell::new(growing),
        values,
    };
    let parts = scene.list(nodes, scope, width);
    let rest = scene.growing.get().then(|| scene.coming(scope, width));
    col().key(scope).w_full().gap(12.0).shrink().children(parts).children(rest)
}

impl Scene<'_> {
    fn coming(&self, key: &str, width: f32) -> El {
        let bar = |name: &str, share: f32| {
            Skeleton::new().width((width * share).floor()).height(12.0).build(self.kit).key(format!("{key}-{name}"))
        };
        col().key(format!("{key}-coming")).w_full().py(4.0).gap(10.0).child(bar("wide", 0.72)).child(bar("short", 0.44)).transition(step())
    }

    fn list(&self, nodes: &[Node], path: &str, width: f32) -> Vec<El> {
        self.run(nodes, &self.order(nodes), path, width)
    }

    fn run(&self, nodes: &[Node], order: &[usize], path: &str, width: f32) -> Vec<El> {
        let growing = self.growing.replace(false);
        let mut elements = Vec::new();
        let mut place = 0;
        while place < order.len() {
            let at = order[place];
            let node = &nodes[at];
            let key = format!("{path}.{at}");
            let joins = |other: &Node| match node.kind {
                Kind::Step | Kind::Check | Kind::Timer => other.kind == node.kind && other.when.is_none(),
                _ => order::quiz(other),
            };
            if node.when.is_none() && (matches!(node.kind, Kind::Step | Kind::Check | Kind::Timer) || order::quiz(node)) {
                let set: Vec<&Node> = order[place..].iter().map(|at| &nodes[*at]).take_while(|other| joins(other)).collect();
                place += set.len();
                elements.push(match node.kind {
                    Kind::Step => self.steps(&set, &key),
                    Kind::Check => self.checks(&set, &key),
                    Kind::Timer => self.timers(&set, &key),
                    _ if set.len() > 1 => self.quizzes(&set, &key, width),
                    _ => self.quiz(node, &key, node.right.as_deref().unwrap_or_default()),
                });
                continue;
            }
            place += 1;
            self.growing.set(growing && at + 1 == nodes.len());
            if node.when.as_deref().is_none_or(|c| holds(c, &self.values)) {
                match node.kind {
                    Kind::Each => elements.extend(self.repeat(node, &key, width)),
                    Kind::Facts if node.lines.len() > FEW && nodes[..at].iter().any(|before| before.kind == Kind::File) => elements.push(self.details(node, &key, width)),
                    _ => elements.push(self.node(node, &key, width).transition(step())),
                }
            }
        }
        let last = nodes.last().map(|last| last.kind);
        if nodes.is_empty() || growing && matches!(last, Some(Kind::Step | Kind::Check | Kind::Timer | Kind::Choose)) {
            self.growing.set(growing);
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
                inside: Cell::new(self.inside.get()),
                growing: Cell::new(false),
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
        let pal = self.pal;
        let title = self.text(node.arg(0));
        let boxed = self.inside.replace(true);
        let (mut card, width) = match boxed {
            true => (col().key(key).w_full().shrink().gap(12.0), width),
            false => (panel(pal).key(key).shrink().gap(16.0).motion(MOVE), width - 34.0),
        };
        let nodes = &node.children;
        let writing = self.growing.get();
        let note = order::aside(nodes).filter(|_| !writing && !title.is_empty() && !boxed);
        if !title.is_empty() {
            let words = if boxed { strong(title, 15.0, pal.text) } else { display(title, 20.0, pal.text) };
            let note = note.map(|at| label(self.text(nodes[at].arg(0)), 12.5, pal.muted).shrink());
            card = card.child(row().w_full().gap(SPACE).center_y().child(words.grow(1.0).min_w(0.0).wrap_anywhere()).children(note));
        }
        let buttons = nodes.iter().filter(|child| child.kind == Kind::Button).count();
        let before = self.main.replace(buttons == 1 && controls(nodes));
        let order = self.order(&nodes[..note.unwrap_or(nodes.len())]);
        let card = match order::sides(nodes, &order, width) {
            Some(sides) => {
                let half = ((width - order::BETWEEN) / 2.0).floor();
                let last = usize::from(!nodes.is_empty() && sides[1].contains(&(nodes.len() - 1)));
                let sides = sides.iter().enumerate().map(|(side, order)| {
                    self.growing.set(writing && side == last);
                    let parts = self.run(nodes, order, key, half);
                    let coming = self.growing.replace(false).then(|| self.coming(key, half));
                    col().key(format!("{key}-side{side}")).w(half).shrink().gap(16.0).children(parts).children(coming)
                });
                let sides: Vec<El> = sides.collect();
                card.child(row().w_full().gap(order::BETWEEN).items_start().children(sides))
            }
            None => {
                let parts = self.run(nodes, &order, key, width);
                let coming = self.growing.replace(false).then(|| self.coming(key, width));
                card.children(parts).children(coming)
            }
        };
        self.main.set(before);
        self.inside.set(boxed);
        card
    }

    fn node(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let first = self.text(node.arg(0));
        match node.kind {
            Kind::Card => self.card(node, key, width),
            Kind::Deck => self.deck(node, key, width),
            Kind::Timer => self.timers(&[node], key),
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
                let head = super::bits::flips(fold(pal, id.clone(), first, open), id);
                let inside = open.then(|| {
                    let parts = self.list(&node.children, key, width);
                    col().key(format!("{key}-inside")).w_full().gap(12.0).pb(4.0).children(parts).transition(unfold())
                });
                col().key(key).w_full().gap(4.0).shrink().child(head).children(inside)
            }
            Kind::Tabs => self.tabs(node, key, width),
            Kind::Title => display(first, 17.0, pal.text).key(key).w_full().wrap_anywhere(),
            Kind::Text => label(first, 14.5, pal.text).key(key).w_full().wrap_anywhere(),
            Kind::Note => label(first, 13.0, pal.muted).key(key).w_full().wrap_anywhere(),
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
                let name = if first.contains(host) { first } else { format!("{first}, {host}") };
                row()
                    .key(key)
                    .role("link")
                    .label(name.clone())
                    .focusable(true)
                    .py(2.0)
                    .child(label(name, 14.0, pal.accent).min_w(0.0).wrap_anywhere())
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        app.card_action(GenUiAction::OpenUrl(url.clone()), tx)
                    })
            }
            Kind::Stat => self.stat(node, key, width),
            Kind::Progress => self.progress(node, key, width, pal.accent),
            Kind::Ring => self.ring(node, key),
            Kind::Rating => self.rating(node, key),
            Kind::Callout => self.callout(node, key),
            Kind::Chart | Kind::Line => self.chart(node, key, width),
            Kind::Share => self.share(node, key, width),
            Kind::Table => self.table(node, key, width),
            Kind::Step => self.steps(&[node], key),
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
            Kind::Check => self.checks(&[node], key),
            Kind::Divider => divider(pal).key(key),
            Kind::Button => self.button(node, key, first),
            Kind::Input => self.input(node, key),
            Kind::Slider => self.slider(node, key, width),
            Kind::Toggle => self.toggle(node, key),
            Kind::Choose => match &node.right {
                Some(right) => self.quiz(node, key, right),
                None => self.choose(node, key, width),
            },
        }
    }

    fn tabs(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let group = format!("{key}-tabs");
        let picked = self.app.picks.get(&group).copied().unwrap_or(0).min(node.children.len().saturating_sub(1));
        let names: Vec<String> = node.children.iter().map(|tab| self.text(tab.arg(0))).collect();
        let width = self.inner(key, width);
        let turn = |part: El, at: usize| blocks::act(part, GenUiAction::SelectTab(group.clone(), at));
        let head = if bar_fits(&names, width) {
            bar(pal, &format!("{key}-bar"), &names, Some(picked), width, turn)
        } else {
            let pills = names.iter().enumerate().map(|(at, name)| turn(pill(pal, format!("{key}-tab{at}"), name.clone(), at == picked), at));
            row().key(format!("{key}-pills")).w_full().gap(6.0).scroll_x().children(pills)
        };
        let boxed = self.inside.replace(true);
        let body = node.children.get(picked).map(|tab| {
            let body = format!("{key}-body{picked}");
            self.column(tab, &format!("{body}.0"), width).gap(12.0).transition(step())
        });
        self.inside.set(boxed);
        self.framed(key, col().key(key).w_full().gap(16.0).shrink().child(head).children(body))
    }

    fn tiles(&self, node: &Node, key: &str, width: f32, wanted: usize, least: f32) -> El {
        if node.children.len() > 1 && node.children.iter().all(|child| child.kind == Kind::Ring && child.when.is_none()) {
            let lines = node.children.iter().enumerate().map(|(at, child)| self.progress(child, &format!("{key}.{at}"), width, self.pal.border_strong));
            return col().key(key).w_full().gap(14.0).children(lines);
        }
        let fit = (((width + APART) / (least + APART)).floor() as usize).max(1);
        let columns = wanted.clamp(1, 4).min(fit);
        let tile = ((width - APART * (columns - 1) as f32) / columns as f32).floor();
        let before = self.tiled.replace(Some(self.tile_size(&node.children, tile)));
        let children = self.list(&node.children, key, tile);
        self.tiled.set(before);
        let cells = children.into_iter().enumerate().map(|(at, child)| col().key(format!("{key}-cell{at}")).w(tile).child(child));
        row().key(key).w_full().gap(APART).flex_wrap().items_stretch().children(cells)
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
        let wide = look == Look::Primary;
        let made = button(self.pal, key, name, look);
        let made = if wide { made.w_full() } else { made.shrink() };
        made.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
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
