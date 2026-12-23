use rune::{El, Key, KeyEvent, Tx, col, row};
use rune_kit::{Kit, TextInput};

use super::theme::{Pal, label};
use super::settings::Page;
use super::{App, Sheet, Tab, downloaded};
use crate::models::ModelId;

const SHOWN: usize = 8;

#[derive(Clone)]
enum Command {
    NewChat,
    Talk,
    Translate,
    Go(Tab),
    Setting(Page),
    History,
    SavedPages,
    ToggleTheme,
    ToggleWeb,
    CopyChat,
    OpenChat(String),
    UseModel(ModelId),
}

struct Entry {
    title: String,
    group: &'static str,
    command: Command,
}

fn entries(app: &App) -> Vec<Entry> {
    let entry = |title: &str, group, command| Entry {
        title: title.to_string(),
        group,
        command,
    };
    let mut all = vec![
        entry("New chat", "Action", Command::NewChat),
        entry("Talk with Orryn", "Action", Command::Talk),
        entry("Live translation", "Action", Command::Translate),
        entry("Chat history", "Action", Command::History),
        entry("Saved pages", "Action", Command::SavedPages),
        entry("Copy this chat as Markdown", "Action", Command::CopyChat),
        entry(
            "Switch between light and dark",
            "Action",
            Command::ToggleTheme,
        ),
        entry("Turn web search on or off", "Action", Command::ToggleWeb),
    ];
    all.extend(
        Tab::ALL
            .into_iter()
            .map(|tab| entry(tab.title(), "Go to", Command::Go(tab))),
    );
    all.extend(
        [Page::Routines, Page::Activity, Page::Voice]
            .map(|page| entry(page.title(), "Go to", Command::Setting(page))),
    );
    all.extend(
        downloaded(app)
            .into_iter()
            .map(|m| entry(&m.name, "Use model", Command::UseModel(m.id))),
    );
    all.extend(
        app.state
            .read()
            .sessions
            .iter()
            .map(|s| entry(&s.title, "Open chat", Command::OpenChat(s.id.clone()))),
    );
    all
}

fn matching(app: &App) -> Vec<Entry> {
    let query = app.palette.text.to_lowercase();
    entries(app)
        .into_iter()
        .filter(|e| {
            let hay = format!("{} {}", e.group, e.title).to_lowercase();
            query.split_whitespace().all(|word| hay.contains(word))
        })
        .take(SHOWN)
        .collect()
}

fn run(app: &mut App, command: Command, tx: &mut Tx) {
    app.sheet = None;
    app.tap(tx);
    match command {
        Command::NewChat => app.new_chat(tx),
        Command::Talk => app.voice_talk(tx),
        Command::Translate => app.sheet = Some(Sheet::Translate),
        Command::Go(tab) => app.go(tab, tx),
        Command::Setting(page) => app.open_setting(page, tx),
        Command::History => app.sheet = Some(Sheet::History),
        Command::SavedPages => app.sheet = Some(Sheet::Pages),
        Command::CopyChat => {
            tx.copy(app.chat.to_markdown());
            app.say("Chat copied", tx);
        }
        Command::ToggleTheme => {
            let dark = !app.dark();
            app.set_theme(false, dark, tx);
        }
        Command::ToggleWeb => app.toggle_web(tx),
        Command::OpenChat(id) => app.open_session(&id, tx),
        Command::UseModel(id) => app.select_model(id, tx),
    }
}

fn key(app: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    let count = matching(app).len().max(1);
    match event.key {
        Key::Down => app.palette_at = (app.palette_at + 1) % count,
        Key::Up => app.palette_at = (app.palette_at + count - 1) % count,
        Key::Enter => {
            if let Some(entry) = matching(app).into_iter().nth(app.palette_at) {
                run(app, entry.command, tx);
            }
        }
        _ => return false,
    }
    true
}

pub fn view(app: &App, pal: &Pal, kit: &Kit) -> El {
    let field = TextInput::new(&app.palette)
        .placeholder("Type a command or search chats…")
        .label("Command")
        .on_edit(|app: &mut App| {
            app.palette_at = 0;
            &mut app.palette
        })
        .on_key(key)
        .build(kit)
        .key("palette-field")
        .w_full();

    let found = matching(app);
    let mut list = col().w_full().gap(2.0);
    if found.is_empty() {
        list = list.child(label("Nothing matches.", 12.5, pal.muted));
    }
    for (index, entry) in found.into_iter().enumerate() {
        let command = entry.command.clone();
        let on = index == app.palette_at;
        list = list.child(
            row()
                .key(format!("command-{index}"))
                .role("button")
                .label(entry.title.clone())
                .focusable(true)
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(10.0)
                .radius(9.0)
                .center_y()
                .fill(if on {
                    pal.raised
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(pal.raised)
                .on_press(move |app: &mut App, tx: &mut Tx| run(app, command.clone(), tx))
                .child(
                    label(entry.title, 13.0, pal.text)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(label(entry.group, 11.0, pal.muted).shrink()),
        );
    }
    col().w_full().gap(10.0).child(field).child(list)
}
