use std::time::Instant;

use rune::{El, Tx, col, el, icon, row};

use super::super::bits::{ROW, SPACE};
use super::super::motion::{MOVE, arrive, unfold};
use super::super::theme::{Kind, Pal, icon_button, button, label, panel, pill, style};
use super::super::{App, TOAST, icons};
use super::{branch, versions};
use crate::chat::{Change, Message};
use crate::genui::GenUiAction;
use crate::page;
use crate::skills::lesson::Lesson;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Change,
    More,
}

impl Part {
    fn place(self, key: &str) -> String {
        format!("{key}-{}", if self == Self::Change { "change" } else { "more" })
    }

    fn turns(self, line: El, key: &str) -> El {
        let other = if self == Self::Change { Self::More } else { Self::Change };
        let (mine, other) = (self.place(key), other.place(key));
        line.on_press(move |app: &mut App| {
            app.checked.remove(&other);
            if !app.checked.remove(&mine) {
                app.checked.insert(mine.clone());
            }
        })
    }
}

impl App {
    fn answer_anew(&mut self, change: Option<Change>, tx: &mut Tx) {
        let wake = self.wake();
        self.follow.stop();
        let started = match change {
            Some(change) => self.chat.change(change, &self.state, wake),
            None => self.chat.regenerate(&self.state, wake),
        };
        if started {
            self.checked.clear();
            self.tap(tx);
            tx.scroll_to_bottom("transcript");
        }
    }

    pub fn ask_again(&mut self, tx: &mut Tx) {
        self.answer_anew(None, tx);
    }

    fn read_aloud(&mut self, id: u64, text: &str, tx: &mut Tx) {
        if self.voice.reading_aloud() == Some(id) {
            self.voice.hush();
        } else {
            let wake = self.wake();
            self.voice.aloud(id, text, &wake);
        }
        self.tap(tx);
        tx.request_poll();
    }
}

fn copy(app: &App, pal: &Pal, message: &Message, text: &str, key: &str) -> El {
    let (id, body) = (message.id, text.to_string());
    let copied = app.copied.as_ref().is_some_and(|(copied, _)| *copied == id);
    let (glyph, ink) = if copied { (&icons::CHECK, pal.success) } else { (&icons::COPY, pal.secondary) };
    tinted(pal, format!("{key}-copy"), glyph, "Copy reply", ink).on_press(move |app: &mut App, tx: &mut Tx| {
        tx.copy(body.clone());
        app.copied = Some((id, Instant::now()));
        tx.wake_after(TOAST);
    })
}

fn tinted(pal: &Pal, key: String, glyph: &'static rune::Icon, name: &str, ink: rune::Color) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(ROW, ROW)
        .radius(ROW / 2.0)
        .center()
        .shrink()
        .hover(pal.raised)
        .press_scale(0.92)
        .child(icon(glyph, 18.0).key(glyph.name).transition(super::super::motion::swap()).color(ink))
}

fn worded(pal: &Pal, key: String, glyph: &'static rune::Icon, name: &str, on: bool) -> El {
    let ink = if on { pal.text } else { pal.secondary };
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .h(ROW)
        .px(12.0)
        .gap(8.0)
        .radius(ROW / 2.0)
        .center()
        .shrink()
        .hover(pal.raised)
        .press_scale(0.97)
        .child(icon(glyph, 17.0).color(ink))
        .child(label(name, 14.0, ink).font(style(14.0, 500.0)))
}

fn details(message: &Message) -> String {
    let speed = message.speed_tag.as_deref().map(|speed| speed.replace("tok/s", "tokens a second"));
    [Some(message.time.clone()).filter(|time| !time.is_empty()), speed].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

pub(super) fn view(app: &App, pal: &Pal, message: &Message, answer: &str, key: &str, last: bool) -> El {
    let id = message.id;
    let free = !app.chat.pending();
    let words = answer.trim();
    let mut line = row().w_full().center_y().child(copy(app, pal, message, answer, key));
    if !words.is_empty() && app.voice.files.ready() && app.voice.free() {
        let on = app.voice.reading_aloud() == Some(id);
        let (glyph, name) = if on { (&icons::STOP_FULL, "Stop reading") } else { (&icons::SOUND, "Read aloud") };
        let text = words.to_string();
        line = line.child(
            tinted(pal, format!("{key}-aloud"), glyph, name, if on { pal.accent } else { pal.secondary })
                .on_press(move |app: &mut App, tx: &mut Tx| app.read_aloud(id, &text, tx)),
        );
    }
    let open = |part: Part| app.checked.contains(&part.place(key));
    if last && free && message.interrupted {
        line = line.child(pill(pal, format!("{key}-continue"), "Continue", true).ml(4.0).on_press(|app: &mut App, tx: &mut Tx| {
            let wake = app.wake();
            if app.chat.resume(&app.state, wake) {
                app.tap(tx);
                tx.scroll_to_bottom("transcript");
            }
        }));
    } else if last && free {
        line = line.child(Part::Change.turns(worded(pal, format!("{key}-change"), &icons::RETRY, "Change", open(Part::Change)), key));
    }
    line = line
        .child(el().grow(1.0))
        .children(versions(app, pal, key, id))
        .child(Part::More.turns(icon_button(pal, format!("{key}-more"), &icons::MORE, "More").size(ROW, ROW), key));
    let mut all = col().key(format!("{key}-after")).w_full().ml(-13.0).pr(-13.0).motion(MOVE).child(line);
    let fold = |name: &str| row().key(format!("{key}-{name}-open")).w_full().pl(13.0).pt(4.0).gap(8.0).center_y().flex_wrap().transition(unfold());
    if open(Part::Change) && last && free {
        let plain = !words.is_empty() && page::html_in(words).is_none() && message.answered();
        let ways = Change::ALL.into_iter().filter(|_| plain).map(|change| {
            pill(pal, format!("{key}-{}", change.name()), change.name(), false)
                .on_press(move |app: &mut App, tx: &mut Tx| app.answer_anew(Some(change), tx))
        });
        let again = pill(pal, format!("{key}-again"), "Ask again", false).on_press(|app: &mut App, tx: &mut Tx| app.ask_again(tx));
        all = all.child(fold("change").children(ways).child(again));
    }
    if open(Part::More) {
        let shared = answer.to_string();
        let share = pill(pal, format!("{key}-share"), "Share", false)
            .on_press(move |app: &mut App, tx: &mut Tx| app.card_action(GenUiAction::ShareText(shared.clone()), tx));
        let part = free.then(|| {
            pill(pal, format!("{key}-branch"), branch::NAME, false).on_press(move |app: &mut App, tx: &mut Tx| app.branch_chat(id, tx))
        });
        all = all.child(fold("more").children(part).child(share).child(label(details(message), 12.5, pal.muted).px(4.0)));
    }
    all
}

pub(super) fn offer(pal: &Pal, lesson: &Lesson, key: &str) -> El {
    let (words, act) = match &lesson.better {
        Some(name) => (format!("Add what worked to the skill {name}?"), "Improve it"),
        None => ("Do this the same way next time?".to_string(), "Keep it"),
    };
    panel(pal)
        .key(format!("{key}-lesson"))
        .shrink()
        .py(6.0)
        .pl(16.0)
        .pr(6.0)
        .transition(arrive())
        .child(
            row()
                .w_full()
                .min_h(ROW)
                .gap(SPACE / 2.0)
                .center_y()
                .child(label(words, 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere())
                .child(
                    button(pal, format!("{key}-lesson-keep"), act, Kind::Secondary)
                        .shrink()
                        .on_press(|app: &mut App, tx: &mut Tx| app.keep_lesson(tx)),
                )
                .child(
                    icon_button(pal, format!("{key}-lesson-skip"), &icons::CLOSE, "Not now").on_press(|app: &mut App| app.settle_lesson()),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_and_the_speed_are_told_in_words() {
        let message = Message { time: "09:41".into(), speed_tag: Some("38.0 tok/s".into()), ..Message::default() };
        assert_eq!(details(&message), "09:41, 38.0 tokens a second");
        assert_eq!(details(&Message { time: "09:41".into(), ..Message::default() }), "09:41");
        assert_eq!(details(&Message::default()), "");
    }
}
