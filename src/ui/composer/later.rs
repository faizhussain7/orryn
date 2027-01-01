use rune::{El, Tx, col, icon, row};

use super::super::bits::sweep;
use super::super::motion::{arrive, unfold};
use super::super::theme::{Pal, icon_button, label, pill};
use super::super::{App, icons};

pub struct Next {
    chat: String,
    words: String,
}

#[derive(Default)]
pub struct Later {
    after: bool,
    next: Vec<Next>,
}

impl App {
    fn answering(&self) -> bool {
        self.chat.pending() && !self.composer.text.trim().is_empty() && self.chat.photos.is_empty()
    }

    pub(in crate::ui) fn keep_for_later(&mut self, tx: &mut Tx) -> bool {
        if !self.later.after || !self.answering() {
            return false;
        }
        self.later.next.push(Next { chat: self.chat.session_id.clone(), words: self.composer.text.trim().to_string() });
        self.later.after = false;
        self.tap(tx);
        true
    }

    pub(in crate::ui) fn ask_next(&mut self, answered: bool, tx: &mut Tx) -> bool {
        let here = |next: &Next| next.chat == self.chat.session_id;
        let Some(at) = self.later.next.iter().position(here).filter(|_| !self.chat.pending()) else {
            return false;
        };
        if answered {
            let next = self.later.next.remove(at);
            self.send(next.words, tx);
            return true;
        }
        let (mine, other): (Vec<Next>, Vec<Next>) = std::mem::take(&mut self.later.next).into_iter().partition(here);
        self.later.next = other;
        if self.composer.text.trim().is_empty() {
            self.composer.clear();
            self.composer.insert(&mine.into_iter().map(|next| next.words).collect::<Vec<_>>().join("\n"));
        }
        true
    }
}

pub fn working(app: &App, pal: &Pal, width: f32) -> Option<El> {
    if !app.chat.pending() || app.chat.messages.last().is_some_and(|last| last.ask.is_some()) {
        return None;
    }
    let inside = (width - 44.0).max(0.0);
    Some(sweep(pal, "working", inside, 2.0).absolute(21.0, -1.0))
}

pub fn choice(app: &App, pal: &Pal) -> Option<El> {
    let waiting = app.later.next.iter().enumerate().filter(|(_, next)| next.chat == app.chat.session_id).map(|(at, next)| {
        row()
            .key(format!("next-{at}"))
            .w_full()
            .min_h(38.0)
            .pl(10.0)
            .gap(8.0)
            .center_y()
            .transition(arrive())
            .child(icon(&icons::HISTORY, 15.0).color(pal.muted).shrink())
            .child(label(format!("Next: {}", next.words), 13.0, pal.secondary).grow(1.0).min_w(0.0).truncate())
            .child(icon_button(pal, format!("next-{at}-drop"), &icons::CLOSE, "Do not ask this").size(34.0, 34.0).on_press(move |app: &mut App, tx: &mut Tx| {
                if at < app.later.next.len() {
                    app.later.next.remove(at);
                }
                app.tap(tx);
            }))
    });
    let waiting: Vec<El> = waiting.collect();
    let ways = app.answering().then(|| {
        let way = |key: &'static str, words: &'static str, after: bool| {
            let on = app.later.after == after;
            let pill = pill(pal, key, words, on).h(36.0).on_press(move |app: &mut App, tx: &mut Tx| {
                app.later.after = after;
                app.tap(tx);
            });
            if on { pill } else { pill.fill(rune::Color::TRANSPARENT).border(1.0, pal.border_strong) }
        };
        row()
            .key("when-to-ask")
            .w_full()
            .gap(6.0)
            .pl(6.0)
            .pt(6.0)
            .flex_wrap()
            .transition(unfold())
            .child(way("ask-into", "Add to this task", false))
            .child(way("ask-after", "Ask after it", true))
    });
    (ways.is_some() || !waiting.is_empty()).then(|| col().key("later").w_full().children(waiting).children(ways))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_kept_for_later_comes_back_when_the_answer_was_stopped() {
        let mut app = super::super::super::sample_app();
        let chat = app.chat.session_id.clone();
        app.later.next = vec![Next { chat: chat.clone(), words: "And the train?".into() }, Next { chat: "other".into(), words: "Else".into() }, Next { chat, words: "And the hotel?".into() }];
        let mut tx = Tx::default();
        assert!(app.ask_next(false, &mut tx));
        assert_eq!(app.composer.text, "And the train?\nAnd the hotel?");
        assert_eq!(app.later.next.len(), 1);
        assert!(!app.ask_next(false, &mut tx));
    }
}
