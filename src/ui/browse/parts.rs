use rune::{El, Tx, col, el, icon, row};

use super::super::bits;
use super::super::motion::{self, MOVE};
use super::super::theme::{self, Kind, Pal, icon_button, label, marked, strong};
use super::super::{App, icons, logo};
use crate::browse::{self, View, control, host_of};

const ADDRESS: f32 = 38.0;
const TAB: f32 = 34.0;
const TAB_MOST: f32 = 190.0;
const TAB_LEAST: f32 = 104.0;
const LINE: f32 = 2.0;
const WORK: f32 = 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hand {
    Idle,
    Orryn,
    Shared,
    Yours,
}

pub fn hand(view: &View, answering: bool) -> Hand {
    match (answering, view.held, view.yours) {
        (false, ..) => Hand::Idle,
        (true, true, _) => Hand::Yours,
        (true, false, true) => Hand::Shared,
        (true, false, false) => Hand::Orryn,
    }
}

pub fn words(view: &View, hand: Hand) -> (String, String) {
    let site = host_of(&view.url);
    match hand {
        Hand::Yours => ("The page is yours".into(), "Orryn waits until you give it back".into()),
        Hand::Shared => ("You are using the page".into(), "Orryn goes on when you stop".into()),
        _ if !view.doing.is_empty() => {
            let doing = view.doing.trim_end_matches('…');
            (doing.strip_suffix(&format!(" on {site}")).unwrap_or(doing).to_string(), site)
        }
        Hand::Orryn => ("Thinking about the next step".into(), site),
        Hand::Idle => (if view.title.is_empty() { site.clone() } else { view.title.clone() }, site),
    }
}

pub fn address(pal: &Pal, view: &View, reload: impl Fn(&mut App) + 'static) -> El {
    let site = host_of(&view.url);
    let safe = view.url.starts_with("https://");
    let title = (!view.title.is_empty() && view.title != site).then(|| label(view.title.clone(), 12.5, pal.muted).truncate().grow(1.0).min_w(0.0));
    let named = title.is_some();
    let place = strong(site.clone(), 13.0, pal.text).truncate();
    row()
        .key("browser-address")
        .label(format!("{site}, {}", view.title))
        .grow(1.0)
        .min_w(0.0)
        .h(ADDRESS)
        .pl(13.0)
        .pr(3.0)
        .gap(8.0)
        .center_y()
        .radius(ADDRESS / 2.0)
        .fill(pal.raised.alpha(0.7))
        .child(icon(if safe { &icons::LOCK } else { &icons::WEB }, 14.0).color(if safe { pal.secondary } else { pal.danger }).shrink())
        .child(if named { place.max_w(180.0) } else { place.grow(1.0).min_w(0.0) })
        .children(title)
        .child(icon_button(pal, "browser-reload", &icons::RETRY, "Reload").size(32.0, 32.0).radius(16.0).on_press(move |app: &mut App| reload(app)))
}

pub fn tabs(pal: &Pal, view: &View, width: f32) -> Option<El> {
    if view.tabs.len() < 2 {
        return None;
    }
    let share = ((width - 16.0) / view.tabs.len() as f32 - 6.0).clamp(TAB_LEAST, TAB_MOST);
    let all = view.tabs.iter().enumerate().map(|(at, name)| {
        let here = at == view.tab;
        let name = if here && !view.title.is_empty() { view.title.clone() } else { name.clone() };
        let tab = row()
            .key(format!("browser-tab{at}"))
            .role("tab")
            .label(name.clone())
            .a11y_selected(here)
            .focusable(true)
            .w(share)
            .h(TAB)
            .pl(12.0)
            .pr(if here { 2.0 } else { 12.0 })
            .gap(4.0)
            .center_y()
            .shrink()
            .radius(TAB / 2.0)
            .motion(MOVE)
            .press_scale(0.97)
            .child(if here { strong(name, 12.5, pal.text) } else { label(name, 12.5, pal.muted) }.truncate().grow(1.0).min_w(0.0));
        if here {
            tab.fill(pal.raised).child(
                icon_button(pal, format!("browser-tab{at}-close"), &icons::CLOSE, "Close tab").size(30.0, 30.0).radius(15.0).on_press(move |app: &mut App| {
                    yield_page(app);
                    browse::drop_tab(at);
                }),
            )
        } else {
            tab.hover(pal.raised.alpha(0.5)).on_press(move |app: &mut App| {
                yield_page(app);
                browse::turn(at);
            })
        }
    });
    Some(
        row()
            .key("browser-tabs")
            .role("tablist")
            .w_full()
            .h(TAB + 8.0)
            .shrink()
            .px(8.0)
            .gap(6.0)
            .scroll_x()
            .transition(motion::unfold())
            .children(all),
    )
}

fn yield_page(app: &App) {
    if super::answering(app) {
        control::take_over(true);
    }
}

pub fn line(pal: &Pal, width: f32, busy: bool) -> El {
    let under = el().w_full().h(1.0).fill(pal.border.alpha(0.7));
    col().w_full().h(LINE).pt(LINE - 1.0).shrink().child(under).children(busy.then(|| bits::sweep(pal, "browser-line", width, LINE).absolute(0.0, 0.0)))
}

pub fn work(pal: &Pal, view: &View, hand: Hand) -> Option<El> {
    if hand == Hand::Idle {
        return None;
    }
    let (about, under) = words(view, hand);
    let (mark, turn): (El, El) = if hand == Hand::Yours {
        (
            row().size(32.0, 32.0).radius(16.0).center().shrink().fill(pal.raised).child(icon(&icons::PAUSE, 16.0).color(pal.secondary)),
            marked(pal, "browser-give", &icons::PLAY, "Let Orryn go on", Kind::Primary).on_press(|_: &mut App| control::take_over(false)),
        )
    } else {
        (
            row().size(32.0, 32.0).radius(16.0).center().shrink().fill(pal.accent_soft).child(logo::mark(pal, "browser-work-mark", 18.0, hand == Hand::Orryn)),
            theme::button(pal, "browser-take", "Take over", Kind::Secondary).on_press(|_: &mut App| control::take_over(true)),
        )
    };
    Some(
        row()
            .key("browser-work")
            .role("status")
            .label(format!("{about}. {under}"))
            .w_full()
            .h(WORK)
            .shrink()
            .pl(12.0)
            .pr(10.0)
            .gap(12.0)
            .center_y()
            .transition(motion::arrive())
            .child(mark)
            .child(told(pal, &about, &under))
            .child(turn),
    )
}

pub fn told(pal: &Pal, about: &str, under: &str) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(strong(about, 13.5, pal.text).truncate().min_w(0.0))
        .child(label(under, 12.0, pal.muted).truncate().min_w(0.0))
}

pub fn open(pal: &Pal, view: &View, hand: Hand, show: impl Fn(&mut App, &mut Tx) + 'static, close: impl Fn(&mut App) + 'static) -> El {
    let (about, site) = words(view, hand);
    let (name, under) = match hand {
        Hand::Idle => (about, site),
        _ => (if view.title.is_empty() { host_of(&view.url) } else { view.title.clone() }, about),
    };
    row()
        .key("browser-strip")
        .role("button")
        .label(format!("Show the page. {name}. {under}"))
        .focusable(true)
        .w_full()
        .h(WORK)
        .shrink()
        .pl(12.0)
        .pr(6.0)
        .gap(12.0)
        .center_y()
        .radius(20.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .press_scale(0.985)
        .transition(motion::arrive())
        .child(row().size(36.0, 36.0).radius(12.0).center().shrink().fill(pal.accent_soft).child(logo::mark(pal, "browser-mark", 18.0, hand == Hand::Orryn)))
        .child(told(pal, &name, &under))
        .child(row().h(34.0).px(14.0).radius(17.0).center().shrink().fill(pal.accent_soft).child(strong("Show page", 12.5, pal.accent)))
        .child(icon_button(pal, "browser-strip-close", &icons::CLOSE, "Close page").on_press(move |app: &mut App| close(app)))
        .on_press(show)
}

#[cfg(test)]
mod tests {
    use super::{Hand, hand, words};
    use crate::browse::View;

    fn view(held: bool, yours: bool, doing: &str) -> View {
        View { live: true, held, yours, doing: doing.into(), url: "https://www.trams.example/28".into(), title: "Tram 28".into(), ..View::default() }
    }

    #[test]
    fn the_bar_says_who_has_the_page() {
        assert_eq!(hand(&view(true, true, ""), false), Hand::Idle, "nothing to give back when Orryn is not at work");
        assert_eq!(hand(&view(true, true, "Pressing"), true), Hand::Yours);
        assert_eq!(hand(&view(false, true, "Pressing"), true), Hand::Shared);
        assert_eq!(hand(&view(false, false, ""), true), Hand::Orryn);
    }

    #[test]
    fn the_bar_always_has_words() {
        for (held, yours, doing) in [(true, true, ""), (false, true, ""), (false, false, ""), (false, false, "Filling in the form")] {
            for answering in [true, false] {
                let view = view(held, yours, doing);
                let (about, under) = words(&view, hand(&view, answering));
                assert!(!about.is_empty() && !under.is_empty());
            }
        }
        let busy = view(false, false, "Filling in the form on trams.example…");
        assert_eq!(words(&busy, Hand::Orryn).0, "Filling in the form");
        assert_eq!(words(&view(true, true, "Pressing"), Hand::Yours).0, "The page is yours");
    }
}
