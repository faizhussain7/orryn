use rune::{El, Icon, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::bits::{SPACE, fold_now, switched};
use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, divider, entry, field, find, finder, label, pill, strong};
use super::super::{App, MOBILE, Sheet, icons, open_drawer};
use super::undo::delete_chat;
use crate::state::{ChatSession, Reach};

const SHARE: f32 = 0.66;
const TILE: f32 = 70.0;
const GAP: f32 = 8.0;
const FOUND: usize = 30;
const BEFORE: usize = 24;
const AROUND: usize = 90;

#[derive(Clone, Copy, Default, PartialEq)]
enum Part {
    #[default]
    None,
    Name,
    Project,
    Find,
}

#[derive(Default)]
pub struct Naming {
    title: TextEdit,
    folder: TextEdit,
    finding: TextEdit,
    open: Part,
    adding: bool,
}

struct Hit {
    id: u64,
    who: &'static str,
    words: String,
}

fn around(text: &str, needle: &str) -> Option<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let letters: Vec<char> = flat.chars().collect();
    let low: Vec<char> = letters.iter().map(|letter| letter.to_lowercase().next().unwrap_or(*letter)).collect();
    let wanted: Vec<char> = needle.chars().collect();
    let at = low.windows(wanted.len().max(1)).position(|part| part == wanted)?;
    let start = at.saturating_sub(BEFORE);
    let end = (start + AROUND).min(letters.len());
    let middle: String = letters[start..end].iter().collect();
    Some(format!("{}{}{}", if start > 0 { "…" } else { "" }, middle.trim(), if end < letters.len() { "…" } else { "" }))
}

fn hits(session: &ChatSession, typed: &str) -> Vec<Hit> {
    let needle = typed.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let found = session.messages.iter().rev().filter_map(|message| {
        let words = around(crate::reasoning::answer(&message.body), &needle)?;
        Some(Hit { id: message.id, who: if message.user { "You" } else { "Orryn" }, words })
    });
    found.take(FOUND).collect()
}

fn save_name(app: &mut App, tx: &mut Tx) {
    let name = app.naming.title.text.clone();
    let Some(Sheet::Chat(id)) = &app.sheet else {
        return;
    };
    app.state.write().rename_session(id, &name);
    app.naming.open = Part::None;
    tx.blur();
    app.tap(tx);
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

fn turn(app: &mut App, part: Part, tx: &mut Tx) {
    app.naming.open = if app.naming.open == part { Part::None } else { part };
    match app.naming.open {
        Part::Name => tx.focus("naming-title", true),
        Part::Find => tx.focus("naming-find", false),
        _ => tx.blur(),
    }
    app.tap(tx);
}

fn tile(pal: &Pal, name: &str, glyph: &'static Icon, width: f32, on: bool) -> El {
    let ink = if on { pal.accent } else { pal.secondary };
    col()
        .key(format!("chat-{name}"))
        .role("button")
        .label(name)
        .a11y_selected(on)
        .focusable(true)
        .size(width, TILE)
        .radius(16.0)
        .gap(7.0)
        .center()
        .fill(if on { pal.accent_soft } else { pal.raised })
        .hover_brightness(1.1)
        .press_scale(0.96)
        .child(icon(glyph, 19.0).color(ink))
        .child(label(name, 13.0, ink))
}

fn named(pal: &Pal, kit: &Kit, edit: &TextEdit) -> El {
    let input = entry(edit, "Chat name").on_edit(|app: &mut App| &mut app.naming.title).on_submit(save_name).build(kit).key("naming-title");
    row()
        .w_full()
        .gap(GAP)
        .pb(SPACE)
        .center_y()
        .child(field(pal, edit, input).grow(1.0).min_w(0.0))
        .child(button(pal, "save-name", "Save", Kind::Primary).on_press(save_name))
}

fn places(app: &App, pal: &Pal, kit: &Kit, id: &str, folder: Option<&str>) -> El {
    let folders = app.state.read().folders();
    let mut all = row().w_full().gap(GAP).flex_wrap();
    for place in [None].into_iter().chain(folders.into_iter().map(Some)) {
        let (chat, on) = (id.to_string(), place.as_deref() == folder);
        let name = place.clone().unwrap_or_else(|| "No project".into());
        all = all.child(pill(pal, format!("place-{name}"), name, on).on_press(move |app: &mut App, tx: &mut Tx| {
            app.state.write().file_session(&chat, place.as_deref());
            app.tap(tx);
        }));
    }
    if !app.naming.adding {
        all = all.child(pill(pal, "place-new", "New project", false).border(1.0, pal.border_strong).on_press(|app: &mut App, tx: &mut Tx| {
            app.naming.adding = true;
            tx.focus("naming-folder", false);
        }));
    }
    let adding = app.naming.adding.then(|| {
        let input = entry(&app.naming.folder, "Project name").on_edit(|app: &mut App| &mut app.naming.folder).on_submit(save_folder).build(kit).key("naming-folder");
        row()
            .key("adding-folder")
            .w_full()
            .gap(GAP)
            .center_y()
            .transition(unfold())
            .child(field(pal, &app.naming.folder, input).grow(1.0).min_w(0.0))
            .child(button(pal, "add-folder", "Add", Kind::Primary).on_press(save_folder))
    });
    col().w_full().gap(GAP).pb(SPACE).child(all).children(adding)
}

fn finding(pal: &Pal, kit: &Kit, edit: &TextEdit, session: &ChatSession) -> El {
    let input = finder(edit, "Words in this chat").on_edit(|app: &mut App| &mut app.naming.finding).build(kit).key("naming-find");
    let found = hits(session, &edit.text);
    let nothing = (found.is_empty() && !edit.text.trim().is_empty()).then(|| label("These words are not in this chat", 14.0, pal.muted).w_full().wrap());
    let lines = found.into_iter().map(|hit| {
        let (chat, id) = (session.id.clone(), hit.id);
        col()
            .key(format!("hit-{id}"))
            .role("button")
            .label(format!("{}: {}", hit.who, hit.words))
            .focusable(true)
            .w_full()
            .px(12.0)
            .py(9.0)
            .gap(2.0)
            .radius(12.0)
            .hover(pal.raised)
            .press_fill(pal.raised)
            .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_message(&chat, id, tx))
            .child(label(hit.who, 12.5, pal.muted))
            .child(label(hit.words, 14.0, pal.text).w_full().wrap_anywhere())
    });
    col().w_full().gap(GAP).pb(SPACE).transition(unfold()).child(find(pal, edit, input)).children(nothing).child(col().w_full().children(lines))
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, id: &str, width: f32) -> El {
    let Some(session) = app.state.read().sessions.iter().find(|one| one.id == id).cloned() else {
        return label("This chat was deleted.", 14.5, pal.muted);
    };
    let wide = ((width - 3.0 * GAP) / 4.0).floor();
    let open = app.naming.open;
    let act = |name: &str, glyph, on, run: fn(&mut App, &str, &mut Tx)| {
        let id = id.to_string();
        tile(pal, name, glyph, wide, on).on_press(move |app: &mut App, tx: &mut Tx| run(app, &id, tx))
    };
    let pin: fn(&mut App, &str, &mut Tx) = if session.pinned { |app, id, tx| app.pin_chat(id, false, tx) } else { |app, id, tx| app.pin_chat(id, true, tx) };
    let tiles = row()
        .w_full()
        .gap(GAP)
        .child(act(if session.pinned { "Unpin" } else { "Pin" }, &icons::PIN, session.pinned, pin))
        .child(act(if MOBILE { "Share" } else { "Copy" }, if MOBILE { &icons::SHARE } else { &icons::COPY }, false, |app, id, tx| app.share_chat(id, tx)))
        .child(act("Export", &icons::FILE, false, |app, id, tx| {
            app.sheet = None;
            app.export_chat(id, tx);
        }))
        .child(act("Find", &icons::SEARCH, open == Part::Find, |app, _, tx| turn(app, Part::Find, tx)));
    let head = |part: Part, name: &str, now: &str| {
        fold_now(pal, format!("chat-part-{name}"), name, now, (width * 0.6).floor(), open == part).on_press(move |app: &mut App, tx: &mut Tx| turn(app, part, tx))
    };
    let reaches = Reach::ALL.map(|reach| {
        let (chat, on) = (id.to_string(), !session.off.contains(&reach));
        switched(kit, pal, &format!("reach-{}", reach.title()), reach.title(), on, move |app: &mut App, tx: &mut Tx| {
            app.state.write().let_reach(&chat, reach, !on);
            app.tap(tx);
        })
    });
    let chat = id.to_string();
    let delete = row()
        .key("chat-delete")
        .role("button")
        .label("Delete chat")
        .focusable(true)
        .w_full()
        .min_h(48.0)
        .gap(SPACE)
        .center_y()
        .press_scale(0.985)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.sheet = None;
            delete_chat(app, &chat, tx);
        })
        .child(icon(&icons::TRASH, 18.0).color(pal.danger))
        .child(label("Delete chat", 14.5, pal.danger));
    col()
        .w_full()
        .gap(14.0)
        .child(tiles)
        .children((open == Part::Find).then(|| finding(pal, kit, &app.naming.finding, &session)))
        .child(
            col()
                .w_full()
                .child(head(Part::Name, "Name", &session.title))
                .children((open == Part::Name).then(|| named(pal, kit, &app.naming.title).transition(unfold())))
                .child(head(Part::Project, "Project", session.folder.as_deref().unwrap_or("None")))
                .children((open == Part::Project).then(|| places(app, pal, kit, id, session.folder.as_deref()).transition(unfold())))
                .child(divider(pal)),
        )
        .child(
            col()
                .w_full()
                .child(strong("This chat may use", 13.0, pal.muted).pb(2.0))
                .children(reaches)
                .child(divider(pal)),
        )
        .child(delete)
}

impl App {
    pub fn open_options(&mut self, id: &str) {
        let title = self.state.read().sessions.iter().find(|s| s.id == id).map(|s| s.title.clone());
        self.naming = Naming { title: TextEdit::new(title.unwrap_or_default()), ..Naming::default() };
        self.sheet = Some(Sheet::Chat(id.to_string()));
        self.drawer = open_drawer(SHARE);
    }

    pub(super) fn pin_chat(&mut self, id: &str, pinned: bool, tx: &mut Tx) {
        self.state.write().pin_session(id, pinned);
        self.say(if pinned { "Pinned to the top" } else { "Unpinned" }, tx);
    }

    fn share_chat(&mut self, id: &str, tx: &mut Tx) {
        self.chat.persist(&self.state);
        let text = self.state.read().sessions.iter().find(|s| s.id == id).map(|session| crate::chat::transcript(session.messages.iter().map(|m| (m.user, m.body.as_str()))));
        if let Some(text) = text {
            self.sheet = None;
            self.card_action(crate::genui::GenUiAction::ShareText(text), tx);
        }
    }

    fn go_to_message(&mut self, chat: &str, id: u64, tx: &mut Tx) {
        if self.chat.session_id != chat {
            self.open_session(chat, tx);
        }
        self.sheet = None;
        self.go(super::super::Tab::Chat, tx);
        tx.blur();
        tx.scroll_into_view(format!("msg-{chat}-{id}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SavedMessage;

    #[test]
    fn words_in_a_chat_are_found_with_what_is_around_them() {
        let said = |id, user, body: &str| SavedMessage { id, user, body: body.into(), ..SavedMessage::default() };
        let long = format!("{} The train to Köln leaves at nine. {}", "before ".repeat(20), "after ".repeat(40));
        let session = ChatSession { messages: vec![said(1, true, "Plan the trip"), said(2, false, &long), said(3, true, "KÖLN again")], ..ChatSession::default() };
        let found = hits(&session, "  köln ");
        assert_eq!(found.iter().map(|hit| (hit.id, hit.who)).collect::<Vec<_>>(), [(3, "You"), (2, "Orryn")]);
        assert!(found[1].words.starts_with('…') && found[1].words.ends_with('…') && found[1].words.contains("train to Köln"));
        assert!(hits(&session, " ").is_empty() && hits(&session, "Berlin").is_empty());
    }
}
