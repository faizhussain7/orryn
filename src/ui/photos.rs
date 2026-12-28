use std::sync::Arc;

use rune::{ClipboardContent, El, Transition, Tx, col, el, icon, row};
use rune_kit::Kit;

use super::theme::{Kind, Pal, button, icon_button, label, strong};
use super::{App, Tab, icons};
use crate::device::human_bytes;
use crate::genui::{GenUiAction, Picture};
use crate::models::sight::Eyes;
use crate::models::{ModelCategory, ModelInfo, ModelStatus};
use crate::photo;

const THUMB: f32 = 64.0;

fn seeing(app: &App) -> Option<(ModelInfo, Eyes)> {
    let model = {
        let state = app.state.read();
        let id = state.settings.active_model.clone()?;
        if state.in_cloud().is_some() {
            let model = state.cloud_info(&id)?;
            let eyes = if model.sees { Eyes::Ready } else { Eyes::Blind };
            return Some((model, eyes));
        }
        state.find_model(&id).filter(|model| state.model_status.get(&model.id) == Some(&ModelStatus::Downloaded))?
    };
    let card = app.hub.card(&model.repo);
    let eyes = app.sight.now(&model.repo, card.as_ref().map(|card| &card.facts));
    Some((model, eyes))
}

impl App {
    pub(super) fn attach_photo(&mut self, name: String, bytes: Arc<[u8]>, tx: &mut Tx) {
        self.toast = None;
        if self.chat.photos.len() >= photo::MOST {
            return self.say(format!("Up to {} photos fit in one message", photo::MOST), tx);
        }
        self.chat.photos.push(photo::attached(name, bytes));
        self.go(Tab::Chat, tx);
        tx.focus("composer", false);
        tx.request_poll();
    }

    pub(super) fn pasted(&mut self, content: &ClipboardContent, tx: &mut Tx) -> bool {
        if !content.files().is_empty() {
            self.attach_files(content.files(), tx);
            return true;
        }
        let Some(image) = content.image().filter(|_| !content.has_plain()).cloned() else {
            return false;
        };
        self.read_attachment("Pasted picture".into(), tx, move || {
            photo::prepare(image.png()).map(crate::documents::Attached::Photo)
        });
        true
    }

    pub(super) fn unseen(&self) -> Option<&'static str> {
        if self.chat.photos.is_empty() {
            return None;
        }
        match seeing(self)?.1 {
            Eyes::Ready => None,
            Eyes::Unknown => Some("Orryn is still checking if this model can see photos"),
            Eyes::Blind => Some("This model can't see photos. Choose one that can, or remove the photo"),
            Eyes::Wanted(_) | Eyes::Failed(_) => Some("Get the photo file for this model first"),
            Eyes::Getting(_) => Some("The photo file is still downloading"),
        }
    }

    pub(super) fn watch_sight(&mut self, tx: &mut Tx) -> bool {
        if !self.frozen && !self.chat.photos.is_empty() && let Some((model, Eyes::Unknown)) = seeing(self) {
            let wake = self.wake();
            self.hub.want(&model.repo, &wake);
        }
        if self.sight.busy() {
            tx.wake_after(std::time::Duration::from_millis(250));
        }
        let changed = self.sight.changed();
        if changed {
            self.refresh_disk();
        }
        changed
    }

    fn open_eyes(&mut self, repo: &str, tx: &mut Tx) {
        let card = self.hub.card(repo);
        let Some(file) = card.and_then(|card| card.facts.eyes.clone()) else {
            return;
        };
        let wake = self.wake();
        self.sight.get(repo, &file, wake);
        self.tap(tx);
        tx.request_poll();
    }
}

fn tile(app: &App, pal: &Pal, kit: &Kit, picture: &Picture, key: &str, height: f32, widest: f32) -> El {
    let image = app.picture(&picture.id, &picture.bytes);
    match image.as_ref().and_then(|image| image.size().map(|size| (image, size))) {
        Some((image, [w, h])) => {
            let shape = w as f32 / h.max(1) as f32;
            let wide = (height * shape).min(widest);
            el().key(key).pixels(image.pixels()).size(wide, wide / shape).clip_rounded(14.0).shrink()
        }
        None => rune_kit::Skeleton::new().width(height).height(height).build(kit).key(key).fill(pal.raised),
    }
}

pub fn tray(app: &App, pal: &Pal, kit: &Kit) -> Option<El> {
    if app.chat.photos.is_empty() {
        return None;
    }
    let mut line = row().key("photos").w_full().px(6.0).pt(6.0).pb(2.0).gap(8.0).flex_wrap().items_center();
    for (at, picture) in app.chat.photos.iter().enumerate() {
        let remove = icon_button(pal, format!("photo-off-{}", picture.id), &icons::CLOSE, "Remove photo")
            .size(26.0, 26.0)
            .radius(13.0)
            .fill(pal.surface)
            .pin(None, Some(4.0), Some(4.0), None)
            .on_press(move |app: &mut App| {
                if at < app.chat.photos.len() {
                    app.chat.photos.remove(at);
                }
            });
        line = line.child(
            el().key(format!("photo-{}", picture.id))
                .shrink()
                .transition(Transition::opacity())
                .child(tile(app, pal, kit, picture, &format!("photo-pic-{}", picture.id), THUMB, THUMB * 2.0))
                .child(remove),
        );
    }
    Some(line)
}

pub fn notice(app: &App, pal: &Pal) -> Option<El> {
    let (model, eyes) = seeing(app).filter(|_| !app.chat.photos.is_empty())?;
    let missed = app.hub.missed(&model.repo);
    let (words, act) = match eyes {
        Eyes::Ready => return None,
        Eyes::Unknown if missed => (
            "Go online once so Orryn can check if this model sees photos".into(),
            Some(button(pal, "sight-again", "Check again", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                app.hub.retry();
                tx.request_poll();
            })),
        ),
        Eyes::Unknown => ("Checking if this model can see photos…".into(), None),
        Eyes::Blind => (
            "This model can't see photos".into(),
            Some(button(pal, "sight-find", "Find one that can", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                app.library.saved_only = false;
                app.library.category = ModelCategory::Photos;
                app.go(Tab::Models, tx);
            })),
        ),
        other => part(pal, &model.repo, &other, "sight")?,
    };
    Some(
        row()
            .key("sight")
            .w_full()
            .px(12.0)
            .py(6.0)
            .gap(10.0)
            .radius(12.0)
            .center_y()
            .fill(pal.raised)
            .border(1.0, pal.border_strong)
            .child(icon(&icons::PHOTO, 16.0).color(pal.accent).shrink())
            .child(label(words, 12.5, pal.text).wrap().grow(1.0).min_w(0.0).role("status"))
            .children(act.map(El::shrink)),
    )
}

fn part(pal: &Pal, repo: &str, eyes: &Eyes, key: &str) -> Option<(String, Option<El>)> {
    let fetch = |title: String| {
        let repo = repo.to_string();
        button(pal, format!("{key}-get"), title, Kind::Primary)
            .on_press(move |app: &mut App, tx: &mut Tx| app.open_eyes(&repo, tx))
    };
    let stop = |title: &str| {
        let repo = repo.to_string();
        button(pal, format!("{key}-stop"), title, Kind::Ghost).on_press(move |app: &mut App| app.sight.stop(&repo))
    };
    Some(match eyes {
        Eyes::Wanted(file) => (
            "This model sees photos with one more file".into(),
            Some(fetch(format!("Get it · {}", human_bytes(file.size)))),
        ),
        Eyes::Getting(done) => {
            (format!("Getting the photo file… {}%", (done * 100.0) as u32), Some(stop("Stop")))
        }
        Eyes::Failed(problem) => (problem.clone(), Some(fetch("Try again".into()))),
        _ => return None,
    })
}

pub fn about(app: &App, pal: &Pal, model: &ModelInfo) -> Option<El> {
    let card = app.hub.card(&model.repo);
    let facts = card.as_ref().map(|card| &card.facts);
    let eyes = app.sight.now(&model.repo, facts);
    let here = app.state.read().model_status.get(&model.id) == Some(&ModelStatus::Downloaded);
    let (words, act) = match &eyes {
        Eyes::Ready => ("Ready. Attach a photo in a chat and ask about it".into(), None),
        Eyes::Wanted(file) if !here => {
            (format!("Can see photos with an extra {} file", human_bytes(file.size)), None)
        }
        other => part(pal, &model.repo, other, "about-sight")?,
    };
    Some(
        row()
            .key("about-sight")
            .w_full()
            .px(14.0)
            .py(12.0)
            .gap(12.0)
            .radius(14.0)
            .center_y()
            .fill(pal.card)
            .child(icon(&icons::PHOTO, 20.0).color(pal.accent).shrink())
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(strong("Photos", 14.0, pal.text))
                    .child(label(words, 12.5, pal.muted).w_full().wrap()),
            )
            .children(act.map(El::shrink)),
    )
}

pub fn sent(app: &App, pal: &Pal, kit: &Kit, pictures: &[Picture], key: &str, width: f32) -> Option<El> {
    if pictures.is_empty() {
        return None;
    }
    let one = pictures.len() == 1;
    let (height, widest) = if one { (240.0, width * 0.7) } else { (130.0, width * 0.42) };
    let mut line = row().w_full().gap(8.0).flex_wrap().justify_end();
    for (at, picture) in pictures.iter().enumerate() {
        let all = pictures.to_vec();
        line = line.child(
            tile(app, pal, kit, picture, &format!("{key}-photo{at}"), height, widest)
                .role("button")
                .label("Open photo")
                .focusable(true)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.card_action(GenUiAction::ViewPictures(all.clone(), at), tx);
                }),
        );
    }
    Some(line)
}
