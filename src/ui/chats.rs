use rune::{El, Tx, col, icon, row};
use rune_kit::{Kit, MenuItem, SwipeAction, SwipeRow, context_menu};

use super::motion::chevron;
use super::theme::{Kind, Pal, button, find, finder, icon_button, label};
use super::{App, MOBILE, Sheet, Tab, icons};
use crate::meaning;
use crate::state::ChatSession;

mod options;
mod undo;

pub use options::{Naming, view as options};
pub use undo::{Gone, button_back, delete_chat};

const FIND_FROM: usize = 5;

#[derive(Clone, PartialEq)]
enum Head {
    Pinned,
    Project(String),
    Time(&'static str),
}

struct Line {
    id: String,
    title: String,
    detail: String,
    pinned: bool,
    parted: bool,
}

fn age(session: &ChatSession, today: chrono::NaiveDate) -> (i64, String) {
    let Some(at) = chrono::DateTime::from_timestamp(session.updated_at, 0) else {
        return (0, String::new());
    };
    let at = at.with_timezone(&chrono::Local);
    let days = (today - at.date_naive()).num_days();
    (days, at.format(if days <= 0 { "%H:%M" } else { "%e %b" }).to_string().trim().to_string())
}

fn sections(app: &App, needle: &str) -> Vec<(Head, Vec<Line>)> {
    let close = if needle.is_empty() { Vec::new() } else { app.recall.found(&app.history_search.text) };
    let state = app.state.read();
    let today = chrono::Local::now().date_naive();
    let folders = state.folders();
    let mut all: Vec<(Head, Vec<Line>)> = vec![(Head::Pinned, Vec::new())];
    all.extend(folders.into_iter().map(|folder| (Head::Project(folder), Vec::new())));
    all.extend(["Today", "Yesterday", "This week", "Earlier"].map(|time| (Head::Time(time), Vec::new())));
    let holds = |text: &str| text.to_lowercase().contains(needle);
    for session in &state.sessions {
        let found = needle.is_empty() || holds(&session.title) || session.messages.iter().any(|m| holds(&m.body));
        let near = close.iter().find(|one| one.chat == session.id);
        if !found && near.is_none() {
            continue;
        }
        let (days, when) = age(session, today);
        let head = match (&session.folder, session.pinned, days) {
            (_, true, _) => Head::Pinned,
            (Some(folder), ..) => Head::Project(folder.clone()),
            (.., ..=0) => Head::Time("Today"),
            (.., 1) => Head::Time("Yesterday"),
            (.., 2..=6) => Head::Time("This week"),
            _ => Head::Time("Earlier"),
        };
        let place = session.folder.as_ref().filter(|_| session.pinned);
        let detail = [Some(&when), place, session.model_name.as_ref()].into_iter().flatten().cloned().collect::<Vec<_>>();
        let line = Line {
            id: session.id.clone(),
            title: session.title.clone(),
            detail: near.map_or_else(|| detail.join(", "), |one| meaning::line(&one.text)),
            pinned: session.pinned,
            parted: session.parted.is_some(),
        };
        if let Some((_, lines)) = all.iter_mut().find(|(known, _)| *known == head) {
            lines.push(line);
        }
    }
    all.retain(|(head, lines)| !lines.is_empty() || needle.is_empty() && matches!(head, Head::Project(_)));
    all
}

pub fn latest(app: &App, count: usize) -> Vec<(String, String, String)> {
    let state = app.state.read();
    let today = chrono::Local::now().date_naive();
    let others = state.sessions.iter().filter(|session| session.id != app.chat.session_id);
    others.take(count).map(|session| (session.id.clone(), session.title.clone(), age(session, today).1)).collect()
}

fn project_head(app: &App, pal: &Pal, name: &str, count: usize, size: f32) -> El {
    let open = !app.folded.contains(name);
    let (fold, more, menu) = (name.to_string(), name.to_string(), name.to_string());
    row()
        .key(format!("folder-{name}"))
        .hover_group()
        .w_full()
        .h(if MOBILE { 44.0 } else { 32.0 })
        .pl(6.0)
        .gap(8.0)
        .radius(12.0)
        .center_y()
        .shrink()
        .hover(pal.raised)
        .on_secondary_press(move |app: &mut App, _, _| app.open_project(&menu))
        .child(
            row()
                .key(format!("fold-{name}"))
                .role("button")
                .label(format!("{name}, {count}"))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .gap(8.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    if !app.folded.remove(&fold) {
                        app.folded.insert(fold.clone());
                    }
                    app.tap(tx);
                })
                .child(icon(&icons::FOLDER, size + 2.0).color(pal.secondary).shrink())
                .child(label(name, size, pal.secondary).truncate().min_w(0.0))
                .child(label(count.to_string(), size - 1.0, pal.muted).shrink())
                .child(chevron(pal, name, open)),
        )
        .child(
            icon_button(pal, format!("folder-more-{name}"), &icons::MORE, "Open project")
                .size(28.0, 28.0)
                .radius(14.0)
                .group_opacity(if MOBILE { 1.0 } else { 0.0 }, 1.0)
                .on_press(move |app: &mut App| app.open_project(&more)),
        )
}

pub fn sidebar(app: &App, pal: &Pal) -> El {
    let mut list = col().key("recent").w_full().gap(1.0).scroll(rune::ScrollSpec::default());
    let sections = sections(app, "");
    let sorted = sections.iter().any(|(head, _)| !matches!(head, Head::Time(_)));
    let mut timed = false;
    for (head, lines) in sections {
        let inside = matches!(head, Head::Project(_));
        let shown = match &head {
            Head::Pinned => {
                list = list.child(small(pal, "Pinned"));
                true
            }
            Head::Project(name) => {
                list = list.child(project_head(app, pal, name, lines.len(), 12.5));
                !app.folded.contains(name)
            }
            Head::Time(_) => {
                if sorted && !timed {
                    list = list.child(small(pal, "Recent"));
                }
                timed = true;
                true
            }
        };
        if shown {
            list = list.children(lines.iter().map(|line| slim(app, pal, line, inside)));
        }
    }
    list
}

fn small(pal: &Pal, name: &str) -> El {
    row().w_full().h(28.0).pl(14.0).pt(6.0).center_y().shrink().child(label(name, 11.5, pal.muted))
}

fn slim(app: &App, pal: &Pal, chat: &Line, inside: bool) -> El {
    let on = app.tab == Tab::Chat && app.chat.session_id == chat.id;
    let (open, more, menu) = (chat.id.clone(), chat.id.clone(), chat.id.clone());
    row()
        .key(format!("recent-{}", chat.id))
        .hover_group()
        .w_full()
        .h(32.0)
        .pr(2.0)
        .radius(12.0)
        .center_y()
        .shrink()
        .fill(if on { pal.raised } else { rune::Color::TRANSPARENT })
        .hover(pal.raised)
        .on_secondary_press(move |app: &mut App, p, _| app.chat_menu = Some((menu.clone(), p.x, p.y)))
        .child(
            row()
                .key(format!("recent-open-{}", chat.id))
                .role("button")
                .label(chat.title.clone())
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .pl(if inside { 30.0 } else { 14.0 })
                .gap(6.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open, tx))
                .children(chat.parted.then(|| icon(&icons::BRANCH, 13.0).color(pal.muted).shrink()))
                .child(
                    label(chat.title.clone(), 12.5, if on { pal.text } else { pal.muted })
                        .truncate()
                        .min_w(0.0),
                ),
        )
        .child(
            icon_button(pal, format!("recent-more-{}", chat.id), &icons::MORE, "Chat options")
                .size(28.0, 28.0)
                .radius(10.0)
                .group_opacity(if on { 1.0 } else { 0.0 }, 1.0)
                .on_press(move |app: &mut App| app.open_options(&more)),
        )
}

fn tile(app: &App, pal: &Pal, kit: &Kit, chat: &Line) -> El {
    let (open, more) = (chat.id.clone(), chat.id.clone());
    let (pin, drop, pinned) = (chat.id.clone(), chat.id.clone(), chat.pinned);
    let current = chat.id == app.chat.session_id;
    let line = row()
        .key(format!("session-{}", chat.id))
        .w_full()
        .min_h(56.0)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .fill(if current { pal.accent_soft } else { pal.card })
        .child(
            col()
                .key(format!("open-{}", chat.id))
                .role("button")
                .label(chat.title.clone())
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .px(14.0)
                .py(10.0)
                .gap(3.0)
                .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open, tx))
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .children(chat.parted.then(|| icon(&icons::BRANCH, 14.0).color(pal.muted).shrink()))
                        .child(label(chat.title.clone(), 14.0, if current { pal.accent } else { pal.text }).truncate().min_w(0.0)),
                )
                .child(label(chat.detail.clone(), 11.5, pal.muted).w_full().truncate()),
        )
        .child(
            icon_button(pal, format!("more-{}", chat.id), &icons::MORE, "Chat options")
                .on_press(move |app: &mut App| app.open_options(&more)),
        );
    let swipe = SwipeRow::new(format!("swipe-{}", chat.id), chat.id.clone(), &app.history_swipe, line)
        .leading(
            SwipeAction::new("pin", if pinned { "Unpin" } else { "Pin" })
                .icon(&icons::PIN)
                .on_trigger_tx(move |app: &mut App, tx: &mut Tx| app.pin_chat(&pin, !pinned, tx)),
        )
        .trailing(
            SwipeAction::new("delete", "Delete")
                .icon(&icons::TRASH)
                .danger()
                .on_trigger_tx(move |app: &mut App, tx: &mut Tx| delete_chat(app, &drop, tx)),
        )
        .bind(|app: &mut App| &mut app.history_swipe)
        .surface_fill(pal.card)
        .build(kit);
    col().w_full().shrink().radius(16.0).clip_rounded(16.0).child(swipe)
}

pub fn history(app: &App, pal: &Pal, kit: &Kit) -> El {
    let mut list = col().w_full().gap(6.0).child(
        button(pal, "history-new", "New chat", Kind::Primary)
            .w_full()
            .h(44.0)
            .radius(22.0)
            .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
    );
    let wide = |one: El| one.grow(1.0).min_w(0.0).h(44.0).radius(22.0);
    let pages = (crate::pagelib::count() > 0).then(|| {
        wide(button(pal, "history-pages", "Saved pages", Kind::Secondary))
            .on_press(|app: &mut App| app.sheet = Some(Sheet::Pages))
    });
    let project = wide(button(pal, "history-project", "New project", Kind::Secondary))
        .on_press(|app: &mut App, tx: &mut Tx| app.new_project(tx));
    list = list.child(row().w_full().gap(6.0).child(project).children(pages));
    let (count, projects) = {
        let state = app.state.read();
        (state.sessions.len(), state.projects.len())
    };
    if count + projects == 0 {
        return list.child(
            col()
                .w_full()
                .items_center()
                .py(28.0)
                .gap(8.0)
                .child(icon(&icons::HISTORY, 24.0).color(pal.muted))
                .child(label("Your chats will appear here.", 13.0, pal.muted)),
        );
    }
    if count > FIND_FROM {
        list = list.child(find(
            pal,
            &app.history_search,
            finder(&app.history_search, "Find a chat")
                .on_edit(|app: &mut App| &mut app.history_search)
                .build(kit),
        ));
    }
    let needle = app.history_search.text.trim().to_lowercase();
    let sections = sections(app, &needle);
    if sections.is_empty() {
        return list
            .child(label("No chat matches.", 13.0, pal.muted).px(6.0).py(14.0))
            .children(super::recall::offer(app, pal));
    }
    for (head, lines) in sections {
        let shown = match &head {
            Head::Project(name) => {
                list = list.child(project_head(app, pal, name, lines.len(), 13.5));
                !app.folded.contains(name) || !needle.is_empty()
            }
            Head::Pinned => {
                list = list.child(label("Pinned", 12.0, pal.muted).px(6.0).pt(10.0));
                true
            }
            Head::Time(time) => {
                list = list.child(label(*time, 12.0, pal.muted).px(6.0).pt(10.0));
                true
            }
        };
        if shown {
            list = list.children(lines.iter().map(|line| tile(app, pal, kit, line)));
        }
    }
    list
}

pub fn session_menu(app: &App, kit: &Kit, shell: El, layer: &mut Vec<El>) -> El {
    let target = app.chat_menu.clone();
    let point = target.as_ref().map(|(_, x, y)| rune::PointerPress { x: *x, y: *y });
    let mut menu = context_menu("session-menu", shell, point).on_close(|app: &mut App| app.chat_menu = None);
    if let Some((id, _, _)) = target {
        let pinned = app.state.read().sessions.iter().any(|s| s.id == id && s.pinned);
        let item = |name: &str, glyph, run: fn(&mut App, &str, &mut Tx)| {
            let id = id.clone();
            MenuItem::new(name).icon(glyph).on_select_tx(move |app: &mut App, tx: &mut Tx| {
                app.chat_menu = None;
                run(app, &id, tx);
            })
        };
        let pin: fn(&mut App, &str, &mut Tx) =
            if pinned { |app, id, tx| app.pin_chat(id, false, tx) } else { |app, id, tx| app.pin_chat(id, true, tx) };
        menu = menu
            .item(item("Open", &icons::CHAT, |app, id, tx| app.open_session(id, tx)))
            .item(item(if pinned { "Unpin" } else { "Pin to the top" }, &icons::PIN, pin))
            .item(item("Rename or move", &icons::FOLDER, |app, id, _| app.open_options(id)))
            .item(item("Export as Markdown", &icons::SHARE, |app, id, tx| app.export_chat(id, tx)))
            .item(item("Delete chat", &icons::TRASH, delete_chat).danger(true));
    }
    menu.build(kit, layer).w_full().h_full()
}
