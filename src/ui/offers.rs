use rune::{El, Tx, col, icon, row};

use super::motion::arrive;
use super::settings::{Draft, Page};
use super::theme::{self, Pal, button, icon_button, label, strong};
use super::{App, icons};
use crate::ahead::{Act, Kind, Offer};

const ON_A_COMPUTER: usize = 3;
const ON_A_PHONE: usize = 2;

fn glyph(kind: Kind) -> &'static rune::Icon {
    match kind {
        Kind::Event => &icons::BELL,
        Kind::GoOn => &icons::HISTORY,
        Kind::Habit => &icons::ROUTINE,
        Kind::Idea => &icons::SPARK,
    }
}

fn about(kind: Kind) -> &'static str {
    match kind {
        Kind::Event => "Coming up",
        Kind::GoOn => "Not finished",
        Kind::Habit => "You often ask this",
        Kind::Idea => "An idea for you",
    }
}

fn verb(act: &Act) -> &'static str {
    match act {
        Act::Ask(_) => "Do it",
        Act::Open { .. } => "Go on",
        Act::Routine(_) => "Set up",
    }
}

impl App {
    fn take_offer(&mut self, offer: Offer, tx: &mut Tx) {
        self.drop_offer(&offer.key);
        match offer.act {
            Act::Ask(ask) => self.send(ask, tx),
            Act::Open { chat, say } => {
                self.open_session(&chat, tx);
                if let Some(say) = say {
                    self.send(say, tx);
                }
            }
            Act::Routine(routine) => {
                self.open_setting(Page::Routines, tx);
                self.draft = Some(Draft::new(&routine));
            }
        }
    }

    fn drop_offer(&self, key: &str) {
        let now = chrono::Utc::now().timestamp();
        self.state.write().change_ahead(|ahead| ahead.drop(key, now));
    }
}

fn no(pal: &Pal, offer: &Offer, side: f32) -> El {
    let key = offer.key.clone();
    icon_button(pal, format!("no-{key}"), &icons::CLOSE, "Not now")
        .size(side, side)
        .radius(side / 2.0)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.drop_offer(&key);
            app.tap(tx);
        })
}

pub(super) fn list(app: &App, pal: &Pal, width: f32) -> Option<El> {
    let offers = crate::ahead::shown(&app.state.read());
    if offers.is_empty() {
        return None;
    }
    let mut list = col().key("home-offers").w(width).shrink().gap(8.0).transition(arrive()).enter_delay(0.14);
    for offer in offers.into_iter().take(ON_A_COMPUTER) {
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(3.0)
            .child(strong(offer.title.clone(), 13.5, pal.text).w_full().truncate())
            .child(label(offer.why.clone(), 12.5, pal.muted).w_full().truncate());
        let key = offer.key.clone();
        let (no, verb) = (no(pal, &offer, 32.0), verb(&offer.act));
        list = list.child(
            row()
                .key(key.clone())
                .w_full()
                .min_h(60.0)
                .pl(16.0)
                .pr(10.0)
                .py(10.0)
                .gap(14.0)
                .radius(18.0)
                .center_y()
                .fill(pal.card)
                .border(1.0, pal.border)
                .child(icon(glyph(offer.kind), 17.0).color(pal.accent).shrink())
                .child(words)
                .child(
                    row()
                        .gap(4.0)
                        .center_y()
                        .shrink()
                        .child(
                            button(pal, format!("yes-{key}"), verb, theme::Kind::Secondary)
                                .h(32.0)
                                .px(14.0)
                                .on_press(move |app: &mut App, tx: &mut Tx| app.take_offer(offer.clone(), tx)),
                        )
                        .child(no),
                ),
        );
    }
    Some(list)
}

pub(super) fn cards(app: &App, pal: &Pal) -> Vec<El> {
    let offers = crate::ahead::shown(&app.state.read());
    offers
        .into_iter()
        .take(ON_A_PHONE)
        .map(|offer| {
            let no = no(pal, &offer, 36.0).mt(3.0).mr(3.0);
            let words = col()
                .key(format!("yes-{}", offer.key))
                .role("button")
                .label(format!("{}. {}", offer.title, offer.why))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .pl(13.0)
                .py(13.0)
                .gap(5.0)
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(icon(glyph(offer.kind), 16.0).color(pal.accent).shrink())
                        .child(label(about(offer.kind), 12.0, pal.muted).truncate().min_w(0.0)),
                )
                .child(strong(offer.title.clone(), 13.5, pal.text).w_full().truncate())
                .child(label(offer.why.clone(), 12.0, pal.muted).w_full().truncate());
            row()
                .key(offer.key.clone())
                .w(268.0)
                .h(92.0)
                .shrink()
                .items_start()
                .radius(20.0)
                .fill(pal.card)
                .border(1.0, pal.border)
                .child(words.on_press(move |app: &mut App, tx: &mut Tx| app.take_offer(offer.clone(), tx)))
                .child(no)
        })
        .collect()
}
