use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, MenuItem, SwipeAction, SwipeRow, context_menu};

use super::motion::{chevron, unfold};
use super::settings::rows::{card, leads, line, pressable};
use super::theme::{Kind, Pal, button, entry, field, find, finder, icon_button, label, pill};
use super::{App, MOBILE, Sheet, Tab, icons};
use crate::meaning;
use crate::state::ChatSession;

const FIND_FROM: usize = 5;

#[derive(Default)]
pub struct Naming {
    title: TextEdit,
    folder: TextEdit,
    adding: bool,
}

#[derive(Clone, PartialEq)]
enum Head {
    Pinned,
    Folder(String),
    Time(&'static str),
}

struct Line {
    id: String,
    title: String,
    detail: String,
    pinned: bool,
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
    all.extend(folders.into_iter().map(|folder| (Head::Folder(folder), Vec::new())));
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
            (Some(folder), ..) => Head::Folder(folder.clone()),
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
        };
        if let Some((_, lines)) = all.iter_mut().find(|(known, _)| *known == head) {
            lines.push(line);
        }
    }
    all.retain(|(_, lines)| !lines.is_empty());
    all
}

pub fn latest(app: &App, count: usize) -> Vec<(String, String, String)> {
    let state = app.state.read();
    let today = chrono::Local::now().date_naive();
    let others = state.sessions.iter().filter(|session| session.id != app.chat.session_id);
    others.take(count).map(|session| (session.id.clone(), session.title.clone(), age(session, today).1)).collect()
}

fn folder_head(app: &App, pal: &Pal, name: &str, count: usize, size: f32) -> El {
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
        .on_secondary_press(move |app: &mut App, _, _| app.open_folder(&menu))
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
            icon_button(pal, format!("folder-more-{name}"), &icons::MORE, "Folder options")
                .size(28.0, 28.0)
                .radius(14.0)
                .group_opacity(if MOBILE { 1.0 } else { 0.0 }, 1.0)
                .on_press(move |app: &mut App| app.open_folder(&more)),
        )
}

pub fn sidebar(app: &App, pal: &Pal) -> El {
    let mut list = col().key("recent").w_full().gap(1.0).scroll(rune::ScrollSpec::default());
    let sections = sections(app, "");
    let sorted = sections.iter().any(|(head, _)| !matches!(head, Head::Time(_)));
    let mut timed = false;
    for (head, lines) in sections {
        let inside = matches!(head, Head::Folder(_));
        let shown = match &head {
            Head::Pinned => {
                list = list.child(small(pal, "Pinned"));
                true
            }
            Head::Folder(name) => {
                list = list.child(folder_head(app, pal, name, lines.len(), 12.5));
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
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open, tx))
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
                    label(chat.title.clone(), 14.0, if current { pal.accent } else { pal.text })
                        .w_full()
                        .truncate(),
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
    if crate::pagelib::count() > 0 {
        list = list.child(
            button(pal, "history-pages", "Saved pages", Kind::Secondary)
                .w_full()
                .h(44.0)
                .radius(22.0)
                .on_press(|app: &mut App| app.sheet = Some(Sheet::Pages)),
        );
    }
    let count = app.state.read().sessions.len();
    if count == 0 {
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
            Head::Folder(name) => {
                list = list.child(folder_head(app, pal, name, lines.len(), 13.5));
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

pub fn delete_chat(app: &mut App, id: &str, tx: &mut Tx) {
    app.chat.delete_session(id, &app.state);
    app.learn_chats();
    app.say("Chat deleted", tx);
}

fn heading(pal: &Pal, name: &str) -> El {
    label(name, 12.5, pal.muted).px(4.0)
}

fn named(pal: &Pal, kit: &Kit, edit: &TextEdit, hint: &str, save: Option<El>, done: fn(&mut App, &mut Tx)) -> El {
    let input = entry(edit, hint)
        .on_edit(|app: &mut App| &mut app.naming.title)
        .on_submit(move |app: &mut App, tx| done(app, tx))
        .build(kit)
        .key("naming-title");
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(field(pal, edit, input).grow(1.0).min_w(0.0))
        .children(save)
}

fn save_name(app: &mut App, tx: &mut Tx) {
    let name = app.naming.title.text.clone();
    match app.sheet.take() {
        Some(Sheet::Chat(id)) => app.state.write().rename_session(&id, &name),
        Some(Sheet::Folder(from)) if !name.trim().is_empty() => app.state.write().change_folder(&from, Some(&name)),
        _ => return,
    }
    tx.blur();
    app.say("Renamed", tx);
}

fn save_folder(app: &mut App, tx: &mut Tx) {
    let folder = app.naming.folder.text.trim().to_string();
    let Some(Sheet::Chat(id)) = &app.sheet else {
        return;
    };
    if folder.is_empty() {
        return;
    }
    app.state.write().file_session(id, Some(&folder));
    app.naming.folder.clear();
    app.naming.adding = false;
    tx.blur();
    app.tap(tx);
}

pub fn options(app: &App, pal: &Pal, kit: &Kit, id: &str) -> El {
    let state = app.state.read();
    let folders = state.folders();
    let Some((title, pinned, folder)) =
        state.sessions.iter().find(|s| s.id == id).map(|s| (s.title.clone(), s.pinned, s.folder.clone()))
    else {
        return label("This chat was deleted.", 13.5, pal.muted);
    };
    drop(state);
    let changed = app.naming.title.text.trim() != title && !app.naming.title.text.trim().is_empty();
    let save = changed.then(|| {
        button(pal, "save-name", "Save", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| save_name(app, tx))
    });
    let mut places = row().w_full().gap(8.0).flex_wrap();
    let all = [None].into_iter().chain(folders.into_iter().map(Some));
    for place in all {
        let (chat, on) = (id.to_string(), place == folder);
        let name = place.clone().unwrap_or_else(|| "No folder".into());
        places = places.child(pill(pal, format!("place-{name}"), name, on).on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.state.write().file_session(&chat, place.as_deref());
                app.tap(tx);
            },
        ));
    }
    if !app.naming.adding {
        places = places.child(pill(pal, "place-new", "New folder", false).border(1.0, pal.border_strong).on_press(
            |app: &mut App, tx: &mut Tx| {
                app.naming.adding = true;
                tx.focus("naming-folder", false);
            },
        ));
    }
    let adding = app.naming.adding.then(|| {
        let input = entry(&app.naming.folder, "Folder name")
            .on_edit(|app: &mut App| &mut app.naming.folder)
            .on_submit(save_folder)
            .build(kit)
            .key("naming-folder");
        row()
            .key("adding-folder")
            .w_full()
            .gap(8.0)
            .center_y()
            .transition(unfold())
            .child(field(pal, &app.naming.folder, input).grow(1.0).min_w(0.0))
            .child(button(pal, "add-folder", "Add", Kind::Primary).on_press(save_folder))
    });
    let (pin, export, delete) = (id.to_string(), id.to_string(), id.to_string());
    let acts = card(
        pal,
        [
            pressable(
                pal,
                line(pal, if pinned { "Unpin" } else { "Pin to the top" }, "", icon(&icons::PIN, 17.0).color(pal.secondary)),
                "Pin",
            )
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.sheet = None;
                app.pin_chat(&pin, !pinned, tx);
            }),
            leads(pal, if MOBILE { "Copy as Markdown" } else { "Export as Markdown" }, "").on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.sheet = None;
                    app.export_chat(&export, tx);
                },
            ),
            pressable(
                pal,
                row()
                    .w_full()
                    .min_h(52.0)
                    .px(16.0)
                    .center_y()
                    .child(label("Delete chat", 14.0, pal.danger).grow(1.0))
                    .child(icon(&icons::TRASH, 17.0).color(pal.danger)),
                "Delete chat",
            )
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.sheet = None;
                delete_chat(app, &delete, tx);
            }),
        ],
    );
    col()
        .w_full()
        .gap(18.0)
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(heading(pal, "Name"))
                .child(named(pal, kit, &app.naming.title, "Chat name", save, save_name)),
        )
        .child(col().w_full().gap(8.0).child(heading(pal, "Folder")).child(places).children(adding))
        .child(acts)
}

pub fn folder(app: &App, pal: &Pal, kit: &Kit, name: &str) -> El {
    let changed = app.naming.title.text.trim() != name && !app.naming.title.text.trim().is_empty();
    let save = changed.then(|| {
        button(pal, "save-name", "Save", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| save_name(app, tx))
    });
    let gone = name.to_string();
    col()
        .w_full()
        .gap(18.0)
        .child(named(pal, kit, &app.naming.title, "Folder name", save, save_name))
        .child(card(
            pal,
            [leads(pal, "Remove this folder", "Its chats are kept").on_press(move |app: &mut App, tx: &mut Tx| {
                app.sheet = None;
                app.state.write().change_folder(&gone, None);
                app.say("Folder removed", tx);
            })],
        ))
}

impl App {
    pub fn open_options(&mut self, id: &str) {
        let title = self.state.read().sessions.iter().find(|s| s.id == id).map(|s| s.title.clone());
        self.naming = Naming { title: TextEdit::new(title.unwrap_or_default()), ..Naming::default() };
        self.sheet = Some(Sheet::Chat(id.to_string()));
    }

    pub fn open_folder(&mut self, name: &str) {
        self.naming = Naming { title: TextEdit::new(name), ..Naming::default() };
        self.sheet = Some(Sheet::Folder(name.to_string()));
    }

    fn pin_chat(&mut self, id: &str, pinned: bool, tx: &mut Tx) {
        self.state.write().pin_session(id, pinned);
        self.say(if pinned { "Pinned to the top" } else { "Unpinned" }, tx);
    }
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
