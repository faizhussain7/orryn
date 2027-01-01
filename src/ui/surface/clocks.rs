use std::time::Duration;

use rune::{El, LineCap, Shape, Tx, canvas_with, col, el, row};

use super::super::bits::SPACE;
use super::super::theme::{Kind as Look, Pal, button, label, marked};
use super::super::{App, icons};
use super::{GAP, Scene};
use crate::surface::{Node, grouped, moment};
use crate::timers::{Part, clock, now, span};

const RING: f32 = 188.0;
const LINE: f32 = 9.0;

fn ring(pal: &Pal, left: f32, label: String) -> El {
    let (track, color) = (pal.raised, pal.accent);
    let around = move |part: f32| -> Vec<[f32; 2]> {
        let steps = (part * 120.0).ceil().max(1.0) as usize;
        let (middle, reach) = (RING / 2.0, (RING - LINE) / 2.0);
        let point = |at: usize| {
            let angle = at as f32 / steps as f32 * part * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            [middle + reach * angle.cos(), middle + reach * angle.sin()]
        };
        (0..=steps).map(point).collect()
    };
    canvas_with(move |_, _| {
        let back = Shape::new().stroke_with(around(1.0), true, LINE, LineCap::Round, track);
        if left > 0.001 { back.stroke(around(left.min(1.0)), LINE, color) } else { back }
    })
    .size(RING, RING)
    .absolute(0.0, 0.0)
    .label(label)
}

fn lasting(time: Duration) -> String {
    let seconds = time.as_secs();
    match (seconds / 60, seconds % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, 0) if minutes % 60 == 0 => format!("{} h", minutes / 60),
        (minutes, 0) => format!("{minutes} min"),
        (minutes, seconds) => format!("{minutes}:{seconds:02}"),
    }
}

impl Scene<'_> {
    pub(super) fn timers(&self, all: &[&Node], key: &str) -> El {
        let pal = self.pal;
        let parts: Vec<Part> = all
            .iter()
            .enumerate()
            .filter_map(|(at, node)| Some(Part { id: format!("{key}-t{at}"), name: self.text(node.arg(0)), total: span(&self.text(node.arg(1)))? }))
            .collect();
        let place = format!("{key}-part");
        let live = parts.iter().position(|part| self.app.timers.get(&part.id).is_some());
        let at = live.or_else(|| self.app.picks.get(&place).copied()).unwrap_or(0);
        let Some(part) = parts.get(at).or(parts.first()).cloned() else {
            return el().key(key);
        };
        let timer = self.app.timers.get(&part.id);
        let left = timer.map_or(part.total, |timer| timer.left(now()));
        let running = timer.is_some_and(|timer| timer.running());
        let next = parts.get(at + 1);
        let under = match next {
            Some(next) => format!("then {} {}", lasting(next.total), next.name.to_lowercase()),
            None if parts.len() > 1 => "last part".into(),
            None if running || timer.is_none() => String::new(),
            None => "paused".into(),
        };
        let share = left.as_secs_f32() / part.total.as_secs_f32().max(1.0);
        let middle = col()
            .absolute(0.0, 0.0)
            .size(RING, RING)
            .center()
            .gap(2.0)
            .child(self.figure(key, clock(left), 38.0, pal.text))
            .children((!under.is_empty()).then(|| label(under, 12.5, pal.muted).max_w(RING - 48.0).truncate()));
        let face = el().size(RING, RING).child(ring(pal, share, format!("{}, {} left", part.name, clock(left)))).child(middle);
        let (title, glyph) = if running { ("Pause", &icons::PAUSE) } else { ("Start", &icons::PLAY) };
        let rest: Vec<Part> = parts[at.min(parts.len() - 1)..].to_vec();
        let id = part.id.clone();
        let go = marked(pal, format!("{key}-go"), glyph, title, Look::Primary).min_w(128.0).justify_center().on_press(move |app: &mut App, tx: &mut Tx| {
            if app.timers.get(&id).is_some() {
                app.timers.toggle(&id, now());
            } else {
                app.timers.run(rest.clone(), now());
            }
            app.tap(tx);
            tx.request_poll();
        });
        let other = match (next.is_some(), timer.is_some() || at > 0) {
            (true, _) => Some(("Skip", at + 1)),
            (false, true) => Some(("Start over", 0)),
            (false, false) => None,
        };
        let other = other.map(|(title, to)| {
            let (place, id, on) = (place.clone(), part.id.clone(), running && to > 0);
            let rest: Vec<Part> = parts[to..].to_vec();
            button(pal, format!("{key}-other"), title, Look::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
                app.timers.cancel(&id);
                app.picks.insert(place.clone(), to);
                if on {
                    app.timers.run(rest.clone(), now());
                }
                app.tap(tx);
                tx.request_poll();
            })
        });
        let body = col()
            .key(key)
            .w_full()
            .gap(14.0)
            .items_center()
            .child(label(part.name.clone(), 14.0, pal.secondary))
            .child(face)
            .child(row().gap(GAP).justify_center().child(go).children(other));
        self.framed(key, body)
    }

    pub(super) fn countdown(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let Some(at) = moment(&self.text(node.arg(1))) else {
            return el().key(key);
        };
        let left = (at - chrono::Local::now()).to_std().unwrap_or(Duration::ZERO);
        let minutes = left.as_secs().div_ceil(60);
        let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
        let parts: Vec<(u64, &str)> = match days {
            0 => vec![(hours, "hours"), (minutes, "minutes")],
            1..=6 => vec![(days, "days"), (hours, "hours")],
            _ => vec![(days, "days")],
        };
        let mut shown = row().shrink().gap(SPACE).items_end();
        for (value, name) in parts {
            let name = if value == 1 { name.trim_end_matches('s') } else { name };
            shown = shown.child(
                row()
                    .gap(5.0)
                    .items_end()
                    .child(self.figure(&format!("{key}-{name}"), grouped(&value.to_string()), 20.0, pal.text))
                    .child(label(name, 13.0, pal.muted).pb(2.0)),
            );
        }
        let name = label(self.text(node.arg(0)), 14.0, pal.text).grow(1.0).min_w(0.0).wrap_anywhere();
        self.framed(key, row().key(key).w_full().min_h(36.0).gap(SPACE).center_y().child(name).child(shown))
    }
}
