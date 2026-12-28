use rune::{El, Key, KeyEvent, Tx, col, row};
use rune_kit::Kit;

use super::settings::{self, Page};
use super::theme::{Pal, find, finder, label};
use super::{App, Sheet, Tab, downloaded, recall};
use crate::meaning;
use crate::models::ModelId;

const SHOWN: usize = 8;

#[derive(Clone)]
enum Command {
    NewChat,
    Talk,
    Translate,
    Notes,
    Compare,
    Go(Tab),
    Setting(Page),
    History,
    SavedPages,
    NewProject,
    Project(String),
    ToggleTheme,
    ToggleWeb,
    CopyChat,
    OpenChat(String),
    UseModel(ModelId),
    FindModel(String),
}

struct Entry {
    title: String,
    note: String,
    group: &'static str,
    command: Command,
}

fn entries(app: &App) -> Vec<Entry> {
    let entry = |title: &str, group, command| Entry {
        title: title.to_string(),
        note: String::new(),
        group,
        command,
    };
    let mut all = vec![
        entry("New chat", "Action", Command::NewChat),
        entry("Talk with Orryn", "Action", Command::Talk),
        entry("Live translation", "Action", Command::Translate),
        entry("Take meeting notes", "Action", Command::Notes),
        entry("Chat history", "Action", Command::History),
        entry("Compare two models", "Action", Command::Compare),
        entry("Saved pages", "Action", Command::SavedPages),
        entry("New project", "Action", Command::NewProject),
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
        [Page::Routines, Page::Cloud, Page::Devices, Page::Mcp, Page::Skills, Page::Activity, Page::Voice]
            .map(|page| entry(page.title(), "Go to", Command::Setting(page))),
    );
    let picks = {
        let state = app.state.read();
        let named = |mut model: crate::models::ModelInfo| {
            if let Some((account, one)) = state.cloud(&model.id).filter(|(account, _)| account.mine()) {
                model.name = account.tag(one);
            }
            model
        };
        state.cloud_picks().into_iter().map(named).collect::<Vec<_>>()
    };
    all.extend(
        downloaded(app)
            .into_iter()
            .chain(picks)
            .map(|m| entry(&m.name, "Use model", Command::UseModel(m.id))),
    );
    all.extend(
        app.state.read().folders().into_iter().map(|name| entry(&name, "Project", Command::Project(name.clone()))),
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
    let typed = app.palette.text.trim();
    let query = typed.to_lowercase();
    let mut found: Vec<Entry> = entries(app)
        .into_iter()
        .filter(|e| {
            let hay = format!("{} {}", e.group, e.title).to_lowercase();
            query.split_whitespace().all(|word| hay.contains(word))
        })
        .collect();
    if query.chars().count() < 2 {
        found.truncate(SHOWN);
        return found;
    }
    for (title, page) in settings::found(&query) {
        if !found.iter().any(|entry| entry.title == title) {
            found.push(Entry { title: title.into(), note: String::new(), group: "Setting", command: Command::Setting(page) });
        }
    }
    let said = said(app, &query);
    let close = near(app, typed, &said, &found);
    found.extend(said);
    found.extend(close);
    found.truncate(SHOWN - 1);
    found.push(Entry {
        title: format!("Find “{typed}” on Hugging Face"),
        note: String::new(),
        group: "Models",
        command: Command::FindModel(typed.to_string()),
    });
    found
}

fn said(app: &App, query: &str) -> Vec<Entry> {
    let state = app.state.read();
    let holds = |text: &str| text.to_lowercase().contains(query);
    state
        .sessions
        .iter()
        .filter(|chat| !holds(&chat.title))
        .filter_map(|chat| {
            let said = chat.messages.iter().flat_map(|message| message.body.lines()).find(|line| holds(line))?;
            Some((chat, meaning::line(said)))
        })
        .take(SHOWN)
        .map(|(chat, note)| Entry {
            title: chat.title.clone(),
            note,
            group: "Said in chat",
            command: Command::OpenChat(chat.id.clone()),
        })
        .collect()
}

fn near(app: &App, typed: &str, said: &[Entry], named: &[Entry]) -> Vec<Entry> {
    let known = |chat: &str| {
        said.iter().chain(named).any(|entry| matches!(&entry.command, Command::OpenChat(id) if id == chat))
    };
    let close = app.recall.found(typed).into_iter().filter(|one| !known(&one.chat));
    close
        .map(|one| Entry {
            note: meaning::line(&one.text),
            title: one.title,
            group: "Close in meaning",
            command: Command::OpenChat(one.chat),
        })
        .collect()
}

fn run(app: &mut App, command: Command, tx: &mut Tx) {
    app.sheet = None;
    app.tap(tx);
    match command {
        Command::NewChat => app.new_chat(tx),
        Command::Talk => app.voice_talk(tx),
        Command::Translate => app.sheet = Some(Sheet::Translate),
        Command::Notes => app.open_notes(tx),
        Command::Compare => app.open_compare(tx),
        Command::Go(tab) => app.go(tab, tx),
        Command::Setting(page) => app.open_setting(page, tx),
        Command::History => app.sheet = Some(Sheet::History),
        Command::SavedPages => app.sheet = Some(Sheet::Pages),
        Command::NewProject => app.new_project(tx),
        Command::Project(name) => app.open_project(&name),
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
        Command::FindModel(words) => app.find_model(&words, tx),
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
    let input = finder(&app.palette, "Chats, models, settings and actions")
        .on_edit(|app: &mut App| {
            app.palette_at = 0;
            &mut app.palette
        })
        .on_key(key)
        .build(kit)
        .key("palette-field");
    let field = find(pal, &app.palette, input);

    let found = matching(app);
    let chats = found.iter().any(|entry| matches!(entry.command, Command::OpenChat(_)));
    let offer = (!chats && app.palette.text.trim().chars().count() > 2).then(|| recall::offer(app, pal)).flatten();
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
                .min_h(36.0)
                .px(10.0)
                .py(6.0)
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
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(entry.title, 13.0, pal.text).w_full().truncate())
                        .children((!entry.note.is_empty()).then(|| label(entry.note, 12.0, pal.muted).w_full().truncate())),
                )
                .child(label(entry.group, 11.0, pal.muted).shrink()),
        );
    }
    col().w_full().gap(10.0).child(field).child(list).children(offer)
}
