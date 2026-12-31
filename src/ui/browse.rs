use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use rune::{El, NativeView, Tx, col, el, row};

use super::theme::{Pal, icon_button, label, pill, strong};
use super::{App, MOBILE, Tab, icons, logo, motion};
use crate::browse::{self, View, host, host_of};

const HEAD: f32 = 48.0;
const STRIP: f32 = 52.0;
const CHAT: f32 = 520.0;
const PAGE: f32 = 380.0;
const WIDEST: f32 = 920.0;
const NARROW: f32 = 420.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    None,
    Strip,
    Beside(f32),
    Over,
}

#[derive(Default)]
pub struct Browser {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    desk: desk::Desk,
    slot: NativeView,
    seen: Option<(bool, Option<bool>, bool, String, String, String)>,
    frame: Option<[f32; 4]>,
    placed: Mutex<Option<[f32; 4]>>,
    over: AtomicBool,
}

impl Browser {
    fn started(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return self.desk.started();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        true
    }

    pub fn sync(&mut self, tx: &mut Tx) -> bool {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.desk.serve(&self.slot, tx);
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let _ = tx;
        let now = browse::view();
        let now = Some((
            now.live, now.shown, now.busy, now.url, now.title, now.doing,
        ));
        if self.seen == now {
            return false;
        }
        self.seen = now;
        true
    }

    pub fn tuck(&self) -> bool {
        let over = browse::view().live && self.over.load(Ordering::Relaxed);
        if over {
            show(false);
        }
        over
    }

    pub fn arrange(&self, shown: bool) {
        if !MOBILE {
            return;
        }
        let wanted = self.frame.filter(|_| shown);
        let mut placed = self.placed.lock();
        if *placed != wanted {
            *placed = wanted;
            #[cfg(target_os = "android")]
            host::place(wanted);
        }
    }
}

pub fn place(app: &App, width: f32, split: bool) -> Place {
    let view = browse::view();
    if !view.live || app.tab != Tab::Chat {
        return Place::None;
    }
    let asking = app.chat.messages.last().is_some_and(|message| message.streaming && message.ask.is_some());
    let ready = app.frozen || app.browser.started();
    let place = fit(width, split, ready, view.shown, asking);
    app.browser.over.store(place == Place::Over, Ordering::Relaxed);
    place
}

fn fit(width: f32, split: bool, started: bool, shown: Option<bool>, asking: bool) -> Place {
    let roomy = split && width >= CHAT + PAGE;
    if roomy && (!started || shown != Some(false)) {
        Place::Beside((width * 0.5).min(width - CHAT).min(WIDEST))
    } else if !started || shown == Some(true) && !asking {
        Place::Over
    } else {
        Place::Strip
    }
}

fn show(shown: bool) {
    browse::change(|view| view.shown = Some(shown));
}

pub fn covered(app: &App) -> bool {
    blocked(app) || app.pages.full_screen()
}

pub fn blocked(app: &App) -> bool {
    app.menu.is_some()
        || app.chat_menu.is_some()
        || app.sheet.is_some()
        || app.viewer.is_some()
        || app.voice.open
        || app.dropping
        || app.splash.is_some()
}

pub fn close() {
    if !browse::view().live {
        return;
    }
    browse::change(|view| *view = View::default());
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    host::order(host::Order::Close);
    #[cfg(target_os = "android")]
    host::close();
}

fn back() {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    host::order(host::Order::Back);
    #[cfg(target_os = "android")]
    host::back();
}

fn reload() {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    host::order(host::Order::Reload);
    #[cfg(target_os = "android")]
    host::reload();
}

fn names(view: &View, pal: &Pal) -> El {
    let site = host_of(&view.url);
    let title = if view.title.is_empty() {
        site.clone()
    } else {
        view.title.clone()
    };
    let under = if view.busy && !view.doing.is_empty() {
        format!("{}…", view.doing)
    } else {
        site
    };
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(strong(title, 12.5, pal.text).truncate().min_w(0.0))
        .child(label(under, 11.0, pal.muted).truncate().min_w(0.0))
}

pub fn strip(pal: &Pal) -> El {
    let view = browse::view();
    row()
        .key("browser-strip")
        .w_full()
        .h(STRIP)
        .shrink()
        .pl(14.0)
        .pr(6.0)
        .gap(10.0)
        .center_y()
        .radius(18.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .transition(motion::arrive())
        .child(logo::mark(pal, "browser-mark", 18.0, view.busy))
        .child(names(&view, pal))
        .child(pill(pal, "browser-show", "Show page", true).on_press(|_: &mut App| show(true)))
        .child(
            icon_button(pal, "browser-strip-close", &icons::CLOSE, "Close page")
                .size(40.0, 40.0)
                .on_press(|_: &mut App| close()),
        )
}

pub fn panel(app: &App, pal: &Pal, width: f32, over: bool) -> El {
    let view = browse::view();
    let mut head = row()
        .w_full()
        .h(HEAD)
        .shrink()
        .px(6.0)
        .gap(2.0)
        .center_y()
        .child(
            icon_button(pal, "browser-back", &icons::BACK, "Back").on_press(|_: &mut App| back()),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .px(6.0)
                .gap(10.0)
                .center_y()
                .child(logo::mark(pal, "browser-mark", 16.0, view.busy))
                .child(names(&view, pal)),
        );
    if width >= NARROW {
        head = head.child(
            icon_button(pal, "browser-reload", &icons::RETRY, "Reload")
                .on_press(|_: &mut App| reload()),
        );
    }
    let url = view.url.clone();
    head = head.child(
        icon_button(pal, "browser-outside", &icons::SHARE, "Open in your own browser").on_press(
            move |app: &mut App, tx: &mut Tx| app.card_action(crate::genui::GenUiAction::OpenUrl(url.clone()), tx),
        ),
    );
    let hide = if over {
        pill(pal, "browser-hide", "Back to chat", true)
    } else {
        icon_button(pal, "browser-hide", &icons::DOWN, "Hide page")
    };
    head = head.child(hide.on_press(|_: &mut App| show(false)));
    if !over || width >= NARROW {
        head = head.child(
            icon_button(pal, "browser-close", &icons::CLOSE, "Close page").on_press(|_: &mut App| close()),
        );
    }
    let mut page = el()
        .key("browser-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .label("Web page")
        .on_layout_tx(|app: &mut App, rect: [f32; 4], tx| {
            if app.browser.frame == Some(rect) {
                tx.live_only();
                return;
            }
            app.browser.frame = Some(rect);
            #[cfg(target_os = "windows")]
            app.browser.desk.resize([rect[2] * app.zoomed(), rect[3] * app.zoomed()]);
            if !MOBILE {
                tx.live_only();
            }
        });
    if !covered(app) {
        page = page.native_view(&app.browser.slot);
    }
    col()
        .key("browser-panel")
        .w_full()
        .h_full()
        .fill(pal.card)
        .transition(motion::arrive())
        .child(head)
        .child(super::theme::divider(pal))
        .child(page)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod desk;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests {
    use super::{CHAT, PAGE, Place, fit};

    #[test]
    fn a_page_never_squeezes_the_chat() {
        for width in [320, 420, 640, 760, 899, 900, 1040, 1300, 1800, 2600] {
            for shown in [None, Some(true), Some(false)] {
                for started in [true, false] {
                    if let Place::Beside(page) = fit(width as f32, true, started, shown, false) {
                        assert!(page >= PAGE && width as f32 - page >= CHAT, "{width} {page}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_window_keeps_the_chat_until_the_page_is_asked_for() {
        assert!(fit(390.0, false, true, None, false) == Place::Strip);
        assert!(fit(390.0, false, true, Some(true), false) == Place::Over);
        assert!(fit(390.0, false, true, Some(true), true) == Place::Strip, "a question to the user comes first");
        assert!(fit(1200.0, true, true, Some(false), false) == Place::Strip);
    }
}
