use rune::{El, ScrollSpec, Tx, col, row};
use rune_kit::{Kit, SwipeAction, SwipeRow, TextInput};

use super::logo::mark;
use super::theme::{Kind, Pal, button, display, icon_button, label, pill, field};
use super::{App, COLUMN, Layout, icons};
use crate::state::OrrynState;

const QUICK_FACTS: [&str; 4] = [
    "Keep answers concise and structured",
    "Explain technical steps plainly without filler",
    "Prefer direct tone with clear next actions",
    "Primary focus: Android and Rust engineering",
];

fn add(app: &mut App, fact: &str, tx: &mut Tx) {
    let fact = fact.trim();
    if fact.is_empty() {
        return;
    }
    if app.state.read().memories.iter().any(|m| m.text == fact) {
        app.say("Already in your vault", tx);
        return;
    }
    let saved = app.state.write().add_memory(fact);
    match saved {
        Ok(()) => {
            app.memory_input.clear();
            app.tap(tx);
            app.say("Saved to Memory Vault", tx);
        }
        Err(err) => app.say(format!("Not saved: {err}"), tx),
    }
}

fn suggestions(state: &OrrynState) -> Vec<String> {
    const OPENERS: [&str; 9] = [
        "i am ",
        "i'm ",
        "i like ",
        "i love ",
        "i prefer ",
        "i work ",
        "i use ",
        "my ",
        "call me ",
    ];
    let saved = |fact: &str| state.memories.iter().any(|m| m.text == fact);
    let said = state
        .sessions
        .iter()
        .flat_map(|session| session.messages.iter().rev())
        .filter(|message| message.user)
        .flat_map(|message| message.body.split(['.', '\n', '!', '?']))
        .map(str::trim)
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            (8..=90).contains(&line.len()) && OPENERS.iter().any(|o| lower.starts_with(o))
        });
    let mut list: Vec<String> = Vec::new();
    for fact in said.chain(QUICK_FACTS) {
        if list.len() < 4 && !saved(fact) && !list.iter().any(|f| f == fact) {
            list.push(fact.to_string());
        }
    }
    list
}

fn rounded(child: El) -> El {
    col()
        .w_full()
        .shrink()
        .radius(18.0)
        .clip_rounded(18.0)
        .child(child)
}

fn forget(app: &mut App, id: &str, tx: &mut Tx) {
    let removed = {
        let mut state = app.state.write();
        state.memories.retain(|m| m.id != id);
        state.save_memories()
    };
    if let Err(err) = removed {
        app.say(format!("Not saved: {err}"), tx);
    }
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);
    let count = app.state.read().memories.len();
    let title = match count {
        0 => "Nothing remembered yet".to_string(),
        1 => "One thing remembered".to_string(),
        n => format!("{n} things remembered"),
    };
    let mut page = col()
        .w(width)
        .gap(12.0)
        .pt(14.0 + layout.under_bar)
        .pb(14.0 + layout.over_dock);
    if layout.wide {
        page = page.child(display("Memory", 28.0, pal.text));
    }
    page = page.child(
        row()
            .w_full()
            .gap(16.0)
            .py(8.0)
            .center_y()
            .child(mark(pal, "memory-mark", 40.0, false))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(display(title, 20.0, pal.text))
                    .child(
                        label(
                            "Used in replies. Encrypted on this device",
                            12.5,
                            pal.secondary,
                        )
                        .wrap(),
                    ),
            ),
    );

    page = page.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                field(
                    pal,
                    TextInput::new(&app.memory_input)
                        .placeholder("Something Orryn should remember")
                        .on_edit(|app: &mut App| &mut app.memory_input)
                        .on_submit(|app: &mut App, tx| {
                            let fact = app.memory_input.text.clone();
                            add(app, &fact, tx);
                        })
                        .build(kit),
                )
                .grow(1.0)
                .min_w(0.0),
            )
            .child(
                button(pal, "memory-add", "Remember", Kind::Primary).on_press(
                    |app: &mut App, tx: &mut Tx| {
                        let fact = app.memory_input.text.clone();
                        add(app, &fact, tx);
                    },
                ),
            ),
    );

    let state = app.state.read();
    let mut quick = row().w_full().gap(6.0).flex_wrap();
    for (index, fact) in suggestions(&state).into_iter().enumerate() {
        quick = quick.child(
            pill(pal, format!("quick-{index}"), fact.clone(), false)
                .on_press(move |app: &mut App, tx: &mut Tx| add(app, &fact, tx)),
        );
    }
    page = page.child(quick);

    for item in &state.memories {
        let id = item.id.clone();
        let swipe_id = item.id.clone();
        let text = item.text.clone();
        let mut line = row()
            .key(format!("memory-{}", item.id))
            .w_full()
            .py(8.0)
            .pl(16.0)
            .pr(8.0)
            .gap(10.0)
            .radius(18.0)
            .center_y()
            .fill(pal.card)
            .border(1.0, pal.border)
            .child(
                label(item.text.clone(), 13.0, pal.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap()
                    .selectable(!super::MOBILE),
            );
        if !super::MOBILE {
            let id = id.clone();
            line = line.child(
                icon_button(
                    pal,
                    format!("forget-{}", item.id),
                    &icons::TRASH,
                    "Forget this fact",
                )
                .on_press(move |app: &mut App, tx: &mut Tx| forget(app, &id, tx)),
            );
        }
        page = page.child(rounded(
            SwipeRow::new(
                format!("swipe-{swipe_id}"),
                swipe_id,
                &app.memory_swipe,
                line,
            )
            .leading(
                SwipeAction::new("copy", "Copy")
                    .icon(&icons::COPY)
                    .on_trigger_tx(move |app: &mut App, tx: &mut Tx| {
                        tx.copy(text.clone());
                        app.say("Copied", tx);
                    }),
            )
            .trailing(
                SwipeAction::new("forget", "Forget")
                    .icon(&icons::TRASH)
                    .danger()
                    .on_trigger_tx(move |app: &mut App, tx: &mut Tx| forget(app, &id, tx)),
            )
            .bind(|app: &mut App| &mut app.memory_swipe)
            .surface_fill(pal.bg)
            .build(kit),
        ));
    }

    col()
        .key("memory-scroll")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page.shrink())
}
