use std::sync::atomic::Ordering;

use rune::{ChromeInsets, El, LoginItemStatus, Transition, Tx, col, el, row};

use super::theme::{Pal, display, label, strong};
use super::{App, Notice, Tab, logo};
use crate::update::Phase;

fn registered(status: LoginItemStatus) -> bool {
    matches!(
        status,
        LoginItemStatus::Enabled | LoginItemStatus::RequiresApproval
    )
}

impl App {
    pub(super) fn read_login(&self) {
        let (login, wake) = (self.login.clone(), self.wake());
        std::thread::spawn(move || {
            login.store(registered(rune::login_item_status()), Ordering::Relaxed);
            wake();
        });
    }

    pub(super) fn toggle_login(&mut self, tx: &mut Tx) {
        self.tap(tx);
        let (login, notices, wake) = (self.login.clone(), self.notices.clone(), self.wake());
        std::thread::spawn(move || {
            let wanted = !login.load(Ordering::Relaxed);
            let message = match rune::set_login_item(wanted) {
                Ok(status) => {
                    login.store(registered(status), Ordering::Relaxed);
                    match status {
                        LoginItemStatus::RequiresApproval => {
                            "Allow Orryn in your system's login items"
                        }
                        LoginItemStatus::Enabled => "Orryn will open when you sign in",
                        _ if wanted => "This computer would not add Orryn to login items",
                        _ => "Orryn will not open when you sign in",
                    }
                }
                Err(_) => "Could not change the login setting",
            };
            notices.lock().push(Notice {
                message: message.into(),
                permissions: None,
            });
            wake();
        });
    }

    pub(super) fn update_action(&mut self, tx: &mut Tx) {
        match self.update.phase() {
            Phase::Available(_) => self.update.install(self.wake()),
            Phase::Ready(_) if self.chat.pending() => {
                self.say("Restart after this reply finishes", tx);
            }
            Phase::Ready(_) => tx.relaunch(),
            _ => self.update.check(false, self.wake()),
        }
    }

    pub fn check_updates(&mut self, tx: &mut Tx) {
        self.go(Tab::Settings, tx);
        self.update.check(false, self.wake());
    }
}

fn update_pill(app: &App, pal: &Pal) -> Option<El> {
    let text = match app.update.phase() {
        Phase::Available(version) => format!("Update to {version}"),
        Phase::Downloading(_, percent) => format!("Downloading {percent}%"),
        Phase::Installing(_) => "Installing".to_string(),
        Phase::Ready(_) => "Restart to update".to_string(),
        _ => return None,
    };
    Some(
        row()
            .key("update-pill")
            .role("button")
            .label(text.clone())
            .focusable(true)
            .h(26.0)
            .px(12.0)
            .radius(13.0)
            .shrink()
            .center_y()
            .fill(pal.accent_soft)
            .press_scale(0.97)
            .on_press(|app: &mut App, tx: &mut Tx| app.update_action(tx))
            .child(strong(text, 12.0, pal.accent)),
    )
}

pub(super) fn title_bar(app: &App, pal: &Pal, chrome: ChromeInsets) -> El {
    let mut bar = row()
        .key("title-bar")
        .w_full()
        .h(chrome.height)
        .shrink()
        .center_y()
        .pl(chrome.leading.max(12.0))
        .pr(chrome.trailing.max(0.0) + 10.0)
        .window_drag()
        .child(
            row()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(label(app.tab.title(), 12.5, pal.muted)),
        )
        .child(el().grow(1.0));
    if let Some(pill) = update_pill(app, pal) {
        bar = bar.child(pill);
    }
    bar
}

pub(super) fn splash(pal: &Pal) -> El {
    col()
        .key("splash")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .gap(18.0)
        .fill(pal.bg)
        .window_drag()
        .transition(Transition::asymmetric(
            Transition::none(),
            Transition::opacity(),
        ))
        .on_press(|app: &mut App| app.splash = None)
        .child(logo::mark(pal, "splash-mark", 84.0, true))
        .child(display("Orryn", 34.0, pal.text))
        .child(label("Your private AI, on this device", 13.0, pal.muted))
}
