use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row};
use rune_kit::{Kit, TextInput};

use super::super::bits::{SPACE, flips, fold, option, settled, switched, tick};
use super::super::motion::{MOVE, arrive};
use super::super::theme::{Kind, Pal, button, label, panel, strong, style};
use super::super::{App, MOBILE};
use crate::agent::first::TITLE;
use crate::agent::{AgentStep, Answer, StepKind};
use crate::chat::Message;
use crate::tools::Approval;

const SEEN_LINES: usize = 8;
const SEEN_LETTERS: usize = 520;
const LINES_SHOWN: usize = 6;
const CHOOSABLE: usize = 64;

fn place(id: u64, part: &str) -> String {
    format!("ask{id}-{part}")
}

fn card(pal: &Pal, key: &str, id: u64) -> El {
    panel(pal).key(format!("{key}-ask{id}")).shrink().gap(4.0).motion(MOVE).transition(arrive())
}

fn lead(words: &str, pal: &Pal) -> El {
    strong(words, 16.0, pal.text).w_full().wrap_anywhere().selectable(true)
}

fn wide(pal: &Pal, key: String, words: String, look: Kind) -> El {
    button(pal, key, words, look).grow(1.0).min_w(0.0).h(44.0).radius(22.0)
}

fn answers(one: El, id: u64, answer: Answer) -> El {
    one.on_press(move |app: &mut App, tx: &mut Tx| {
        app.chat.answer(id, answer);
        app.tap(tx);
    })
}

impl App {
    fn say_own(&mut self, field: &str, lead: &str, tx: &mut Tx) {
        let words = self.fields.get(field).map(|edit| edit.text.trim().to_string()).unwrap_or_default();
        if words.is_empty() {
            return;
        }
        if self.sent([lead, &words].join(" ").trim().to_string(), tx) {
            self.fields.remove(field);
            self.reasked = None;
        }
    }

    pub fn answer_by_number(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Key::Text(text) = &event.key else {
            return false;
        };
        let Some(at) = text.parse::<usize>().ok().and_then(|number| number.checked_sub(1)) else {
            return false;
        };
        let Some(ask) = self.chat.messages.last().and_then(|message| message.ask.as_ref()) else {
            return false;
        };
        if at >= ask.choices.len() {
            return false;
        }
        self.chat.answer(ask.id, Answer::Pick(at as u8));
        self.tap(tx);
        true
    }
}

fn own_words(app: &App, pal: &Pal, kit: &Kit, field: String, lead: String) -> El {
    let (edits, sends) = (field.clone(), field.clone());
    let edit = app.fields.get(&field).unwrap_or(&app.blank);
    let edge = if edit.focused { pal.accent } else { pal.border };
    TextInput::new(edit)
        .plain()
        .placeholder("Or say it your way")
        .label("Your own answer")
        .text_style(style(14.5, 400.0))
        .height(46.0)
        .width(None)
        .on_edit(move |app: &mut App| app.fields.entry(edits.clone()).or_insert_with(|| TextEdit::new("")))
        .on_submit(move |app: &mut App, tx| app.say_own(&sends, &lead, tx))
        .build(kit)
        .key(format!("{field}-field"))
        .no_focus_ring()
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .radius(15.0)
        .border(1.0, edge)
}

fn rows(pal: &Pal, key: &str, choices: &[String], pick: impl Fn(El, usize) -> El) -> El {
    let tag = |at: usize| (!MOBILE && at < 9).then(|| (at + 1).to_string());
    col()
        .w_full()
        .pt(8.0)
        .gap(8.0)
        .children(choices.iter().enumerate().map(|(at, words)| pick(option(pal, format!("{key}-pick{at}"), words, tag(at)), at)))
}

fn question(app: &App, pal: &Pal, kit: &Kit, ask: &Approval, key: &str) -> El {
    let id = ask.id;
    let field = place(id, "own");
    let typed = app.fields.get(&field).is_some_and(|edit| !edit.text.trim().is_empty());
    let other = if typed {
        let field = field.clone();
        button(pal, format!("{key}-send{id}"), "Send", Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| app.say_own(&field, "", tx))
    } else {
        answers(button(pal, format!("{key}-decide{id}"), ask.accept, Kind::Ghost), id, Answer::Yes)
    };
    card(pal, key, id)
        .child(lead(&ask.text, pal))
        .child(rows(pal, key, &ask.choices, |line, at| answers(line, id, Answer::Pick(at as u8))))
        .child(row().w_full().pt(8.0).gap(8.0).center_y().child(own_words(app, pal, kit, field, String::new())).child(other))
}

fn plan(app: &App, pal: &Pal, ask: &Approval, key: &str) -> El {
    let id = ask.id;
    let able = ask.steps.len() <= CHOOSABLE;
    let left = |at: usize| able && app.checked.contains(&place(id, &format!("left{at}")));
    let kept = (0..ask.steps.len()).filter(|at| !left(*at)).count();
    let mask = (0..ask.steps.len().min(CHOOSABLE)).filter(|at| !left(*at)).fold(0u64, |mask, at| mask | 1 << at);
    let lines = ask.steps.iter().enumerate().map(|(at, words)| {
        let on = !left(at);
        let line = row()
            .key(format!("{key}-keep{id}-{at}"))
            .role("checkbox")
            .label(words.clone())
            .checked(on)
            .focusable(able)
            .w_full()
            .min_h(44.0)
            .py(6.0)
            .gap(SPACE)
            .center_y()
            .child(tick(pal, on, true))
            .child(label(words.clone(), 14.5, if on { pal.text } else { pal.muted }).grow(1.0).min_w(0.0).wrap_anywhere());
        if able { flips(line, place(id, &format!("left{at}"))) } else { line }
    });
    let word = match kept {
        0 => "Pick a step".to_string(),
        1 => format!("{} 1 step", ask.accept),
        some => format!("{} {some} steps", ask.accept),
    };
    let start = wide(pal, format!("{key}-start{id}"), word, if kept == 0 { Kind::Secondary } else { Kind::Primary });
    let start = match kept {
        0 => start.opacity(0.6),
        all if all == ask.steps.len() => answers(start, id, Answer::Yes),
        _ => answers(start, id, Answer::Part(mask)),
    };
    card(pal, key, id)
        .child(lead(ask.title, pal))
        .child(col().w_full().py(4.0).children(lines))
        .children(ask.note.as_ref().map(|note| label(note.clone(), 13.0, pal.muted).w_full().wrap_anywhere()))
        .child(
            row()
                .w_full()
                .pt(10.0)
                .gap(8.0)
                .center_y()
                .child(start)
                .child(answers(button(pal, format!("{key}-no{id}"), "Not now", Kind::Ghost).h(44.0).radius(22.0), id, Answer::No)),
        )
}

fn cut(text: &str) -> Option<(String, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= SEEN_LINES && text.chars().count() <= SEEN_LETTERS {
        return None;
    }
    let mut start = lines[..lines.len().min(LINES_SHOWN)].join("\n");
    if start.chars().count() > SEEN_LETTERS {
        start = start.chars().take(SEEN_LETTERS).collect();
    }
    let rest = text.chars().count() - start.chars().count();
    (rest > 0).then_some((start, rest))
}

fn permission(app: &App, pal: &Pal, kit: &Kit, ask: &Approval, key: &str) -> El {
    let id = ask.id;
    let (whole, lasting) = (place(id, "whole"), place(id, "lasting"));
    let open = app.checked.contains(&whole);
    let hidden = cut(&ask.text);
    let words = match &hidden {
        Some((start, _)) if !open => format!("{start}…"),
        _ => ask.text.clone(),
    };
    let mut card = card(pal, key, id)
        .child(lead(ask.title, pal))
        .child(label(words, 14.0, pal.secondary).w_full().pt(2.0).wrap_anywhere().selectable(true));
    if let Some((_, rest)) = hidden {
        let word = if open { "Show less".to_string() } else { format!("Show the other {} letters", crate::surface::grouped(&rest.to_string())) };
        card = card.child(flips(fold(pal, format!("{key}-whole{id}"), word, open), whole));
    }
    if let Some(note) = &ask.note {
        card = card.child(label(note.clone(), 13.0, pal.muted).w_full().pt(2.0).wrap_anywhere());
    }
    let stays = match &ask.always {
        Some(always) => Some(always.lasting()),
        None => ask.rest.then(|| "Allow everything in this reply".to_string()),
    };
    let on = app.checked.contains(&lasting);
    if let Some(stays) = &stays {
        let turn = move |app: &mut App, tx: &mut Tx| {
            if !app.checked.remove(&lasting) {
                app.checked.insert(lasting.clone());
            }
            app.tap(tx);
        };
        card = card.child(switched(kit, pal, &format!("{key}-lasting{id}"), stays, on, turn));
    }
    let always = ask.always.clone().filter(|_| on);
    let yes = if on && ask.always.is_none() { Answer::All } else { Answer::Yes };
    let go = wide(pal, format!("{key}-yes{id}"), ask.accept.into(), Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| {
        if let Some(always) = &always {
            always.set(&app.state);
        }
        app.chat.answer(id, yes);
        app.tap(tx);
    });
    let no = answers(wide(pal, format!("{key}-no{id}"), "Not now".into(), Kind::Secondary), id, Answer::No);
    card.child(row().w_full().pt(10.0).gap(8.0).child(no).child(go))
}

pub(in super::super) fn view(app: &App, pal: &Pal, kit: &Kit, ask: &Approval, key: &str) -> El {
    if !ask.choices.is_empty() {
        question(app, pal, kit, ask, key)
    } else if !ask.steps.is_empty() {
        plan(app, pal, ask, key)
    } else {
        permission(app, pal, kit, ask, key)
    }
}

pub(super) fn chosen(step: &AgentStep) -> bool {
    step.kind == StepKind::Asked && step.label != TITLE
}

pub(super) fn answered(app: &App, pal: &Pal, kit: &Kit, message: &Message, at: usize, step: &AgentStep, key: &str, last: bool) -> El {
    let here = (message.id, at);
    let able = last && !step.choices.is_empty();
    if able && app.reasked == Some(here) {
        let field = format!("again{}-{at}", message.id);
        let about = step.label.clone();
        let pick = |line: El, one: usize| {
            let words = format!("{} {}", step.label, step.choices[one]);
            line.on_press(move |app: &mut App, tx: &mut Tx| {
                if app.sent(words.clone(), tx) {
                    app.reasked = None;
                }
            })
        };
        let keep = button(pal, format!("{key}-asked{at}-keep"), "Keep my answer", Kind::Ghost).on_press(|app: &mut App| app.reasked = None);
        return panel(pal)
            .key(format!("{key}-asked{at}-open"))
            .shrink()
            .gap(4.0)
            .transition(arrive())
            .child(lead(&step.label, pal))
            .child(rows(pal, &format!("{key}-asked{at}"), &step.choices, pick))
            .child(row().w_full().pt(8.0).gap(8.0).center_y().child(own_words(app, pal, kit, field, about)).child(keep));
    }
    let change = able.then(|| {
        button(pal, format!("{key}-asked{at}-change"), "Change", Kind::Ghost)
            .px(10.0)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.reasked = Some(here);
                app.tap(tx);
            })
    });
    let words = step.detail.as_deref().unwrap_or_default();
    settled(pal, tick(pal, true, true), &step.label, words, change).key(format!("{key}-asked{at}")).transition(arrive())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_details_say_how_much_is_still_folded() {
        assert_eq!(cut("rm notes.txt"), None);
        let lines: Vec<String> = (1..=20).map(|at| format!("line {at}")).collect();
        let whole = lines.join("\n");
        let (start, rest) = cut(&whole).expect("twenty lines are long");
        assert_eq!(start.lines().count(), LINES_SHOWN);
        assert_eq!(start.chars().count() + rest, whole.chars().count());
        let (start, rest) = cut(&"a".repeat(2_000)).expect("one long line is long");
        assert_eq!((start.len(), rest), (SEEN_LETTERS, 2_000 - SEEN_LETTERS));
    }
}
