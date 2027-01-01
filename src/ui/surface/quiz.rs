use rune::{El, Tx, col, el, icon, row};

use super::super::bits::SPACE;
use super::super::motion::{step, swap};
use super::super::theme::{Kind as Look, button, label, strong};
use super::super::{App, icons};
use super::blocks::act;
use super::order::tall;
use super::{GAP, Scene};
use crate::genui::GenUiAction;
use crate::surface::{Node, same};

const ANSWER: f32 = 48.0;

impl Scene<'_> {
    pub(super) fn quizzes(&self, all: &[&Node], key: &str, width: f32) -> El {
        let pal = self.pal;
        let place = format!("{key}-at");
        let at = self.app.picks.get(&place).copied().unwrap_or(0).min(all.len() - 1);
        let right = |node: &Node| node.right.clone().unwrap_or_default();
        let picked = |node: &Node| self.values.get(&node.id).cloned().filter(|picked| !picked.is_empty());
        let mut track = row().grow(1.0).min_w(0.0).gap(6.0);
        for (index, node) in all.iter().enumerate() {
            let color = match picked(node) {
                Some(mine) if same(&mine, &right(node)) => pal.success,
                Some(_) => pal.danger,
                None if index == at => pal.secondary,
                None => pal.raised,
            };
            let part = row()
                .key(format!("{key}-to{index}"))
                .role("button")
                .label(format!("Question {} of {}", index + 1, all.len()))
                .focusable(true)
                .grow(1.0)
                .h(20.0)
                .center_y()
                .child(el().w_full().h(4.0).radius(2.0).fill(color));
            track = track.child(act(part, GenUiAction::SelectTab(place.clone(), index)));
        }
        let head = row().w_full().gap(SPACE).center_y().child(track).child(label(format!("{} of {}", at + 1, all.len()), 12.5, pal.muted).shrink());
        let node = all[at];
        let room = all.iter().map(|node| tall(node, width)).fold(0.0, f32::max) + 74.0;
        let question = self.quiz(node, &format!("{key}-q{at}"), &right(node)).transition(step());
        let done = all.iter().all(|node| picked(node).is_some());
        let next = (!done && at + 1 < all.len() && picked(node).is_some()).then(|| {
            let next = button(pal, format!("{key}-next{at}"), "Next", Look::Primary).w_full();
            act(next, GenUiAction::SelectTab(place.clone(), at + 1)).transition(step())
        });
        col().key(key).w_full().gap(GAP).min_h(if done { 0.0 } else { room }).child(head).child(question).children(next)
    }

    pub(super) fn quiz(&self, node: &Node, key: &str, right: &str) -> El {
        let pal = self.pal;
        let picked = self.values.get(&node.id).cloned().unwrap_or_default();
        let answered = !picked.is_empty();
        let mut list = col().key(key).w_full().gap(GAP).child(strong(self.text(node.arg(0)), 15.0, pal.text).w_full().wrap_anywhere().pb(4.0));
        for (at, option) in node.args.iter().skip(1).enumerate() {
            let text = self.text(option);
            let (correct, mine) = (same(option, right), same(option, &picked));
            let (fill, color, mark) = match (answered, correct, mine) {
                (true, true, _) => (pal.success.alpha(0.16), pal.text, Some((&icons::CHECK, pal.success))),
                (true, false, true) => (pal.danger.alpha(0.16), pal.text, Some((&icons::CLOSE, pal.danger))),
                (true, ..) => (pal.raised.alpha(0.5), pal.muted, None),
                _ => (pal.raised, pal.text, None),
            };
            let mut line = row()
                .key(format!("{key}-opt{at}"))
                .role("button")
                .a11y_selected(mine)
                .label(text.clone())
                .focusable(!answered)
                .w_full()
                .min_h(ANSWER)
                .px(16.0)
                .py(9.0)
                .gap(10.0)
                .center_y()
                .radius(14.0)
                .fill(fill)
                .child(label(text, 14.0, color).grow(1.0).min_w(0.0).wrap_anywhere())
                .children(mark.map(|(glyph, color)| icon(glyph, 17.0).color(color).shrink().transition(swap())));
            if !answered {
                let (state, value) = (self.state_key(&node.id), option.clone());
                line = line.hover_brightness(1.1).press_scale(0.985).on_press(move |app: &mut App, tx: &mut Tx| {
                    app.values.insert(state.clone(), value.clone());
                    app.tap(tx);
                });
            }
            list = list.child(line);
        }
        if !answered {
            return list;
        }
        let good = same(&picked, right);
        let mut words = String::from(if good { "Correct." } else { "Not quite." });
        if !good {
            words.push_str(&format!(" The answer is {}.", self.text(right)));
        }
        if !node.why.is_empty() {
            words.push(' ');
            words.push_str(&self.text(&node.why));
        }
        list.child(label(words, 14.0, pal.secondary).key(format!("{key}-why")).role("status").w_full().py(4.0).wrap_anywhere().transition(step()))
    }
}
