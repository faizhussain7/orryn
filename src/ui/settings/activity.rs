use chrono::{DateTime, Local};
use rune::{El, Tx, col, icon, row};

use super::super::theme::{Kind, Pal, button, label, strong};
use super::super::{App, icons};
use super::rows::card;
use crate::agent::{StepKind, StepStatus};
use crate::genui::{GenUiAction, UiBlock};
use crate::state::ChatSession;

const MOST: usize = 25;

fn day(at: i64) -> String {
    let Some(at) = DateTime::from_timestamp(at, 0).map(|at| at.with_timezone(&Local)) else {
        return String::new();
    };
    match (Local::now().date_naive() - at.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => at.format("%A").to_string(),
        _ => at.format("%-d %B").to_string(),
    }
}

fn line(pal: &Pal, glyph: &'static rune::Icon, title: String, hint: String, act: Option<El>) -> El {
    row()
        .w_full()
        .min_h(48.0)
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(icon(glyph, 16.0).color(pal.muted).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 13.5, pal.text).w_full().wrap().max_lines(2))
                .children((!hint.is_empty()).then(|| label(hint, 12.0, pal.muted).w_full().truncate())),
        )
        .children(act.map(|act| act.shrink()))
}

fn done(app: &App, pal: &Pal, session: &ChatSession) -> Vec<El> {
    let mut lines = Vec::new();
    for message in session.messages.iter().filter(|message| !message.user).rev() {
        for (at, block) in message.blocks.iter().enumerate() {
            let UiBlock::Saved { path, written, before } = block else {
                continue;
            };
            let undone = app.checked.contains(&format!("undone {path} {written}"));
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let title = match (undone, before) {
                (true, _) => format!("Undone: {name}"),
                (false, Some(_)) => format!("Changed {name}"),
                (false, None) => format!("Saved {name}"),
            };
            let action = GenUiAction::Undo { path: path.clone(), written: written.clone(), before: before.clone() };
            let act = (!undone).then(|| {
                button(pal, format!("activity-undo-{}-{}-{at}", session.id, message.id), "Undo", Kind::Secondary)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.card_action(action.clone(), tx))
            });
            lines.push(line(pal, &icons::FILE, title, format!("{} · {folder}", message.time), act));
        }
        for step in message.steps.iter().rev() {
            if step.status == StepStatus::Running || !matches!(step.kind, StepKind::Tool | StepKind::Web) {
                continue;
            }
            let glyph = if step.kind == StepKind::Web { &icons::WEB } else { &icons::TOOL };
            let detail = step.detail.as_deref().unwrap_or_default().lines().next().unwrap_or_default();
            let hint = if detail.is_empty() { message.time.clone() } else { format!("{} · {detail}", message.time) };
            lines.push(line(pal, glyph, step.label.clone(), hint, None));
        }
    }
    lines
}

pub fn today(app: &App) -> usize {
    let now = Local::now().date_naive();
    app.state
        .read()
        .sessions
        .iter()
        .filter(|session| {
            DateTime::from_timestamp(session.updated_at, 0)
                .is_some_and(|at| at.with_timezone(&Local).date_naive() == now)
        })
        .flat_map(|session| &session.messages)
        .flat_map(|message| &message.steps)
        .filter(|step| step.status != StepStatus::Running && matches!(step.kind, StepKind::Tool | StepKind::Web))
        .count()
}

pub fn page(app: &App, pal: &Pal) -> Vec<El> {
    let state = app.state.read();
    let mut parts = Vec::new();
    for session in &state.sessions {
        if parts.len() >= MOST {
            break;
        }
        let lines = done(app, pal, session);
        if lines.is_empty() {
            continue;
        }
        let open = session.id.clone();
        parts.push(
            col()
                .w_full()
                .shrink()
                .gap(8.0)
                .child(
                    row()
                        .key(format!("activity-{}", session.id))
                        .role("button")
                        .label(format!("Open {}", session.title))
                        .focusable(true)
                        .w_full()
                        .px(4.0)
                        .gap(12.0)
                        .center_y()
                        .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open, tx))
                        .child(strong(session.title.clone(), 13.5, pal.secondary).truncate().grow(1.0).min_w(0.0))
                        .child(label(day(session.updated_at), 12.5, pal.muted).shrink()),
                )
                .child(card(pal, lines)),
        );
    }
    if parts.is_empty() {
        parts.push(
            label(
                "Nothing yet. When Orryn uses a tool, opens an app or saves a file for you, it is listed here.",
                14.0,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        );
    }
    parts
}
