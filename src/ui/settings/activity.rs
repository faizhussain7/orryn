use chrono::{DateTime, Local};
use rune::{El, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::cards::changed::title;
use super::super::theme::{Kind, Pal, button, icon_button, label, strong};
use super::super::{App, icons};
use super::rows::{card, fold, group, switch};
use crate::agent::{StepKind, StepStatus};
use crate::files::What;
use crate::genui::GenUiAction;
use crate::state::{ChatSession, OrrynState};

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

fn done(pal: &Pal, session: &ChatSession) -> Vec<El> {
    let mut lines = Vec::new();
    for message in session.messages.iter().filter(|message| !message.user).rev() {
        for (at, block) in message.blocks.iter().enumerate() {
            let kept = block.undoes();
            let Some(first) = kept.iter().find(|one| one.what() != What::Folder).or(kept.first()) else {
                continue;
            };
            let undone = crate::files::undone(&kept);
            let folder = first.path.rsplit_once('/').map_or("", |(folder, _)| folder).to_string();
            let title = title(&kept);
            let title = if undone { format!("Undone: {title}") } else { title };
            let action = GenUiAction::Undo(kept);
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

fn learned(app: &App, pal: &Pal, kit: &Kit, state: &OrrynState) -> El {
    let mut rows = vec![switch(
        pal,
        kit,
        "Remember what works",
        "A task that went well is done the same way next time, in your apps and on websites. Only on this device",
        state.settings.learn_tasks,
        |s| s.learn_tasks = !s.learn_tasks,
    )];
    if !state.tasks.is_empty() {
        rows.push(fold(app, pal, "Learned tasks", state.tasks.len().to_string(), || {
            let tasks = state.tasks.iter().enumerate().map(|(at, task)| {
                let asked = task.asked.clone();
                let remove = icon_button(pal, format!("task-forget-{at}"), &icons::TRASH, "Forget this task")
                    .on_press(move |app: &mut App| app.state.write().forget_task(&asked));
                line(pal, &icons::TOOL, task.asked.clone(), task.outline(), Some(remove)).px(0.0)
            });
            let clear = button(pal, "tasks-forget", "Forget all", Kind::Secondary)
                .on_press(|app: &mut App| app.state.write().forget_tasks());
            col().w_full().children(tasks).child(row().w_full().pt(8.0).justify_end().child(clear))
        }));
    }
    if !state.ways.is_empty() {
        rows.push(fold(app, pal, "Ways on websites", state.ways.len().to_string(), || {
            let ways = state.ways.iter().enumerate().map(|(at, way)| {
                let gone = way.clone();
                let remove = icon_button(pal, format!("way-forget-{at}"), &icons::TRASH, "Forget this way")
                    .on_press(move |app: &mut App| app.state.write().forget_way(&gone));
                line(pal, &icons::WEB, format!("{}: {}", way.site, way.asked), way.outline(), Some(remove)).px(0.0)
            });
            let clear = button(pal, "ways-forget", "Forget all", Kind::Secondary)
                .on_press(|app: &mut App| app.state.write().forget_ways());
            col().w_full().children(ways).child(row().w_full().pt(8.0).justify_end().child(clear))
        }));
    }
    group(pal, "", "", rows)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let state = app.state.read();
    let mut parts = vec![learned(app, pal, kit, &state)];
    for session in &state.sessions {
        if parts.len() > MOST {
            break;
        }
        let lines = done(pal, session);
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
    if parts.len() == 1 {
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
