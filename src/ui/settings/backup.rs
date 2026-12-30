use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rune::{El, FileDialogOptions, FileHandle, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::theme::{Kind, Pal, button, entry, field, label};
use super::super::{App, icons};
use super::rows::{group, line};
use crate::backup::{self, EXTENSION, SHORTEST};

#[derive(Default)]
pub struct Safe {
    pub password: TextEdit,
    pub again: TextEdit,
    pub unlock: TextEdit,
    pub file: Option<FileHandle>,
    busy: Arc<AtomicBool>,
}

fn problem(password: &str, again: &str) -> Option<String> {
    if password.chars().count() < SHORTEST {
        Some(format!("Use at least {SHORTEST} characters"))
    } else if password != again {
        Some("The two passwords are not the same".into())
    } else {
        None
    }
}

impl App {
    fn working(&self) -> bool {
        self.safe.busy.load(Ordering::Acquire)
    }

    fn work(&self, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
        let busy = self.safe.busy.clone();
        busy.store(true, Ordering::Release);
        self.background(move || {
            let (Ok(words) | Err(words)) = job();
            busy.store(false, Ordering::Release);
            (words, None)
        });
    }

    fn save_backup(&mut self, tx: &mut Tx) {
        if let Some(problem) = problem(&self.safe.password.text, &self.safe.again.text) {
            return self.say(problem, tx);
        }
        self.chat.persist(&self.state);
        let options = FileDialogOptions {
            title: "Save your backup".into(),
            file_name: Some(format!("Orryn {}.{EXTENSION}", chrono::Local::now().format("%Y-%m-%d"))),
            ..Default::default()
        };
        tx.pick_save_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let password = std::mem::take(&mut app.safe.password.text);
                app.safe.password.clear();
                app.safe.again.clear();
                let state = app.state.clone();
                app.say("Locking your backup…", tx);
                app.work(move || {
                    let sealed = backup::seal(&backup::gather(&state), &password)?;
                    file.write_bytes(&sealed).map_err(|e| format!("Could not save the backup: {e}"))?;
                    let now = chrono::Utc::now().timestamp_millis();
                    state.write().change_nudges(|nudges| nudges.backed_up_at = now);
                    Ok("Backup saved. Keep the password safe".into())
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the save dialog: {error}"), tx),
        });
    }

    fn choose_backup(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose an Orryn backup".into(), ..Default::default() };
        tx.pick_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                app.safe.file = Some(file);
                app.safe.unlock.clear();
                tx.focus("backup-unlock", false);
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    fn restore_backup(&mut self, tx: &mut Tx) {
        if self.safe.unlock.text.is_empty() || self.working() {
            return;
        }
        let Some(file) = self.safe.file.clone() else {
            return;
        };
        let (password, state) = (self.safe.unlock.text.clone(), self.state.clone());
        self.chat.persist(&self.state);
        self.safe.unlock.clear();
        self.say("Opening your backup…", tx);
        self.work(move || {
            let sealed = file.read_bytes().map_err(|e| format!("Could not read that file: {e}"))?;
            let added = backup::restore(backup::open(&sealed, &password)?, &state)?;
            crate::meaning::shared().learn(&state);
            crate::mcp::greet(&state);
            Ok(added.words())
        });
    }
}

fn secret(
    pal: &Pal,
    kit: &Kit,
    key: &'static str,
    edit: &TextEdit,
    hint: &str,
    at: fn(&mut App) -> &mut TextEdit,
    done: fn(&mut App, &mut Tx),
) -> El {
    field(pal, edit, entry(edit, hint).secure().on_edit(at).on_submit(done).build(kit).key(key)).w_full()
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let safe = &app.safe;
    let busy = app.working();
    let fault = problem(&safe.password.text, &safe.again.text);
    let hint = match (&fault, safe.password.text.is_empty() || safe.again.text.is_empty()) {
        (Some(fault), false) => fault.clone(),
        _ => "Nobody can open the backup without this password, not even us".into(),
    };
    let ready = fault.is_none() && !busy;
    let last = chrono::DateTime::from_timestamp_millis(app.state.read().nudges.backed_up_at)
        .filter(|at| at.timestamp() > 0)
        .map(|at| format!("Last saved on {}", at.with_timezone(&chrono::Local).format("%-d %B %Y")))
        .unwrap_or_default();
    let save = col()
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .child(label("Choose a password", 14.0, pal.text))
        .child(secret(pal, kit, "backup-password", &safe.password, "Password", |app| &mut app.safe.password, |_, tx| {
            tx.focus("backup-again", false)
        }))
        .child(secret(pal, kit, "backup-again", &safe.again, "The same password again", |app| &mut app.safe.again, |app, tx| {
            app.save_backup(tx)
        }))
        .child(label(hint, 12.5, pal.muted).w_full().wrap())
        .child(row().child(
            button(pal, "backup-save", "Save a backup", if ready { Kind::Primary } else { Kind::Secondary })
                .on_press(|app: &mut App, tx: &mut Tx| app.save_backup(tx)),
        ));
    let mut back = vec![line(
        pal,
        safe.file.as_ref().map_or("A backup file".to_string(), |file| file.name().to_string()),
        if safe.file.is_some() { "" } else { "It adds to what you have. Newer chats here stay as they are" },
        button(pal, "backup-choose", if safe.file.is_some() { "Change" } else { "Choose" }, Kind::Secondary)
            .on_press(|app: &mut App, tx: &mut Tx| app.choose_backup(tx)),
    )];
    if safe.file.is_some() {
        let ready = !safe.unlock.text.is_empty() && !busy;
        back.push(
            col()
                .w_full()
                .padding(16.0)
                .gap(10.0)
                .child(secret(pal, kit, "backup-unlock", &safe.unlock, "Password of this backup", |app| &mut app.safe.unlock, |app, tx| {
                    app.restore_backup(tx)
                }))
                .child(row().child(
                    button(pal, "backup-restore", "Bring it back", if ready { Kind::Primary } else { Kind::Secondary })
                        .on_press(|app: &mut App, tx: &mut Tx| app.restore_backup(tx)),
                )),
        );
    }
    vec![
        row()
            .w_full()
            .gap(12.0)
            .px(4.0)
            .center_y()
            .child(icon(&icons::LOCK, 20.0).color(pal.accent).shrink())
            .child(
                label(
                    "One locked file with your chats, memories, personal details, documents, saved pages, routines, services, skills and settings. Models and sign-ins are not in it.",
                    13.5,
                    pal.secondary,
                )
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
            ),
        group(pal, "Save", &last, [save]),
        group(pal, "Bring back", "", back),
    ]
}

#[cfg(test)]
mod tests {
    use super::problem;

    #[test]
    fn a_backup_needs_a_long_enough_password_typed_twice() {
        assert!(problem("short", "short").is_some());
        assert!(problem("long enough", "long enoigh").is_some());
        assert!(problem("long enough", "long enough").is_none());
        assert!(problem("पासवर्डलंबा", "पासवर्डलंबा").is_none());
    }
}
