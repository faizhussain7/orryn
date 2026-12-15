use std::io::Read;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use rune::{
    ChromeInsets, El, FileDialogOptions, LoginItemStatus, Transition, Tx, WindowPlacement, col, el,
    row,
};

use super::theme::{Pal, display, label, strong};
use super::{App, MAX_ATTACHMENT, Notice, Sheet, Tab, chat, logo};
use crate::update::Phase;

const FRAME_FILE: &str = "window.json";
const FRAME_DELAY: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Frame {
    position: (i32, i32),
    size: (u32, u32),
    scale: f64,
}

pub fn saved_frame() -> Option<WindowPlacement> {
    let bytes = std::fs::read(crate::paths::data_dir().join(FRAME_FILE)).ok()?;
    let frame: Frame = serde_json::from_slice(&bytes).ok()?;
    Some(WindowPlacement {
        position: frame.position,
        content_size: frame.size,
        scale: frame.scale,
        ..Default::default()
    })
}

fn registered(status: LoginItemStatus) -> bool {
    matches!(
        status,
        LoginItemStatus::Enabled | LoginItemStatus::RequiresApproval
    )
}

fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|".contains(c) || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .take(60)
        .collect();
    name.trim().to_string()
}

#[derive(Default)]
pub struct Access {
    pub alerts: Option<rune_notify::Permission>,
    pub blocked: Option<Vec<&'static str>>,
}

impl App {
    pub(super) fn read_access(&self) {
        let (access, wake) = (self.access.clone(), self.wake());
        let asked = self.state.read().settings.files_asked;
        std::thread::spawn(move || {
            let (alerts, woken) = (access.clone(), wake.clone());
            rune_notify::permission(move |now| {
                alerts.lock().alerts = Some(now);
                woken();
            });
            if asked {
                let blocked = crate::files::blocked();
                access.lock().blocked = Some(blocked);
                wake();
            }
        });
    }

    pub(super) fn allow_files(&mut self, tx: &mut Tx) {
        let again = self.state.read().settings.files_asked;
        self.flip(|s| s.files_asked = true, tx);
        let (access, notices, wake) = (self.access.clone(), self.notices.clone(), self.wake());
        std::thread::spawn(move || {
            let blocked = crate::files::blocked();
            let message = if blocked.is_empty() {
                "Orryn can open your Desktop, Documents and Downloads".to_string()
            } else if again && crate::tools::open_system("files") {
                format!(
                    "Switch on {} for Orryn in the page that opened",
                    blocked.join(", ")
                )
            } else {
                format!("macOS does not let Orryn open {}", blocked.join(", "))
            };
            access.lock().blocked = Some(blocked);
            notices.lock().push(Notice {
                message,
                permissions: None,
            });
            wake();
        });
    }

    pub(super) fn allow_alerts(&mut self, tx: &mut Tx) {
        self.tap(tx);
        let (access, notices, wake) = (self.access.clone(), self.notices.clone(), self.wake());
        let refused = self.access.lock().alerts == Some(rune_notify::Permission::Denied);
        if refused {
            if !crate::tools::open_system("notifications") {
                self.say("Open your system settings to allow notifications", tx);
            }
            return;
        }
        rune_notify::request_permission(move |now| {
            access.lock().alerts = Some(now);
            notices.lock().push(Notice {
                message: if now.is_allowed() {
                    "Notifications allowed"
                } else {
                    "Notifications are off for Orryn"
                }
                .into(),
                permissions: None,
            });
            wake();
        });
    }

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

    pub fn window_placed(&mut self, placement: WindowPlacement, tx: &mut Tx) {
        if placement.maximized || placement.minimized || placement.full_screen {
            return;
        }
        let frame = Frame {
            position: placement.position,
            size: placement.content_size,
            scale: placement.scale,
        };
        self.placed = Some((frame, Instant::now() + FRAME_DELAY));
        tx.wake_after(FRAME_DELAY);
    }

    pub(super) fn save_frame(&mut self, tx: &mut Tx) {
        let Some((frame, due)) = self.placed else {
            return;
        };
        let left = due.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            tx.wake_after(left);
            return;
        }
        self.placed = None;
        if let Ok(bytes) = serde_json::to_vec(&frame) {
            let path = crate::paths::data_dir().join(FRAME_FILE);
            let _ = crate::storage::write_atomic(&path, &bytes);
        }
    }

    pub fn pick_attachment(&mut self, tx: &mut Tx) {
        if super::MOBILE {
            self.pick_document(tx);
            return;
        }
        let options = FileDialogOptions {
            title: "Attach a text file".into(),
            ..Default::default()
        };
        tx.open_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(path)) => app.attach_files(&[path], tx),
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    fn pick_document(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions::default();
        tx.pick_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let (picked, wake) = (app.picked.clone(), app.wake());
                std::thread::spawn(move || {
                    let mut bytes = Vec::new();
                    let read = file
                        .reader()
                        .and_then(|from| from.take(MAX_ATTACHMENT + 1).read_to_end(&mut bytes));
                    let text = read
                        .is_ok_and(|size| size as u64 <= MAX_ATTACHMENT)
                        .then(|| String::from_utf8(bytes).ok())
                        .flatten();
                    *picked.lock() = Some((file.name().to_string(), text));
                    wake();
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    pub fn pick_model(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Add a model file".into(),
            ..Default::default()
        }
        .filter("GGUF model", &["gguf"]);
        tx.open_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(path)) => app.attach_files(&[path], tx),
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    pub fn export_chat(&mut self, id: &str, tx: &mut Tx) {
        self.chat.persist(&self.state);
        let found = {
            let state = self.state.read();
            state.sessions.iter().find(|s| s.id == id).map(|session| {
                let text = crate::chat::transcript(
                    session.messages.iter().map(|m| (m.user, m.body.as_str())),
                );
                (session.title.clone(), text)
            })
        };
        let Some((title, text)) = found else {
            self.say("There is no chat to export yet", tx);
            return;
        };
        let options = FileDialogOptions {
            title: "Export chat".into(),
            file_name: Some(format!("{}.md", file_name(&title))),
            ..Default::default()
        }
        .filter("Markdown", &["md"]);
        tx.save_file(options, move |app: &mut App, answer, tx| match answer {
            Ok(Some(path)) => match std::fs::write(&path, &text) {
                Ok(()) => app.say("Chat exported", tx),
                Err(error) => app.say(format!("Could not save the chat: {error}"), tx),
            },
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the save dialog: {error}"), tx),
        });
    }

    pub(super) fn save_page(&mut self, title: &str, html: String, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Save page".into(),
            file_name: Some(format!("{}.html", file_name(title))),
            ..Default::default()
        }
        .filter("Web page", &["html"]);
        tx.save_file(options, move |app: &mut App, answer, tx| match answer {
            Ok(Some(path)) => match std::fs::write(&path, &html) {
                Ok(()) => app.say("Page saved", tx),
                Err(error) => app.say(format!("Could not save the page: {error}"), tx),
            },
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the save dialog: {error}"), tx),
        });
    }

    pub fn export_current(&mut self, tx: &mut Tx) {
        let id = self.chat.session_id.clone();
        self.export_chat(&id, tx);
    }

    pub fn delete_current(&mut self, tx: &mut Tx) {
        if self.chat.messages.is_empty() {
            self.say("There is no chat to delete yet", tx);
            return;
        }
        let id = self.chat.session_id.clone();
        chat::delete_chat(self, &id, tx);
    }

    pub fn show_history(&mut self) {
        self.sheet = Some(Sheet::History);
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
