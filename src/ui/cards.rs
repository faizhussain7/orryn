use rune::{Color, Cycle, El, Tx, col, el, icon, row};
use rune_kit::{BarChart, Kit};

use super::bits::{Level, ROW, SPACE, TICK, level, levels, tick};
use super::surface::file;
use super::theme::{Kind, Pal, button, divider, label, panel, strong};
use super::{App, icons};
use crate::genui::{ChartBar, GenUiAction, MetricItem, NativeAction, Picture, SourceItem, UiBlock};
use crate::surface::number;

pub mod changed;
pub mod trial;

fn act(element: El, action: GenUiAction) -> El {
    element.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
}

fn header(pal: &Pal, title: &str, note: Option<String>) -> El {
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(strong(title, 15.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
        .children(note.map(|note| label(note, 13.0, pal.muted).max_w(180.0).pt(1.0).truncate()))
}

pub(super) fn trend(pal: &Pal, hint: &str) -> rune::Color {
    match hint.trim_start().chars().next() {
        Some('+' | '↑' | '▲') => pal.success,
        Some('-' | '−' | '↓' | '▼') => pal.danger,
        _ => pal.muted,
    }
}

fn metrics(pal: &Pal, items: &[MetricItem], width: f32) -> El {
    let most = if width >= 560.0 { 4 } else { 2 };
    let columns = items.len().clamp(1, most) as f32;
    let space = 20.0;
    let wide = ((width - 34.0 - space * (columns - 1.0)) / columns).floor();
    let mut grid = row().w_full().gap(space).flex_wrap();
    for item in items {
        let color = if item.accent { pal.accent } else { pal.text };
        grid = grid.child(
            col()
                .w(wide)
                .gap(2.0)
                .child(strong(item.value.clone(), 24.0, color).w_full().wrap_anywhere())
                .child(label(item.label.clone(), 13.0, pal.muted).w_full().wrap_anywhere())
                .children(item.hint.as_ref().map(|hint| label(hint.clone(), 13.0, trend(pal, hint)).w_full().wrap_anywhere())),
        );
    }
    grid
}

fn said(value: f64, unit: &str) -> String {
    let number = if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") };
    if unit.is_empty() { number } else { format!("{number} {unit}") }
}

fn measured(unit: &str, bars: &[ChartBar]) -> Vec<Level> {
    let most = bars.iter().map(|bar| bar.value).fold(0.0, f64::max).max(f64::EPSILON);
    let one = |bar: &ChartBar| Level { name: bar.label.clone(), value: said(bar.value, unit), part: (bar.value / most) as f32, lead: bar.value >= most };
    bars.iter().map(one).collect()
}

pub(super) fn chart(
    kit: &Kit,
    key: &str,
    name: &str,
    unit: &str,
    bars: impl Iterator<Item = (String, f32)>,
) -> El {
    let unit = unit.to_string();
    BarChart::new(format!("{key}-chart"))
        .label(name)
        .bars(bars)
        .horizontal()
        .format(move |v| {
            let number = if v.fract() == 0.0 {
                format!("{v:.0}")
            } else {
                format!("{v:.1}")
            };
            if unit.is_empty() {
                number
            } else {
                format!("{number} {unit}")
            }
        })
        .build(kit)
        .w_full()
}

const TALLEST: f32 = 520.0;
const ROOMY: f32 = 200.0;
const TAG: f32 = 30.0;

fn framed(wide: f32, high: f32, width: f32) -> [f32; 2] {
    let height = (width * high / wide).min(width * 1.3).min(TALLEST);
    let natural = height * wide / high;
    [if natural >= width * 0.8 { width } else { natural }, height]
}

fn tag(caption: &str, [width, height]: [f32; 2]) -> El {
    row().absolute(0.0, height - TAG - 10.0).w(width).px(10.0).child(
        row()
            .h(TAG)
            .max_w(width - 20.0)
            .px(12.0)
            .radius(TAG / 2.0)
            .center_y()
            .fill(Color::BLACK.alpha(0.5))
            .child(label(caption, 13.0, Color::WHITE).min_w(0.0).truncate()),
    )
}

pub(super) fn picture(
    app: &App,
    pal: &Pal,
    kit: &Kit,
    item: &Picture,
    id: &str,
    caption: &str,
    width: f32,
) -> El {
    let image = app.picture(id, &item.bytes);
    let over = width >= ROOMY && !caption.is_empty();
    let frame = match image.as_ref().and_then(|i| i.size().map(|size| (i, size))) {
        Some((image, [wide, high])) => {
            let (wide, high) = (wide.max(1) as f32, high.max(1) as f32);
            let [across, tall] = framed(wide, high, width);
            let scale = (across / wide).max(tall / high);
            let (w, h) = (wide * scale, high * scale);
            row()
                .size(across, tall)
                .clip_rounded(18.0)
                .transition(rune::Transition::opacity())
                .child(el().absolute((across - w) / 2.0, (tall - h) / 2.0).size(w, h).pixels(image.pixels()))
                .children(over.then(|| tag(caption, [across, tall])))
        }
        None => rune_kit::Skeleton::new()
            .width(width)
            .height(width * 0.7)
            .build(kit),
    };
    col()
        .key(id)
        .role("button")
        .label(caption)
        .focusable(true)
        .w(width)
        .gap(6.0)
        .child(frame)
        .children((!over && !caption.is_empty()).then(|| label(caption, 13.0, pal.muted).w_full().truncate()))
}

pub(super) fn beat(pal: &Pal, key: &str, size: f32) -> El {
    const BEAT: Cycle = Cycle { period: 1.4, phase: 0.0, stops: &[(0.0, 1.0), (0.5, 0.35), (1.0, 1.0)], still: 1.0, fps: super::motion::LOOP };
    el().key(format!("{key}-beat")).size(size, size).radius(size / 2.0).fill(pal.accent).cycle(BEAT)
}

pub(super) fn planned(pal: &Pal, steps: &[String], done: usize, live: bool, key: &str) -> El {
    let lines = steps.iter().enumerate().map(|(at, step)| {
        let (finished, now) = (at < done, at == done && live);
        let mark = match (finished, now) {
            (true, _) => tick(pal, true, true),
            (_, true) => row().size(TICK, TICK).center().shrink().child(beat(pal, &format!("{key}-plan{at}"), 9.0)),
            _ => tick(pal, false, true),
        };
        let words = if now { strong(step.clone(), 14.5, pal.text) } else { label(step.clone(), 14.5, pal.muted) };
        row()
            .key(format!("{key}-plan{at}"))
            .w_full()
            .min_h(38.0)
            .py(5.0)
            .gap(SPACE)
            .center_y()
            .child(mark)
            .child(words.grow(1.0).min_w(0.0).wrap_anywhere())
    });
    col().w_full().children(lines)
}

fn plan(pal: &Pal, steps: &[String], done: usize, key: &str) -> El {
    panel(pal)
        .key(format!("{key}-plan"))
        .shrink()
        .child(header(pal, "Plan", Some(format!("{done} of {} done", steps.len()))))
        .child(planned(pal, steps, done, false, key))
}

fn running(pal: &Pal, job: &str, command: &str, key: &str) -> El {
    let (note, live) = job_state(job);
    let tone = if live { pal.accent } else { pal.muted };
    let mut line = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            row()
                .size(34.0, 34.0)
                .radius(11.0)
                .center()
                .shrink()
                .fill(pal.raised)
                .child(icon(&icons::CODE, 16.0).color(tone)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong(command, 13.0, pal.text).w_full().truncate())
                .child(label(note, 11.5, pal.muted).w_full().truncate()),
        );
    if live {
        let stop = button(pal, format!("{key}-stop"), "Stop", Kind::Secondary).shrink();
        line = line.child(act(stop, GenUiAction::StopCommand(job.to_string())));
    }
    line
}

#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
fn job_state(job: &str) -> (String, bool) {
    use crate::platform::jobs::{State, keyed};
    let Some(job) = keyed(job) else {
        return ("Ended".into(), false);
    };
    let (word, live) = match job.state() {
        State::Running => ("Running", true),
        State::Finished => ("Finished", false),
        State::Failed(_) => ("Failed", false),
        State::Stopped => ("Stopped", false),
    };
    let last = job.last_line();
    (if last.is_empty() { word.into() } else { format!("{word} · {last}") }, live)
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
fn job_state(_: &str) -> (String, bool) {
    ("Ended".into(), false)
}

fn sources(pal: &Pal, items: &[SourceItem], key: &str) -> El {
    let mut line = row()
        .key(format!("{key}-sources"))
        .w_full()
        .gap(8.0)
        .scroll_x();
    for (index, item) in items.iter().enumerate() {
        let letter: String = item
            .domain
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        let site = row()
            .w_full()
            .gap(7.0)
            .center_y()
            .child(
                row()
                    .size(20.0, 20.0)
                    .radius(7.0)
                    .center()
                    .shrink()
                    .fill(pal.accent_soft)
                    .child(strong(letter, 11.0, pal.accent)),
            )
            .child(
                label(item.domain.clone(), 11.5, pal.muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(strong(format!("{}", index + 1), 11.0, pal.muted).shrink());
        let tile = col()
            .key(format!("{key}-source{index}"))
            .role("link")
            .label(format!("{}, {}", item.title, item.domain))
            .focusable(true)
            .w(212.0)
            .shrink()
            .px(12.0)
            .py(11.0)
            .gap(7.0)
            .radius(16.0)
            .fill(pal.card)
            .border(1.0, pal.border)
            .hover_brightness(1.08)
            .press_scale(0.98)
            .child(site)
            .child(
                strong(item.title.clone(), 12.5, pal.text)
                    .w_full()
                    .truncate(),
            )
            .child(
                label(item.snippet.clone(), 11.5, pal.secondary)
                    .w_full()
                    .truncate(),
            );
        line = line.child(act(tile, GenUiAction::OpenUrl(item.url.clone())));
    }
    col()
        .key(key)
        .w_full()
        .gap(8.0)
        .shrink()
        .child(
            row()
                .gap(7.0)
                .center_y()
                .child(rune::icon(&icons::WEB, 14.0).color(pal.accent))
                .child(strong("Sources", 12.5, pal.secondary))
                .child(label(items.len().to_string(), 12.0, pal.muted)),
        )
        .child(line)
}

fn ticked(pal: &Pal, key: String, name: &str, on: bool, round: bool, words: El, action: GenUiAction) -> El {
    let line = row()
        .key(key)
        .role("checkbox")
        .label(name)
        .checked(on)
        .focusable(true)
        .w_full()
        .min_h(ROW)
        .py(4.0)
        .gap(SPACE)
        .center_y()
        .press_scale(0.99)
        .child(tick(pal, on, round))
        .child(words);
    act(line, action)
}

pub fn topics(app: &App, pal: &Pal, kit: &Kit, blocks: &[(usize, &UiBlock)], key: &str, width: f32) -> El {
    let mut card = panel(pal).key(format!("{key}-found")).shrink().gap(14.0).transition(super::motion::arrive());
    for (place, (index, block)) in blocks.iter().enumerate() {
        if place > 0 {
            card = card.child(divider(pal));
        }
        let key = format!("{key}-b{index}");
        card = card.child(filled(app, pal, kit, block, col().key(key.clone()).w_full().gap(10.0), (&key, width, false)));
    }
    card
}

pub fn block(app: &App, pal: &Pal, kit: &Kit, block: &UiBlock, key: &str, width: f32) -> El {
    filled(app, pal, kit, block, panel(pal).key(key).shrink(), (key, width, true))
}

fn filled(app: &App, pal: &Pal, kit: &Kit, block: &UiBlock, card: El, (key, width, alone): (&str, f32, bool)) -> El {
    match block {
        UiBlock::Gallery { title, items } => {
            let inner = width.min(640.0);
            let columns: f32 = match items.len() {
                1 => 1.0,
                _ if inner >= 520.0 => 3.0,
                _ => 2.0,
            };
            let tile = ((inner - 8.0 * (columns - 1.0)) / columns).floor();
            let mut grid = row().w_full().gap(8.0).flex_wrap().items_start();
            for (index, item) in items.iter().enumerate() {
                let id = format!("{key}-pic{index}");
                let link = picture(app, pal, kit, item, &id, &item.title, tile);
                grid = grid.child(act(link.press_scale(0.985), GenUiAction::ViewPictures(items.clone(), index)));
            }
            let head = (items.len() > 1).then(|| header(pal, title, Some(format!("{} pictures", items.len()))));
            col().key(key).w_full().shrink().gap(10.0).children(head).child(grid)
        }
        UiBlock::Sources { items, .. } => sources(pal, items, key),
        UiBlock::Metrics { title, items } => card
            .child(header(pal, title, None))
            .child(metrics(pal, items, width)),
        UiBlock::Chart { title, unit, bars } => {
            let top = bars.iter().max_by(|a, b| a.value.total_cmp(&b.value)).filter(|_| bars.len() > 2);
            let card = card.child(header(pal, title, top.map(|bar| format!("Most: {}", bar.label))));
            let card = if bars.iter().any(|bar| bar.value < 0.0) {
                card.child(chart(kit, key, title, unit, bars.iter().map(|b| (b.label.clone(), b.value as f32))))
            } else {
                card.child(levels(pal, key, &measured(unit, bars), width - 34.0))
            };
            let told = || bars.iter().map(|b| format!("{} {} {unit}", b.label, b.value)).collect::<Vec<_>>().join(", ");
            card.children(alone.then(|| {
                let ask = button(pal, format!("{key}-explain"), "Explain this", Kind::Secondary);
                row().w_full().child(act(ask.shrink(), GenUiAction::SendPrompt(format!("Explain what stands out in {title}: {}", told()))))
            }))
        }
        UiBlock::Plan { steps, done } => plan(pal, steps, *done, key),
        UiBlock::Changed { left, .. } => changed::view(app, pal, &block.undoes(), *left, key),
        UiBlock::Saved { .. } => changed::view(app, pal, &block.undoes(), 0, key),
        UiBlock::Trial { name, from, files, over } => card.child(trial::view(app, pal, kit, (name, from, files, *over), key, width - 34.0)),
        UiBlock::Job { key: job, command } => card.child(running(pal, job, command, key)),
        UiBlock::Table {
            title,
            headers,
            rows,
        } => {
            let columns = headers
                .len()
                .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                .max(1);
            let cell_w = ((width - 30.0) / columns as f32).floor().max(96.0);
            let sort_key = format!("{key}-sort");
            let picked = app.picks.get(&sort_key).copied().unwrap_or(0);
            let mut shown: Vec<&Vec<String>> = rows.iter().collect();
            if picked > 0 {
                let column = (picked - 1) / 2;
                let cell = |row: &Vec<String>| row.get(column).cloned().unwrap_or_default();
                shown.sort_by(|a, b| {
                    let (a, b) = (cell(a), cell(b));
                    match (number(&a), number(&b)) {
                        (Some((x, _)), Some((y, _))) => x.total_cmp(&y),
                        _ => a.to_lowercase().cmp(&b.to_lowercase()),
                    }
                });
                if picked % 2 == 0 {
                    shown.reverse();
                }
            }
            let cell = |value: String, color| {
                col()
                    .w(cell_w)
                    .py(7.0)
                    .pr(8.0)
                    .shrink()
                    .child(label(value, 12.0, color).w_full().wrap_anywhere())
            };
            let mut head = row().gap(0.0);
            for index in 0..columns {
                let name = headers.get(index).cloned().unwrap_or_default();
                let up = index * 2 + 1;
                let (shown_name, next) = if picked == up {
                    (format!("{name} ↑"), up + 1)
                } else if picked == up + 1 {
                    (format!("{name} ↓"), 0)
                } else {
                    (name.clone(), up)
                };
                head = head.child(act(
                    cell(shown_name, pal.muted)
                        .key(format!("{key}-head{index}"))
                        .role("button")
                        .label(format!("Sort by {name}"))
                        .focusable(true),
                    GenUiAction::SelectTab(sort_key.clone(), next),
                ));
            }
            let mut table = col().child(head);
            for cells in shown {
                let mut line = row().gap(0.0);
                for index in 0..columns {
                    let color = if index == 0 { pal.text } else { pal.secondary };
                    line = line.child(cell(cells.get(index).cloned().unwrap_or_default(), color));
                }
                table = table.child(divider(pal)).child(line);
            }
            let mut copy = vec![headers.join(" | ")];
            copy.extend(rows.iter().map(|r| r.join(" | ")));
            card.child(header(pal, title, Some(format!("{} rows", rows.len()))))
                .child(
                    row()
                        .key(format!("{key}-grid"))
                        .w_full()
                        .scroll_x()
                        .child(table),
                )
                .child(act(
                    button(pal, format!("{key}-copy"), "Copy table", Kind::Ghost),
                    GenUiAction::CopyText(copy.join("\n")),
                ))
        }
        UiBlock::Timeline { title, steps } => {
            let id = |index: usize| format!("{key}-step{index}");
            let given = |status: &str| matches!(status, "done" | "complete" | "completed");
            let done: Vec<bool> = steps.iter().enumerate().map(|(index, step)| given(&step.status) ^ app.checked.contains(&id(index))).collect();
            let count = done.iter().filter(|done| **done).count();
            let next = done.iter().position(|done| !done);
            let mut list = col().w_full();
            for (index, step) in steps.iter().enumerate() {
                let (on, now) = (done[index], next == Some(index));
                let words = if now { strong(step.title.clone(), 14.5, pal.text) } else { label(step.title.clone(), 14.5, pal.muted) };
                let text = col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .child(words.w_full().wrap_anywhere())
                    .children((!step.detail.is_empty()).then(|| label(step.detail.clone(), 13.0, pal.muted).w_full().wrap_anywhere()));
                list = list.child(ticked(pal, id(index), &step.title, on, true, text, GenUiAction::ToggleCheck(id(index))));
            }
            card.child(header(pal, title, Some(format!("{count} of {} done", steps.len())))).child(list)
        }
        UiBlock::Progress { title, items } => {
            let mut card = card.child(header(pal, title, None));
            for (index, item) in items.iter().enumerate() {
                let percent = item.percent.clamp(0.0, 100.0);
                let name = match &item.note {
                    Some(note) => format!("{}, {note}", item.label),
                    None => item.label.clone(),
                };
                card = card.child(
                    col()
                        .w_full()
                        .gap(7.0)
                        .child(
                            row()
                                .w_full()
                                .gap(SPACE)
                                .child(label(name, 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
                                .child(strong(format!("{percent:.0}%"), 14.0, pal.text).shrink()),
                        )
                        .child(level(pal, &format!("{key}-part{index}"), percent, width - 34.0, 8.0, pal.accent)),
                );
            }
            card
        }
        UiBlock::Checklist { title, items } => {
            let done = |id: &String, initially: bool| initially ^ app.checked.contains(id);
            let count = items.iter().filter(|i| done(&i.id, i.done)).count();
            let lines = items.iter().map(|item| {
                let on = done(&item.id, item.done);
                let words = label(item.label.clone(), 14.5, if on { pal.muted } else { pal.text }).grow(1.0).min_w(0.0).wrap_anywhere();
                ticked(pal, format!("{key}-{}", item.id), &item.label, on, false, words, GenUiAction::ToggleCheck(item.id.clone()))
            });
            card.child(header(pal, title, Some(format!("{count} of {} done", items.len())))).child(col().w_full().children(lines))
        }
        UiBlock::Files { title, rows } => {
            let mut card = card.child(header(pal, title, None));
            for (index, (path, detail)) in rows.iter().enumerate() {
                let line = file::found(pal, path, detail)
                    .key(format!("{key}-file{index}"))
                    .role("button")
                    .label(format!("Open {path}"))
                    .focusable(true)
                    .w_full()
                    .py(4.0)
                    .radius(10.0)
                    .hover(pal.raised);
                card = card.child(act(line, GenUiAction::OpenFile { path: path.clone(), on: String::new() }));
            }
            card
        }
        UiBlock::KeyValue { title, rows } => {
            let mut card = card.child(header(pal, title, None));
            for (index, (name, value)) in rows.iter().enumerate() {
                let color = match value.to_ascii_lowercase().as_str() {
                    "allowed" | "on" | "ready" => pal.success,
                    "not set" | "off" | "absent" => pal.muted,
                    _ => pal.text,
                };
                let line = file::fact(pal, name, value, color, width - 34.0)
                    .key(format!("{key}-kv{index}"))
                    .role("button")
                    .label(format!("Copy {name}"))
                    .focusable(true)
                    .w_full()
                    .py(3.0)
                    .radius(6.0)
                    .hover(pal.raised);
                card = card.child(act(line, GenUiAction::CopyText(value.clone())));
            }
            card
        }
        UiBlock::ActionCard {
            title,
            subtitle,
            badge,
            fields,
            primary_label,
            primary_prompt,
            copy_payload,
            save_memory,
            native_action,
        } => {
            let mut card = card.child(header(pal, title, badge.clone()));
            if let Some(subtitle) = subtitle {
                card = card.child(label(subtitle.clone(), 12.5, pal.secondary).w_full().wrap_anywhere());
            }
            for (name, value) in fields {
                card = card.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .child(label(name.clone(), 12.0, pal.muted).shrink())
                        .child(
                            label(value.clone(), 12.0, pal.text)
                                .grow(1.0)
                                .min_w(0.0)
                                .wrap_anywhere(),
                        ),
                );
            }
            let primary = native_action
                .as_ref()
                .map(native)
                .or_else(|| primary_prompt.clone().map(GenUiAction::SendPrompt))
                .or_else(|| save_memory.clone().map(GenUiAction::SaveMemory))
                .or_else(|| copy_payload.clone().map(GenUiAction::CopyText));
            if let Some(action) = primary {
                card = card.child(act(
                    button(
                        pal,
                        format!("{key}-go"),
                        primary_label.clone(),
                        Kind::Primary,
                    ),
                    action,
                ));
            }
            card
        }
        UiBlock::App(_) => rune::el(),
        UiBlock::Suggestions { items } => {
            let mut list = col().key(key).w_full().gap(6.0);
            for (index, item) in items.iter().enumerate() {
                let entry = row()
                    .key(format!("{key}-sug{index}"))
                    .role("button")
                    .label(item.label.clone())
                    .focusable(true)
                    .w_full()
                    .px(14.0)
                    .py(10.0)
                    .radius(16.0)
                    .fill(pal.raised.alpha(0.55))
                    .hover_brightness(1.08)
                    .press_scale(0.98)
                    .child(
                        label(item.label.clone(), 12.5, pal.secondary)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap_anywhere(),
                    );
                list = list.child(act(entry, GenUiAction::SendPrompt(item.prompt.clone())));
            }
            list
        }
        UiBlock::Contact {
            name,
            role,
            phone,
            email,
        } => {
            let mut card = card.child(header(pal, name, role.clone()));
            let mut copy = vec![name.clone()];
            let mut actions = row().w_full().gap(8.0).flex_wrap();
            if let Some(phone) = phone {
                copy.push(phone.clone());
                card = card.child(label(phone.clone(), 12.0, pal.secondary).selectable(true));
                actions = actions
                    .child(act(
                        button(pal, format!("{key}-call"), "Call", Kind::Secondary),
                        GenUiAction::DialPhone(phone.clone()),
                    ))
                    .child(act(
                        button(pal, format!("{key}-sms"), "Text", Kind::Secondary),
                        GenUiAction::SendSms(phone.clone(), String::new()),
                    ));
            }
            if let Some(email) = email {
                copy.push(email.clone());
                card = card.child(label(email.clone(), 12.0, pal.secondary).selectable(true));
                actions = actions.child(act(
                    button(pal, format!("{key}-mail"), "Email", Kind::Secondary),
                    GenUiAction::SendEmail(email.clone(), String::new(), String::new()),
                ));
            }
            actions = actions.child(act(
                button(pal, format!("{key}-copy"), "Copy", Kind::Ghost),
                GenUiAction::CopyText(copy.join(" · ")),
            ));
            card.child(actions)
        }
        UiBlock::Schedule {
            title,
            when,
            location,
            notes,
        } => {
            let mut card =
                card.child(header(pal, title, None))
                    .child(label(when.clone(), 12.0, pal.accent));
            for extra in [location, notes].into_iter().flatten() {
                card = card.child(label(extra.clone(), 12.0, pal.secondary).w_full().wrap_anywhere());
            }
            card.child(act(
                button(pal, format!("{key}-keep"), "Remember this", Kind::Ghost),
                GenUiAction::SaveMemory(format!("Event: {title} ({when})")),
            ))
        }
    }
}

fn native(action: &NativeAction) -> GenUiAction {
    match action.clone() {
        NativeAction::GrantPermission(p) => GenUiAction::GrantPermission(p),
        NativeAction::GrantAllPermissions => GenUiAction::GrantAllPermissions,
        NativeAction::CreateCalendarEvent {
            title,
            start_ms,
            end_ms,
            location,
            notes,
        } => GenUiAction::CreateCalendarEvent {
            title,
            start_ms,
            end_ms,
            location,
            notes,
        },
        NativeAction::TriggerReminder {
            title,
            body,
            design,
        } => GenUiAction::TriggerReminder {
            title,
            body,
            design,
        },
        NativeAction::OpenUrl(url) => GenUiAction::OpenUrl(url),
        NativeAction::RunCommand(command) => GenUiAction::RunCommand(command),
        NativeAction::WriteFile { path, text } => GenUiAction::WriteFile { path, text },
        NativeAction::ShareText(text) => GenUiAction::ShareText(text),
    }
}
