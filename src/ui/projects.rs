use std::path::PathBuf;
use std::time::{Duration, Instant};

use rune::{El, FileDialogOptions, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, TextArea};

use super::settings::rows::{card, group, leads, named};
use super::theme::{Kind, Pal, button, entry, field, icon_button, label};
use super::{App, Attached, MOBILE, Sheet, icons};
use crate::projects::File;

const PAUSE: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Page {
    name: TextEdit,
    notes: TextEdit,
    of: Option<String>,
    typed: Option<Instant>,
    sure: bool,
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, name: &str) -> El {
    if name.is_empty() {
        return start(app, pal, kit);
    }
    let page = &app.project;
    let changed = page.name.text.trim() != name && !page.name.text.trim().is_empty();
    let title = entry(&page.name, "Project name")
        .on_edit(|app: &mut App| &mut app.project.name)
        .on_submit(|app: &mut App, tx| app.rename_project(tx))
        .build(kit)
        .key("project-name");
    let save = changed.then(|| {
        button(pal, "project-rename", "Save", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.rename_project(tx))
    });
    let notes = TextArea::new(&page.notes)
        .placeholder("Answer in short points. Use metric units. Prices are in euros.")
        .label("Instructions")
        .auto_grow(4, 10)
        .on_edit(|app: &mut App| &mut app.project.notes)
        .on_change(|app: &mut App, tx| {
            app.project.typed = Some(Instant::now());
            tx.wake_after(PAUSE);
        })
        .build(kit)
        .key("project-notes");
    let (chat, gone) = (name.to_string(), name.to_string());
    let remove = if page.sure {
        leads(pal, "Tap again to remove it", "Its instructions and files are deleted. Its chats are kept")
    } else {
        leads(pal, "Remove this project", "Its chats are kept")
    };
    col()
        .w_full()
        .gap(18.0)
        .child(
            button(pal, "project-chat", "New chat in this project", Kind::Primary)
                .w_full()
                .h(44.0)
                .radius(22.0)
                .on_press(move |app: &mut App, tx: &mut Tx| app.chat_in(&chat, tx)),
        )
        .child(named(
            pal,
            "Name",
            row().w_full().gap(8.0).center_y().child(field(pal, &page.name, title).grow(1.0).min_w(0.0)).children(save),
        ))
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(named(pal, "Instructions", field(pal, &page.notes, notes).w_full().px(16.0).min_h(104.0)))
                .child(label("Orryn follows these in every chat of this project.", 12.5, pal.muted).w_full().wrap().px(4.0)),
        )
        .child(files(app, pal, name))
        .child(card(pal, [remove.on_press(move |app: &mut App, tx: &mut Tx| app.remove_project(&gone, tx))]))
}

fn start(app: &App, pal: &Pal, kit: &Kit) -> El {
    let title = entry(&app.project.name, "Project name")
        .on_edit(|app: &mut App| &mut app.project.name)
        .on_submit(|app: &mut App, tx| app.start_project(tx))
        .build(kit)
        .key("project-name");
    col()
        .w_full()
        .gap(16.0)
        .child(
            label(
                "A project keeps its chats together and has its own instructions and files, so you never have to explain them again.",
                13.5,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        )
        .child(field(pal, &app.project.name, title).w_full())
        .child(
            button(pal, "project-start", "Create", Kind::Primary)
                .w_full()
                .h(44.0)
                .radius(22.0)
                .on_press(|app: &mut App, tx: &mut Tx| app.start_project(tx)),
        )
}

fn files(app: &App, pal: &Pal, name: &str) -> El {
    let state = app.state.read();
    let files = state.project(name).map(|project| project.files.as_slice()).unwrap_or_default();
    let mut rows: Vec<El> = files.iter().map(|file| paper(pal, name, file)).collect();
    let to = name.to_string();
    rows.push(
        leads(pal, "Add files", if MOBILE { "Documents, notes or code" } else { "Documents, notes or code. Or drop them here" })
            .on_press(move |app: &mut App, tx: &mut Tx| app.pick_papers(&to, tx)),
    );
    group(pal, "Files", "Orryn reads the parts that fit each question. Files are kept encrypted on this device.", rows)
}

fn paper(pal: &Pal, project: &str, file: &File) -> El {
    let (project, id) = (project.to_string(), file.id.clone());
    row()
        .key(format!("paper-{}", file.id))
        .w_full()
        .min_h(52.0)
        .pl(16.0)
        .pr(8.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(icon(&icons::FILE, 17.0).color(pal.accent).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(file.name.clone(), 14.0, pal.text).w_full().truncate())
                .child(label(file.pages(), 12.0, pal.muted)),
        )
        .child(
            icon_button(pal, format!("paper-off-{}", file.id), &icons::CLOSE, "Remove this file").on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.state.write().change_project(&project, |project| project.files.retain(|file| file.id != id));
                    app.tap(tx);
                },
            ),
        )
}

pub fn chip(app: &App, pal: &Pal) -> Option<El> {
    let state = app.state.read();
    let name = app.chat.place(&state)?;
    let about = state.project(&name).map(|project| project.summary()).unwrap_or_default();
    let open = name.clone();
    Some(
        row()
            .key("chat-project")
            .role("button")
            .label(format!("Project {name}"))
            .focusable(true)
            .h(36.0)
            .px(13.0)
            .gap(8.0)
            .radius(18.0)
            .center_y()
            .shrink()
            .fill(pal.accent_soft)
            .press_scale(0.97)
            .on_press(move |app: &mut App| app.open_project(&open))
            .child(icon(&icons::FOLDER, 15.0).color(pal.accent).shrink())
            .child(label(name, 13.0, pal.text).truncate().min_w(0.0).max_w(200.0))
            .children((!about.is_empty()).then(|| label(about, 12.5, pal.secondary).shrink())),
    )
}

impl App {
    pub fn open_project(&mut self, name: &str) {
        self.keep_notes(true);
        let notes = self.state.read().project(name).map(|project| project.instructions.clone()).unwrap_or_default();
        self.project = Page {
            name: TextEdit::new(name),
            notes: TextEdit::new(notes),
            of: (!name.is_empty()).then(|| name.to_string()),
            ..Page::default()
        };
        self.sheet = Some(Sheet::Project(name.to_string()));
    }

    pub fn new_project(&mut self, tx: &mut Tx) {
        self.open_project("");
        tx.focus("project-name", false);
    }

    fn start_project(&mut self, tx: &mut Tx) {
        let name = self.project.name.text.clone();
        let made = self.state.write().add_project(&name);
        if let Some(name) = made {
            tx.blur();
            self.open_project(&name);
            self.tap(tx);
        }
    }

    fn rename_project(&mut self, tx: &mut Tx) {
        let Some(from) = self.project.of.clone() else {
            return;
        };
        self.keep_notes(true);
        let to = self.project.name.text.clone();
        let now = self.state.write().change_folder(&from, Some(&to));
        let Some(now) = now else {
            return;
        };
        if self.chat.project.as_deref() == Some(&from) {
            self.chat.project = Some(now.clone());
        }
        tx.blur();
        self.open_project(&now);
        self.tap(tx);
    }

    fn remove_project(&mut self, name: &str, tx: &mut Tx) {
        let plain = self.state.read().project(name).is_none_or(|project| project.plain()) && self.project.notes.text.trim().is_empty();
        if !plain && !std::mem::replace(&mut self.project.sure, true) {
            return self.tap(tx);
        }
        self.project = Page::default();
        self.sheet = None;
        self.state.write().change_folder(name, None);
        if self.chat.project.as_deref() == Some(name) {
            self.chat.project = None;
        }
        self.say("Project removed. Its chats are still here", tx);
    }

    fn chat_in(&mut self, name: &str, tx: &mut Tx) {
        self.keep_notes(true);
        self.new_chat(tx);
        self.chat.project = Some(name.to_string());
        if !MOBILE {
            tx.focus("composer", false);
        }
    }

    pub(super) fn open_page(&self) -> Option<String> {
        match &self.sheet {
            Some(Sheet::Project(name)) if !name.is_empty() => Some(name.clone()),
            _ => None,
        }
    }

    pub(super) fn keep_notes(&mut self, now: bool) -> bool {
        let open = self.project.of.is_some() && self.open_page() == self.project.of;
        if self.project.typed.is_none_or(|at| open && !now && at.elapsed() < PAUSE) {
            return false;
        }
        self.project.typed = None;
        if let Some(name) = &self.project.of {
            self.state.write().change_project(name, |project| project.instruct(&self.project.notes.text));
        }
        true
    }

    fn pick_papers(&mut self, project: &str, tx: &mut Tx) {
        let to = project.to_string();
        let options = FileDialogOptions { title: "Add files to this project".into(), ..Default::default() };
        if MOBILE {
            tx.pick_files(options, move |app: &mut App, answer, tx| match answer {
                Ok(files) => {
                    for file in files.into_iter().flatten() {
                        app.read_paper(&to, file.name().to_string(), tx, move || {
                            let from = file.reader().map_err(|e| format!("Could not read that file: {e}"))?;
                            crate::documents::receive(file.name(), from)
                        });
                    }
                }
                Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
            });
            return;
        }
        tx.open_files(options, move |app: &mut App, answer, tx| match answer {
            Ok(paths) => app.add_papers(&to, paths.unwrap_or_default(), tx),
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    pub(super) fn add_papers(&mut self, project: &str, paths: Vec<PathBuf>, tx: &mut Tx) {
        for path in paths {
            let name = path.file_name().map_or_else(|| "file".into(), |name| name.to_string_lossy().into_owned());
            self.read_paper(project, name, tx, move || crate::documents::attached(&path));
        }
    }

    pub(super) fn keep_paper(&mut self, project: &str, name: &str, found: Attached, tx: &mut Tx) {
        let text = match found {
            Attached::Text(text) => text,
            Attached::Photo(_) => {
                return self.say("A project keeps documents and text. Attach photos in the chat", tx);
            }
        };
        crate::meaning::shared().read_ahead(&text);
        let added = self.state.write().change_project(project, |project| project.add(File::new(name, &text)));
        match added {
            Ok(()) => self.say(format!("{name} added to {project}"), tx),
            Err(why) => self.say(why, tx),
        }
    }
}
