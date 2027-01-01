use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Slider, Switch};

use super::super::bits::{ROW, SPACE, bar, bar_fits};
use super::super::theme::{entry, field as framed, icon_button, label, pill};
use super::super::{App, icons};
use super::{GAP, Scene};
use crate::surface::{Node, grouped};

const FEW: f32 = 10.0;

impl Scene<'_> {
    pub(super) fn input(&self, node: &Node, key: &str) -> El {
        let state = self.state_key(&node.id);
        let field = self.app.fields.get(&state).unwrap_or(&self.app.blank);
        let name = self.text(node.args.first().unwrap_or(&node.id));
        let hint = match node.arg(1) {
            "" => format!("Enter {}", name.to_lowercase()),
            hint => self.text(hint),
        };
        let input = entry(field, &hint)
            .label(name.clone())
            .on_edit(move |app: &mut App| app.fields.entry(state.clone()).or_insert_with(|| TextEdit::new("")))
            .build(self.kit)
            .key(format!("{key}-field"))
            .w_full();
        let input = framed(self.pal, field, input);
        col().key(key).w_full().gap(6.0).child(label(name, 14.0, self.pal.secondary).w_full().wrap_anywhere()).child(input)
    }

    pub(super) fn toggle(&self, node: &Node, key: &str) -> El {
        let on = self.on(&node.id);
        let state = self.state_key(&node.id);
        let name = self.text(node.args.first().unwrap_or(&node.id));
        let switch = Switch::new(on)
            .label(name.clone())
            .hide_label()
            .on_toggle(move |app: &mut App| drop(app.values.insert(state.clone(), u8::from(!on).to_string())))
            .build(self.kit)
            .key(format!("{key}-switch"));
        row().key(key).w_full().min_h(ROW).gap(SPACE).center_y().child(label(name, 14.0, self.pal.text).grow(1.0).min_w(0.0).wrap_anywhere()).child(switch)
    }

    pub(super) fn slider(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let min = node.arg(1).parse().unwrap_or(0.0f32);
        let max = node.arg(2).parse().unwrap_or(100.0f32).max(min + 1.0);
        let value = self.values.get(&node.id).and_then(|v| v.parse().ok()).unwrap_or(min);
        let step = node.args.get(4).and_then(|s| s.parse().ok()).unwrap_or(if max - min > 20.0 { 1.0 } else { 0.5f32 });
        let whole = (max - min).fract() == 0.0 && max - min >= 4.0;
        let step = if whole { step.max(1.0) } else { step };
        let state = self.state_key(&node.id);
        let name = self.text(node.arg(0));
        let title = label(name.clone(), 14.0, pal.secondary).grow(1.0).min_w(0.0).wrap_anywhere();
        let shown = self.figure(key, self.amount(node, value), 15.0, pal.text).shrink();
        if step == 1.0 && min.fract() == 0.0 && value.fract() == 0.0 && max - min <= FEW {
            let turn = |id: &str, glyph, words: String, next: f32| {
                let state = state.clone();
                let open = (min..=max).contains(&next);
                let button = icon_button(pal, format!("{key}-{id}"), glyph, &words).radius(20.0).fill(pal.raised);
                if !open {
                    return button.opacity(0.4);
                }
                button.on_press(move |app: &mut App, tx: &mut Tx| {
                    app.values.insert(state.clone(), next.to_string());
                    app.tap(tx);
                })
            };
            let less = turn("less", &icons::MINUS, format!("Less {name}"), value - 1.0);
            let more = turn("more", &icons::PLUS, format!("More {name}"), value + 1.0);
            let middle = row().min_w(44.0).center().child(shown);
            return row().key(key).w_full().min_h(ROW).gap(GAP).center_y().child(title).child(less).child(middle).child(more);
        }
        let slide = Slider::new(format!("{key}-slide"), value)
            .range(min..=max)
            .step(step)
            .label(name)
            .hide_label()
            .width(width)
            .on_change(move |app: &mut App, value, _| {
                let rounded = (f64::from(value) * 100.0).round() / 100.0;
                app.values.insert(state.clone(), rounded.to_string());
            })
            .build(self.kit);
        col().key(key).w_full().gap(4.0).child(row().w_full().gap(GAP).items_end().child(title).child(shown)).child(slide)
    }

    pub(super) fn choose(&self, node: &Node, key: &str, width: f32) -> El {
        let pal = self.pal;
        let state = self.state_key(&node.id);
        let picked = self.values.get(&node.id).cloned().unwrap_or_default();
        let options = &node.args[1.min(node.args.len())..];
        let names: Vec<String> = options.iter().map(|option| self.text(option)).collect();
        let take = |part: El, at: usize| {
            let (state, value) = (state.clone(), options[at].clone());
            part.on_press(move |app: &mut App, tx: &mut Tx| {
                app.values.insert(state.clone(), value.clone());
                app.tap(tx);
            })
        };
        let choices = if bar_fits(&names, width) {
            bar(pal, &format!("{key}-bar"), &names, options.iter().position(|option| *option == picked), width, take)
        } else {
            let pills = names.iter().enumerate().map(|(at, name)| take(pill(pal, format!("{key}-opt{at}"), name.clone(), options[at] == picked), at));
            row().w_full().gap(GAP).flex_wrap().children(pills)
        };
        col().key(key).w_full().gap(8.0).child(label(self.text(node.arg(0)), 14.0, pal.secondary).w_full().wrap_anywhere()).child(choices)
    }

    fn amount(&self, node: &Node, value: f32) -> String {
        let shown = self.text(&format!("{{{}}}", node.id));
        let shown = if value >= 1000.0 { grouped(&shown) } else { shown };
        super::blocks::joined(&shown, &node.unit)
    }
}
