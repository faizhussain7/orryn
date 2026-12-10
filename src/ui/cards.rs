use rune::{El, Tx, col, el, row};
use rune_kit::{BarChart, Kit, Markdown};

use super::theme::{Kind, Pal, bullet, button, chip, divider, label, panel, pill, strong};
use super::{App, icons};
use crate::compose::number;
use crate::genui::{GenUiAction, MetricItem, NativeAction, UiBlock};

fn act(element: El, action: GenUiAction) -> El {
    element.on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
}

fn header(pal: &Pal, title: &str, note: Option<String>) -> El {
    let mut line = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(strong(title, 13.0, pal.text).grow(1.0).min_w(0.0).wrap());
    if let Some(note) = note {
        line = line.child(chip(note, pal.secondary, pal.raised));
    }
    line
}

fn metrics(pal: &Pal, items: &[MetricItem], width: f32) -> El {
    let columns = if width >= 560.0 { 4.0 } else { 2.0 };
    let tile = ((width - 36.0 - 8.0 * (columns - 1.0)) / columns).floor();
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for item in items {
        let mut cell = col()
            .w(tile)
            .padding(10.0)
            .gap(3.0)
            .radius(10.0)
            .fill(pal.raised)
            .child(label(item.label.clone(), 11.0, pal.muted).truncate())
            .child(
                strong(
                    item.value.clone(),
                    16.0,
                    if item.accent { pal.accent } else { pal.text },
                )
                .truncate(),
            );
        if let Some(hint) = &item.hint {
            let color = if hint.starts_with('+') {
                pal.success
            } else if hint.starts_with('-') {
                pal.danger
            } else {
                pal.muted
            };
            cell = cell.child(label(hint.clone(), 11.0, color).truncate());
        }
        grid = grid.child(cell);
    }
    grid
}

fn chart(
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

pub fn block(app: &App, pal: &Pal, kit: &Kit, block: &UiBlock, key: &str, width: f32) -> El {
    let card = panel(pal).key(key).shrink();
    match block {
        UiBlock::Image {
            title,
            page_url,
            bytes,
        } => {
            let inner = (width - 28.0).min(520.0);
            let image = app.picture(key, bytes);
            let ratio = image
                .as_ref()
                .and_then(|i| i.size())
                .map(|[w, h]| h as f32 / (w.max(1)) as f32);
            let frame = match (image, ratio) {
                (Some(image), Some(ratio)) => {
                    let height = (inner * ratio).min(420.0);
                    el().pixels(image.pixels())
                        .size(height / ratio.max(0.01), height)
                        .clip_rounded(10.0)
                        .transition(rune::Transition::opacity())
                        .label(title.clone())
                }
                _ => rune_kit::Skeleton::new()
                    .width(inner)
                    .height(inner * 0.6)
                    .build(kit),
            };
            let url = page_url.clone();
            card.child(header(pal, title, Some("Wikipedia".into())))
                .child(frame)
                .child(
                    crate::ui::theme::button(
                        pal,
                        format!("{key}-source"),
                        "Open source page",
                        crate::ui::theme::Kind::Ghost,
                    )
                    .on_press(move |app: &mut App, tx: &mut rune::Tx| {
                        app.card_action(GenUiAction::OpenUrl(url.clone()), tx)
                    }),
                )
        }
        UiBlock::Sources { query, items } => {
            let mut card = card.child(header(pal, query, Some(format!("{} sources", items.len()))));
            for (index, source) in items.iter().enumerate() {
                let line = col()
                    .key(format!("{key}-src{index}"))
                    .role("link")
                    .label(source.title.clone())
                    .focusable(true)
                    .w_full()
                    .padding(8.0)
                    .gap(2.0)
                    .radius(8.0)
                    .hover(pal.raised)
                    .child(label(source.title.clone(), 12.5, pal.text).truncate())
                    .child(label(source.domain.clone(), 11.0, pal.accent))
                    .child(
                        label(source.snippet.clone(), 11.5, pal.muted)
                            .w_full()
                            .truncate(),
                    );
                card = card.child(act(line, GenUiAction::OpenUrl(source.url.clone())));
            }
            card
        }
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
        UiBlock::Insight {
            title,
            body,
            metrics: items,
            series_name,
            points,
            follow_up,
        } => {
            let mut card = card.child(header(pal, title, None));
            if let Some(body) = body {
                card = card.child(label(body.clone(), 12.5, pal.secondary).w_full().wrap());
            }
            if !items.is_empty() {
                card = card.child(metrics(pal, items, width));
            }
            if !points.is_empty() {
                card = card
                    .child(label(series_name.clone(), 11.0, pal.muted))
                    .child(chart(
                        kit,
                        key,
                        series_name,
                        "",
                        points.iter().map(|b| (b.label.clone(), b.value as f32)),
                    ));
            }
            if let Some(prompt) = follow_up {
                card = card.child(act(
                    button(
                        pal,
                        format!("{key}-follow"),
                        prompt.clone(),
                        Kind::Secondary,
                    )
                    .max_w(width - 30.0),
                    GenUiAction::SendPrompt(prompt.clone()),
                ));
            }
            card
        }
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
                    .child(label(value, 12.0, color).w_full().wrap())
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
            let mut table = col()
                .key(format!("{key}-grid"))
                .w_full()
                .scroll_x()
                .child(head);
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
                .child(table)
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
                    .child(label(step.title.clone(), 12.5, pal.text).w_full().wrap());
                if !step.detail.is_empty() {
                    text = text.child(label(step.detail.clone(), 11.5, pal.muted).w_full().wrap());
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
            let outline = steps
                .iter()
                .map(|s| s.title.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            card.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(act(
                        button(pal, format!("{key}-keep"), "Save plan", Kind::Secondary),
                        GenUiAction::SaveMemory(format!("{title}: {outline}")),
                    ))
                    .child(act(
                        button(pal, format!("{key}-refine"), "Refine", Kind::Ghost),
                        GenUiAction::SendPrompt(format!(
                            "Refine and expand this plan ({title}): {outline}"
                        )),
                    )),
            )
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
                            el().w_full().h(5.0).radius(2.5).fill(pal.raised).child(
                                el().h(5.0)
                                    .w(track * percent / 100.0)
                                    .radius(2.5)
                                    .fill(pal.accent),
                            ),
                        ),
                );
            }
            card
        }
        UiBlock::Tabs { id, title, tabs } => {
            let active = app
                .picks
                .get(id)
                .copied()
                .unwrap_or(0)
                .min(tabs.len().saturating_sub(1));
            let mut bar = row().w_full().gap(6.0).flex_wrap();
            for (index, tab) in tabs.iter().enumerate() {
                bar = bar.child(act(
                    pill(
                        pal,
                        format!("{key}-tab{index}"),
                        tab.label.clone(),
                        index == active,
                    ),
                    GenUiAction::SelectTab(id.clone(), index),
                ));
            }
            let mut card = card.child(header(pal, title, None)).child(bar);
            if let Some(tab) = tabs.get(active) {
                card = card.child(label(tab.body.clone(), 12.5, pal.secondary).w_full().wrap());
                card = card.children(tab.bullets.iter().map(|b| bullet(pal, b.clone())));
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
                        .wrap(),
                    );
                card = card.child(act(line, GenUiAction::ToggleCheck(item.id.clone())));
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
                let long = value.chars().count() > 34;
                let name_el = label(name.clone(), 12.0, pal.muted);
                let value_el = label(value.clone(), 12.0, color).wrap();
                let line = if long {
                    col().gap(2.0).child(name_el).child(value_el.w_full())
                } else {
                    row()
                        .gap(10.0)
                        .child(name_el.grow(1.0))
                        .child(value_el.shrink())
                };
                let line = line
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
                card = card.child(label(subtitle.clone(), 12.5, pal.secondary).w_full().wrap());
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
                                .wrap(),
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
        UiBlock::Choice {
            id: _,
            label: question,
            options,
        } => {
            let mut card = card.child(header(pal, question, None));
            for (index, option) in options.iter().enumerate() {
                let mut line = col()
                    .key(format!("{key}-opt{index}"))
                    .role("button")
                    .label(option.label.clone())
                    .focusable(true)
                    .w_full()
                    .padding(10.0)
                    .gap(2.0)
                    .radius(10.0)
                    .border(1.0, pal.border)
                    .hover(pal.raised)
                    .child(label(option.label.clone(), 12.5, pal.text).w_full().wrap());
                if let Some(description) = &option.description {
                    line = line.child(label(description.clone(), 11.5, pal.muted).w_full().wrap());
                }
                card = card.child(act(line, GenUiAction::SendPrompt(option.label.clone())));
            }
            card
        }
        UiBlock::Suggestions { items } => {
            let mut wrap = row().key(key).w_full().gap(6.0).flex_wrap().shrink();
            for (index, item) in items.iter().enumerate() {
                wrap = wrap.child(act(
                    pill(pal, format!("{key}-sug{index}"), item.label.clone(), false),
                    GenUiAction::SendPrompt(item.prompt.clone()),
                ));
            }
            wrap
        }
        UiBlock::Code { language, code } => {
            let fence = if code.contains("```") { "````" } else { "```" };
            col()
                .key(key)
                .w_full()
                .shrink()
                .child(Markdown::new(format!("{fence}{language}\n{code}\n{fence}")).build(kit))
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
                card = card.child(label(extra.clone(), 12.0, pal.secondary).w_full().wrap());
            }
            card.child(act(
                button(pal, format!("{key}-keep"), "Remember this", Kind::Ghost),
                GenUiAction::SaveMemory(format!("Event: {title} ({when})")),
            ))
        }
        UiBlock::Comparison { title, columns } => {
            let mut card = card.child(header(
                pal,
                title,
                Some(format!("{} options", columns.len())),
            ));
            let side_by_side = width >= 560.0 && columns.len() <= 3;
            let mut wrap = if side_by_side { row() } else { col() };
            wrap = wrap.w_full().gap(8.0);
            for (index, column) in columns.iter().enumerate() {
                let mut part = col()
                    .padding(10.0)
                    .gap(6.0)
                    .radius(10.0)
                    .border(1.0, if index == 0 { pal.accent } else { pal.border })
                    .child(header(pal, &column.title, column.badge.clone()))
                    .children(column.points.iter().map(|p| bullet(pal, p.clone())));
                part = if side_by_side {
                    part.grow(1.0).min_w(0.0)
                } else {
                    part.w_full()
                };
                wrap = wrap.child(part);
            }
            card = card.child(wrap);
            card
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
        NativeAction::TriggerReminder { title, body } => {
            GenUiAction::TriggerReminder { title, body }
        }
        NativeAction::OpenUrl(url) => GenUiAction::OpenUrl(url),
        NativeAction::ShareText(text) => GenUiAction::ShareText(text),
    }
}
