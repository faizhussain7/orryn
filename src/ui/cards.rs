use rune::{El, Tx, col, el, icon, row};
use rune_kit::{BarChart, Kit};

use super::surface::file;
use super::theme::{Kind, Pal, button, chip, divider, label, panel, strong};
use super::{App, icons};
use crate::genui::{GenUiAction, MetricItem, NativeAction, Picture, SourceItem, UiBlock};
use crate::surface::number;

pub mod changed;
pub mod trial;

fn act(element: El, action: GenUiAction) -> El {
    element.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
}

fn header(pal: &Pal, title: &str, note: Option<String>) -> El {
    let mut line = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(strong(title, 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere());
    if let Some(note) = note {
        line = line.child(chip(note, pal.secondary, pal.raised));
    }
    line
}

pub(super) fn trend(pal: &Pal, hint: &str) -> rune::Color {
    match hint.trim_start().chars().next() {
        Some('+' | '↑' | '▲') => pal.success,
        Some('-' | '−' | '↓' | '▼') => pal.danger,
        _ => pal.muted,
    }
}

fn metrics(pal: &Pal, items: &[MetricItem], width: f32) -> El {
    let columns = if width >= 560.0 { 4.0 } else { 2.0 };
    let tile = ((width - 36.0 - 8.0 * (columns - 1.0)) / columns).floor();
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for item in items {
        let mut cell = col()
            .w(tile)
            .px(14.0)
            .py(12.0)
            .gap(4.0)
            .radius(14.0)
            .fill(pal.raised)
            .child(label(item.label.clone(), 11.0, pal.muted).truncate())
            .child(
                strong(
                    item.value.clone(),
                    19.0,
                    if item.accent { pal.accent } else { pal.text },
                )
                .truncate(),
            );
        if let Some(hint) = &item.hint {
            cell = cell.child(label(hint.clone(), 11.5, trend(pal, hint)).truncate());
        }
        grid = grid.child(cell);
    }
    grid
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

fn status_mark(pal: &Pal, status: &str) -> El {
    let (fill, edge) = match status {
        "done" | "complete" | "completed" => (pal.success, pal.success),
        "active" | "current" | "running" | "in_progress" => (pal.accent, pal.accent),
        _ => (rune::Color::TRANSPARENT, pal.border_strong),
    };
    el().size(9.0, 9.0)
        .radius(4.5)
        .fill(fill)
        .border(1.5, edge)
        .shrink()
        .mt(4.0)
}

const TALLEST: f32 = 440.0;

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
    let frame = match image.as_ref().and_then(|i| i.size().map(|size| (i, size))) {
        Some((image, [w, h])) => {
            let height = (width * h as f32 / w.max(1) as f32).min(width * 1.3).min(TALLEST);
            el().pixels(image.pixels())
                .size(height * w as f32 / h.max(1) as f32, height)
                .max_w(width)
                .clip_rounded(14.0)
                .transition(rune::Transition::opacity())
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
        .gap(4.0)
        .child(frame)
        .child(label(caption, 11.0, pal.muted).w_full().truncate())
}

pub(super) fn plan(
    pal: &Pal,
    steps: &[String],
    done: usize,
    live: bool,
    kit: &Kit,
    key: &str,
) -> El {
    let mut list = col().w_full().gap(9.0);
    for (at, step) in steps.iter().enumerate() {
        let (finished, now) = (at < done, at == done && live);
        let mark = if now {
            rune_kit::Spinner::new()
                .fps(super::motion::LOOP)
                .build(kit)
                .size(12.0, 12.0)
        } else if finished {
            icon(&icons::CHECK, 12.0).color(pal.success)
        } else {
            el().size(5.0, 5.0).radius(2.5).fill(pal.border_strong)
        };
        let color = if now {
            pal.text
        } else if finished {
            pal.secondary
        } else {
            pal.muted
        };
        list = list.child(
            row()
                .key(format!("{key}-plan{at}"))
                .w_full()
                .gap(10.0)
                .items_start()
                .child(
                    row()
                        .size(20.0, 20.0)
                        .radius(10.0)
                        .center()
                        .shrink()
                        .fill(if finished {
                            pal.success.alpha(0.14)
                        } else {
                            pal.raised
                        })
                        .child(mark),
                )
                .child(
                    label(step.clone(), 13.0, color)
                        .grow(1.0)
                        .min_w(0.0)
                        .pt(1.0)
                        .wrap_anywhere(),
                ),
        );
    }
    let mut bars = row().w_full().gap(4.0);
    for at in 0..steps.len() {
        bars = bars.child(el().grow(1.0).h(4.0).radius(2.0).fill(if at < done {
            pal.success
        } else {
            pal.raised
        }));
    }
    panel(pal)
        .key(format!("{key}-plan"))
        .shrink()
        .child(header(
            pal,
            "Plan",
            Some(format!("{done} of {} done", steps.len())),
        ))
        .child(bars)
        .child(list)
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

pub fn block(app: &App, pal: &Pal, kit: &Kit, block: &UiBlock, key: &str, width: f32) -> El {
    let card = panel(pal).key(key).shrink();
    match block {
        UiBlock::Gallery { title, items } => {
            let inner = (width - 34.0).min(640.0);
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
                grid = grid.child(act(link, GenUiAction::ViewPictures(items.clone(), index)));
            }
            card.child(header(
                pal,
                title,
                (items.len() > 1).then(|| format!("{} pictures", items.len())),
            ))
            .child(grid)
        }
        UiBlock::Sources { items, .. } => sources(pal, items, key),
        UiBlock::Metrics { title, items } => card
            .child(header(pal, title, None))
            .child(metrics(pal, items, width)),
        UiBlock::Chart { title, unit, bars } => card
            .child(header(pal, title, Some(format!("{} points", bars.len()))))
            .child(chart(
                kit,
                key,
                title,
                unit,
                bars.iter().map(|b| (b.label.clone(), b.value as f32)),
            ))
            .child(act(
                button(
                    pal,
                    format!("{key}-explain"),
                    "Explain this",
                    Kind::Secondary,
                ),
                GenUiAction::SendPrompt(format!(
                    "Explain what stands out in {title}: {}",
                    bars.iter()
                        .map(|b| format!("{} {} {unit}", b.label, b.value))
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            )),
        UiBlock::Plan { steps, done } => plan(pal, steps, *done, false, kit, key),
        UiBlock::Changed { command, files, left } => card.child(changed::view(app, pal, (command, files, *left), key)),
        UiBlock::Saved {
            path,
            written: _,
            before,
        } => {
            let saved = block.undoes();
            let undone = crate::files::undone(&saved);
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let note = match (undone, before) {
                (true, _) => "Undone",
                (false, Some(_)) => "Replaced. The old version is kept",
                (false, None) => "New file",
            };
            let place = if folder.is_empty() {
                note.to_string()
            } else {
                format!("{note} · {folder}")
            };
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
                        .child(icon(&icons::FILE, 16.0).color(pal.accent)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(strong(name, 13.0, pal.text).w_full().truncate())
                        .child(label(place, 11.5, pal.muted).w_full().truncate()),
                );
            if !undone {
                line = line.child(act(
                    button(pal, format!("{key}-undo"), "Undo", Kind::Secondary).shrink(),
                    GenUiAction::Undo(saved),
                ));
            }
            card.child(line)
        }
        UiBlock::Trial { name, from, files, over } => card.child(trial::view(app, pal, (name, from, files, *over), key)),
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
            let mut card = card.child(header(pal, title, Some(format!("{} steps", steps.len()))));
            for (index, step) in steps.iter().enumerate() {
                let id = format!("{key}-step{index}");
                let status = if app.checked.contains(&id) {
                    "done"
                } else {
                    step.status.as_str()
                };
                let mut text = col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(label(step.title.clone(), 12.5, pal.text).w_full().wrap_anywhere());
                if !step.detail.is_empty() {
                    text = text.child(label(step.detail.clone(), 11.5, pal.muted).w_full().wrap_anywhere());
                }
                let line = row()
                    .key(id.clone())
                    .role("checkbox")
                    .label(step.title.clone())
                    .checked(status == "done")
                    .focusable(true)
                    .w_full()
                    .py(3.0)
                    .gap(10.0)
                    .child(status_mark(pal, status))
                    .child(text);
                card = card.child(act(line, GenUiAction::ToggleCheck(id)));
            }
            card
        }
        UiBlock::Progress { title, items } => {
            let mut card = card.child(header(pal, title, Some(format!("{} items", items.len()))));
            let track = width - 30.0;
            for item in items {
                let percent = item.percent.clamp(0.0, 100.0);
                let detail = match &item.note {
                    Some(note) => format!("{percent:.0}% · {note}"),
                    None => format!("{percent:.0}%"),
                };
                card = card.child(
                    col()
                        .w_full()
                        .gap(5.0)
                        .child(
                            row()
                                .w_full()
                                .gap(8.0)
                                .child(
                                    label(item.label.clone(), 12.0, pal.text)
                                        .grow(1.0)
                                        .min_w(0.0)
                                        .truncate(),
                                )
                                .child(label(detail, 11.5, pal.muted).shrink()),
                        )
                        .child(
                            el().w_full().h(8.0).radius(4.0).fill(pal.raised).child(
                                el().h(8.0)
                                    .w((track * percent / 100.0).max(8.0))
                                    .radius(4.0)
                                    .fill(pal.accent),
                            ),
                        ),
                );
            }
            card
        }
        UiBlock::Checklist { title, items } => {
            let done = |id: &String, initially: bool| initially ^ app.checked.contains(id);
            let count = items.iter().filter(|i| done(&i.id, i.done)).count();
            let mut card = card.child(header(pal, title, Some(format!("{count}/{}", items.len()))));
            for item in items {
                let on = done(&item.id, item.done);
                let mut mark = row()
                    .size(18.0, 18.0)
                    .radius(5.0)
                    .center()
                    .shrink()
                    .border(1.5, if on { pal.accent } else { pal.border_strong })
                    .fill(if on {
                        pal.accent
                    } else {
                        rune::Color::TRANSPARENT
                    });
                if on {
                    mark = mark.child(rune::icon(&icons::CHECK, 13.0).color(pal.accent_fg));
                }
                let line = row()
                    .key(format!("{key}-{}", item.id))
                    .role("checkbox")
                    .label(item.label.clone())
                    .checked(on)
                    .focusable(true)
                    .w_full()
                    .py(4.0)
                    .gap(10.0)
                    .center_y()
                    .child(mark)
                    .child(
                        label(
                            item.label.clone(),
                            12.5,
                            if on { pal.muted } else { pal.text },
                        )
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap_anywhere(),
                    );
                card = card.child(act(line, GenUiAction::ToggleCheck(item.id.clone())));
            }
            card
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
