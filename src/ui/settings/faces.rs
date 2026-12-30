use std::sync::Arc;

use parking_lot::Mutex;
use rune::{El, FileDialogOptions, Tx, el, icon, row};

use super::super::theme::{Pal, strong};
use super::super::{App, icons, viewer::Viewer};
use crate::personal::about::{ME, initials};
use crate::personal::{Person, Profile};
use crate::photo;

type Got = (String, Result<Arc<[u8]>, String>);

pub type Arrived = Arc<Mutex<Vec<Got>>>;

#[derive(Clone, Default)]
pub struct Face {
    pub mark: String,
    pub name: String,
    pub photo: Arc<[u8]>,
}

impl From<&Profile> for Face {
    fn from(profile: &Profile) -> Self {
        Self { mark: format!("{ME}-{}", profile.changed_at), name: profile.name.clone(), photo: profile.photo.clone() }
    }
}

impl From<&Person> for Face {
    fn from(person: &Person) -> Self {
        Self { mark: format!("{}-{}", person.id, person.changed_at), name: person.name.clone(), photo: person.photo.clone() }
    }
}

impl Face {
    pub fn blank(&self) -> bool {
        self.photo.is_empty()
    }

    pub fn change(&mut self, photo: Arc<[u8]>) {
        self.mark = uuid::Uuid::new_v4().to_string();
        self.photo = photo;
    }

    pub fn draw(&self, app: &App, pal: &Pal, size: f32) -> El {
        let round = size / 2.0;
        let image = (!self.blank()).then(|| app.picture(&format!("face-{}-{}", self.mark, self.photo.len()), &self.photo)).flatten();
        if let Some(image) = image.filter(|image| image.size().is_some()) {
            return el().pixels(image.pixels()).size(size, size).clip_rounded(round).shrink();
        }
        let letters = initials(&self.name);
        let inside = if letters.is_empty() {
            icon(&icons::PERSON, size * 0.46).color(pal.accent)
        } else {
            strong(letters, size * 0.34, pal.accent)
        };
        row().size(size, size).radius(round).center().shrink().fill(pal.accent_soft).child(inside)
    }

    pub fn opens(&self, app: &App, pal: &Pal, key: &str, size: f32) -> El {
        let whose = if self.name.is_empty() { "your photo".to_string() } else { format!("the photo of {}", self.name) };
        let shown = self.clone();
        row()
            .key(key.to_string())
            .role("button")
            .label(format!("See {whose}"))
            .help("See the photo")
            .focusable(true)
            .shrink()
            .radius(size / 2.0)
            .press_scale(0.94)
            .on_press(move |app: &mut App, tx: &mut Tx| app.see_face(&shown, tx))
            .child(self.draw(app, pal, size))
    }
}

impl App {
    fn see_face(&mut self, face: &Face, tx: &mut Tx) {
        let name = if face.name.is_empty() { "You".to_string() } else { face.name.clone() };
        self.viewer = Some(Viewer::of_face(photo::attached(name, face.photo.clone())));
        tx.blur();
        self.tap(tx);
    }

    pub fn pick_face(&mut self, whose: String, tx: &mut Tx) {
        let title = if whose == ME { "Choose a photo of you" } else { "Choose a photo of this person" };
        let options = FileDialogOptions { title: title.into(), ..Default::default() };
        tx.pick_file(options, move |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let (faces, wake) = (app.personal.faces.clone(), app.wake());
                std::thread::spawn(move || {
                    let read = file.read_bytes().map_err(|e| format!("Could not read that photo: {e}"));
                    faces.lock().push((whose, read.and_then(|bytes| photo::portrait(&bytes))));
                    wake();
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    pub fn change_face(&mut self, photo: Arc<[u8]>, tx: &mut Tx) {
        let kept = self.state.write().change_profile(|profile| profile.photo = photo);
        crate::link::share::hurry();
        match kept {
            Ok(()) => self.tap(tx),
            Err(problem) => self.say(problem, tx),
        }
    }

    pub fn faces_arrived(&mut self, tx: &mut Tx) -> bool {
        let arrived = std::mem::take(&mut *self.personal.faces.lock());
        let any = !arrived.is_empty();
        for (whose, photo) in arrived {
            match photo {
                Ok(photo) if whose == ME => self.change_face(photo, tx),
                Ok(photo) => {
                    if let Some(form) = self.personal.person.as_mut().filter(|form| form.id == whose) {
                        form.face.change(photo);
                    }
                }
                Err(problem) => self.say(problem, tx),
            }
        }
        any
    }
}
