use std::sync::Arc;

use parking_lot::Mutex;
use rune::{FileDialogOptions, Tx};

use super::{App, settings::Page, viewer};
use crate::genui::Picture;
use crate::personal::intake::{self, is_pdf};
use crate::personal::papers::PAGES;
use crate::personal::Copy;
use crate::state::SharedState;

type Shown = Result<(String, Vec<Picture>), String>;

#[derive(Default)]
pub struct Desk {
    shown: Arc<Mutex<Option<Shown>>>,
}

fn pictures(title: &str, copies: &[Copy], state: &SharedState) -> Result<Vec<Picture>, String> {
    let mut all = Vec::new();
    for copy in copies {
        let bytes = state.read().copy_of(copy)?;
        let pages = if is_pdf(&bytes) { crate::platform::scans::pages(&bytes, PAGES)? } else { vec![bytes] };
        all.extend(pages.into_iter().enumerate().map(|(at, bytes)| Picture {
            id: format!("{}-{at}", copy.id),
            title: title.to_string(),
            page_url: String::new(),
            bytes,
        }));
    }
    Ok(all)
}

impl App {
    pub fn open_paper(&mut self, id: &str, tx: &mut Tx) {
        let found = {
            let state = self.state.read();
            let title = state.personal.titles().into_iter().find(|(known, _)| known == id).map(|(_, title)| title);
            state.personal.paper(id).map(|paper| paper.copies.clone()).zip(title)
        };
        let Some((copies, title)) = found else {
            return self.say("That document is not saved on this device", tx);
        };
        if copies.is_empty() {
            return self.say(format!("{title} has no scan yet"), tx);
        }
        let (id, state, shown, wake) = (id.to_string(), self.state.clone(), self.desk.shown.clone(), self.wake());
        std::thread::spawn(move || {
            *shown.lock() = Some(pictures(&title, &copies, &state).map(|all| (id, all)));
            wake();
        });
    }

    pub fn watch_desk(&mut self, tx: &mut Tx) -> bool {
        if let Some(id) = crate::personal::desk::wanted() {
            self.open_paper(&id, tx);
        }
        let Some(shown) = self.desk.shown.lock().take() else {
            return false;
        };
        match shown {
            Ok((id, pictures)) => {
                self.viewer = Some(viewer::Viewer::of_paper(pictures, id));
                tx.blur();
            }
            Err(problem) => self.say(problem, tx),
        }
        true
    }

    pub fn save_copy(&mut self, id: &str, page: &str, tx: &mut Tx) {
        let copy = {
            let state = self.state.read();
            let paper = state.personal.paper(id);
            paper.and_then(|paper| paper.copies.iter().find(|copy| page.starts_with(&copy.id)).cloned())
        };
        let Some(copy) = copy else {
            return;
        };
        let options = FileDialogOptions {
            title: "Save a copy of this document".into(),
            file_name: Some(copy.name.clone()),
            ..Default::default()
        };
        tx.pick_save_file(options, move |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let bytes = app.state.read().copy_of(&copy);
                app.background(move || {
                    let saved = bytes.and_then(|bytes| file.write_bytes(&bytes).map_err(|e| format!("Could not save the copy: {e}")));
                    (saved.err().unwrap_or_else(|| "Copy saved. This one is not encrypted".into()), None)
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the save dialog: {error}"), tx),
        });
    }

    pub fn keep_file(&mut self, path: &str, tx: &mut Tx) {
        self.open_setting(Page::Personalize, tx);
        let (path, known) = (path.to_string(), self.state.read().personal.names());
        self.read_scan(move || {
            let found = crate::files::locate(&path)?;
            let name = found.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let file = std::fs::File::open(&found).map_err(|e| format!("Could not read that file: {e}"))?;
            intake::take(&name, file, &known)
        });
    }
}
