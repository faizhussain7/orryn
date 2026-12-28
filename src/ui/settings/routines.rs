use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, Switch, TextArea};

use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, pill};
use super::super::{App, MOBILE, icons};
use super::rows::{card, group};
use crate::routines::{EVERY_DAY, Routine, clock, minutes};

const IDEAS: [(&str, &str, &str); 4] = [
    ("Good morning", "What is on my calendar today, and how much battery do I have?", ""),
    ("Good night", "What is the first thing on my calendar tomorrow? Then wish me good night.", ""),
    ("Leaving home", "What is my next event, and where is it?", ""),
    ("Evening review", "Ask me what went well today, then help me pick one thing for tomorrow.", "21:00"),
];

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Default)]
pub struct Draft {
    id: String,
    name: TextEdit,
    ask: TextEdit,
    time: TextEdit,
    days: u8,
}

impl Draft {
    pub fn sample() -> Self {
        Self::new(&Routine {
            name: "Evening review".into(),
            ask: "Ask me what went well today, then help me pick one thing for tomorrow.".into(),
            at: Some(1260),
            ..Routine::default()
        })
    }

    pub fn new(routine: &Routine) -> Self {
        Self {
            id: routine.id.clone(),
            name: TextEdit::new(routine.name.clone()),
            ask: TextEdit::new(routine.ask.clone()),
            time: TextEdit::new(routine.at.map(clock).unwrap_or_default()),
            days: if routine.days == 0 { EVERY_DAY } else { routine.days },
        }
    }
}

fn edit(app: &mut App) -> &mut Draft {
    app.draft.get_or_insert_with(Draft::default)
}

fn save(app: &mut App, tx: &mut Tx) {
    let Some(draft) = &app.draft else {
        return;
    };
    let (name, ask) = (draft.name.text.trim().to_string(), draft.ask.text.trim().to_string());
    let time = draft.time.text.trim().to_string();
    let at = minutes(&time);
    if name.is_empty() || ask.is_empty() {
        return app.say("Give it a name and something to do", tx);
    }
    if at.is_none() && !time.is_empty() {
        return app.say("Write the time like 7:30 or 9 pm", tx);
    }
    let fresh = draft.id.is_empty();
    let made = Routine {
        id: if fresh { uuid::Uuid::new_v4().to_string() } else { draft.id.clone() },
        name,
        ask,
        at,
        days: draft.days,
        on: true,
        ran: 0,
    };
    {
        let mut state = app.state.write();
        let all = &mut state.settings.routines;
        match all.iter_mut().find(|one| one.id == made.id) {
            Some(one) => *one = made,
            None => all.push(made),
        }
        state.save_settings();
    }
    app.draft = None;
    tx.blur();
    app.tap(tx);
    tx.request_poll();
}

fn change(app: &mut App, id: &str, tx: &mut Tx, act: impl FnOnce(&mut Vec<Routine>, usize)) {
    {
        let mut state = app.state.write();
        let all = &mut state.settings.routines;
        if let Some(at) = all.iter().position(|one| one.id == id) {
            act(all, at);
        }
        state.save_settings();
    }
    app.tap(tx);
    tx.request_poll();
}

fn form(pal: &Pal, kit: &Kit, draft: &Draft) -> El {
    let named = |title: &'static str, input: El| {
        col().w_full().gap(6.0).child(label(title, 12.5, pal.muted)).child(input)
    };
    let mut days = row().w_full().gap(6.0).flex_wrap();
    if !draft.time.text.trim().is_empty() {
        for (at, day) in DAYS.into_iter().enumerate() {
            let on = draft.days & (1 << at) != 0;
            days = days.child(
                pill(pal, format!("day-{day}"), &day[..1], on)
                    .size(38.0, 38.0)
                    .px(0.0)
                    .center()
                    .label(day)
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        edit(app).days ^= 1 << at;
                        app.tap(tx);
                    }),
            );
        }
    }
    col()
        .key("routine-form")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(named(
            "Name. Say it to start the routine",
            field(
                pal,
                &draft.name,
                entry(&draft.name, "Good morning")
                    .on_edit(|app: &mut App| &mut edit(app).name)
                    .build(kit)
                    .key("routine-name"),
            )
            .w_full(),
        ))
        .child(named(
            "What Orryn does",
            field(
                pal,
                &draft.ask,
                TextArea::new(&draft.ask)
                    .placeholder("What is on my calendar today?")
                    .on_edit(|app: &mut App| &mut edit(app).ask)
                    .build(kit)
                    .key("routine-ask"),
            )
            .w_full()
            .px(16.0)
            .min_h(84.0),
        ))
        .child(named(
            "Time, if it should also start by itself",
            field(
                pal,
                &draft.time,
                entry(&draft.time, "7:30")
                    .on_edit(|app: &mut App| &mut edit(app).time)
                    .on_submit(|app: &mut App, tx| save(app, tx))
                    .build(kit)
                    .key("routine-time"),
            )
            .w_full(),
        ))
        .child(days)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(button(pal, "routine-save", "Save", Kind::Primary).on_press(save))
                .child(button(pal, "routine-cancel", "Cancel", Kind::Ghost).on_press(
                    |app: &mut App, tx: &mut Tx| {
                        app.draft = None;
                        tx.blur();
                    },
                )),
        )
}

fn one(pal: &Pal, kit: &Kit, routine: &Routine) -> El {
    let id = &routine.id;
    let (run, edited, dropped, flipped) = (routine.ask.clone(), routine.clone(), id.clone(), id.clone());
    row()
        .key(format!("routine-{id}"))
        .w_full()
        .min_h(64.0)
        .pl(16.0)
        .pr(12.0)
        .py(10.0)
        .gap(8.0)
        .center_y()
        .child(
            col()
                .key(format!("routine-edit-{id}"))
                .role("button")
                .label(format!("Edit {}", routine.name))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .on_press(move |app: &mut App| app.draft = Some(Draft::new(&edited)))
                .child(label(routine.name.clone(), 14.0, if routine.on { pal.text } else { pal.muted }).truncate())
                .child(label(routine.ask.clone(), 12.5, pal.muted).w_full().truncate())
                .child(label(routine.when(), 12.5, pal.accent).w_full().truncate()),
        )
        .child(
            icon_button(pal, format!("routine-run-{id}"), &icons::PLAY, "Run now")
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.new_chat(tx);
                    app.send(run.clone(), tx);
                }),
        )
        .child(
            icon_button(pal, format!("routine-drop-{id}"), &icons::TRASH, "Delete routine").on_press(
                move |app: &mut App, tx: &mut Tx| {
                    change(app, &dropped, tx, |all, at| {
                        all.remove(at);
                    });
                },
            ),
        )
        .child(
            Switch::new(routine.on)
                .label(routine.name.clone())
                .hide_label()
                .on_toggle_tx(move |app: &mut App, tx: &mut Tx| {
                    change(app, &flipped, tx, |all, at| all[at].on = !all[at].on);
                })
                .build(kit)
                .key(format!("routine-on-{id}")),
        )
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let routines = app.state.read().settings.routines.clone();
    let mut parts = vec![
        label(
            "Give something you often ask a short name. Say or type the name and Orryn does the whole thing.",
            14.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    ];
    match &app.draft {
        Some(draft) => parts.push(card(pal, [form(pal, kit, draft)])),
        None => parts.push(
            button(pal, "routine-new", "New routine", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| {
                app.draft = Some(Draft { days: EVERY_DAY, ..Draft::default() });
                tx.focus("routine-name", false);
            }),
        ),
    }
    if !routines.is_empty() {
        let note = if MOBILE {
            "Routines with a time start by themselves while Orryn is open."
        } else {
            "Routines with a time start by themselves while Orryn is running, also from the tray."
        };
        parts.push(group(pal, "Yours", note, routines.iter().map(|routine| one(pal, kit, routine))));
    }
    let left: Vec<_> = IDEAS
        .iter()
        .filter(|(name, _, _)| !routines.iter().any(|routine| routine.name == *name))
        .collect();
    if app.draft.is_none() && !left.is_empty() {
        parts.push(group(
            pal,
            "Ideas",
            "",
            left.into_iter().map(|&(name, ask, time)| {
                row()
                    .key(format!("routine-idea-{name}"))
                    .role("button")
                    .label(format!("Add {name}"))
                    .focusable(true)
                    .w_full()
                    .min_h(56.0)
                    .px(16.0)
                    .py(10.0)
                    .gap(12.0)
                    .center_y()
                    .hover(pal.raised.alpha(0.5))
                    .press_fill(pal.raised)
                    .on_press(move |app: &mut App| {
                        app.draft = Some(Draft::new(&Routine {
                            name: name.into(),
                            ask: ask.into(),
                            at: minutes(time),
                            ..Routine::default()
                        }));
                    })
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(label(name, 14.0, pal.text))
                            .child(label(ask, 12.5, pal.muted).w_full().wrap()),
                    )
                    .child(icon(&icons::PLUS, 16.0).color(pal.muted).shrink())
            }),
        ));
    }
    parts
}
