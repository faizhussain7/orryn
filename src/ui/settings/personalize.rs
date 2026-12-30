use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rune::{El, FileDialogOptions, TextEdit, Tx, col, el, icon, row};
use rune_kit::Kit;

use super::super::theme::{Kind, Pal, button, display, entry, field, label, strong};
use super::super::{App, icons};
use super::rows::{group, leads, named, switch};
use super::{Page, papers, people};
use crate::cloud;
use crate::mcp::Rule;
use crate::personal::about::initials;
use crate::personal::{Profile, intake::Taken};

const PAUSE: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Personalize {
    name: TextEdit,
    written: TextEdit,
    city: TextEdit,
    work: TextEdit,
    answers: TextEdit,
    seen: i64,
    typed: Option<Instant>,
    pub person: Option<people::Form>,
    pub paper: Option<papers::Form>,
    pub reading: bool,
    pub taken: Arc<Mutex<Vec<Result<Taken, String>>>>,
}

impl Personalize {
    pub fn of(profile: &Profile) -> Self {
        let mut page = Self::default();
        page.fill(profile);
        page
    }

    fn fill(&mut self, profile: &Profile) {
        self.name = TextEdit::new(profile.name.as_str());
        self.written = TextEdit::new(profile.written.as_str());
        self.city = TextEdit::new(profile.city.as_str());
        self.work = TextEdit::new(profile.work.as_str());
        self.answers = TextEdit::new(profile.answers.as_str());
        self.seen = profile.changed_at;
    }

    fn writing(&self) -> bool {
        self.typed.is_some() || [&self.name, &self.written, &self.city, &self.work, &self.answers].iter().any(|edit| edit.focused)
    }

    pub fn leave(&mut self) {
        self.person = None;
        self.paper = None;
    }
}

impl App {
    pub fn keep_about(&mut self, now: bool) -> bool {
        let open = self.setting == Some(Page::Personalize) || self.split.load(std::sync::atomic::Ordering::Relaxed);
        if self.personal.typed.is_none_or(|at| open && !now && at.elapsed() < PAUSE) {
            return false;
        }
        self.personal.typed = None;
        let page = &self.personal;
        let kept = self.state.write().change_profile(|profile| {
            profile.name.clone_from(&page.name.text);
            profile.written.clone_from(&page.written.text);
            profile.city.clone_from(&page.city.text);
            profile.work.clone_from(&page.work.text);
            profile.answers.clone_from(&page.answers.text);
        });
        self.personal.seen = self.state.read().personal.profile.changed_at;
        crate::link::share::hurry();
        kept.is_ok()
    }

    pub fn watch_personal(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.keep_about(false);
        let there = self.state.read().personal.profile.changed_at;
        if there != self.personal.seen && !self.personal.writing() {
            let profile = self.state.read().personal.profile.clone();
            self.personal.fill(&profile);
            changed = true;
        }
        changed | self.papers_arrived(tx)
    }

    fn pick_face(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose a photo of you".into(), ..Default::default() };
        tx.pick_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let state = app.state.clone();
                app.background(move || {
                    let kept = file
                        .read_bytes()
                        .map_err(|e| format!("Could not read that photo: {e}"))
                        .and_then(|bytes| crate::photo::portrait(&bytes))
                        .and_then(|photo| state.write().change_profile(|profile| profile.photo = photo));
                    crate::link::share::hurry();
                    (kept.err().unwrap_or_default(), None)
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    fn drop_face(&mut self, tx: &mut Tx) {
        let kept = self.state.write().change_profile(|profile| profile.photo = Arc::default());
        crate::link::share::hurry();
        match kept {
            Ok(()) => self.tap(tx),
            Err(problem) => self.say(problem, tx),
        }
    }
}

pub fn face(app: &App, pal: &Pal, size: f32) -> El {
    let (photo, name, at) = {
        let state = app.state.read();
        let profile = &state.personal.profile;
        (profile.photo.clone(), profile.name.clone(), profile.changed_at)
    };
    let shown = (!photo.is_empty()).then(|| app.picture(&format!("me-{at}-{}", photo.len()), &photo)).flatten();
    if let Some(image) = shown.filter(|image| image.size().is_some()) {
        return el().pixels(image.pixels()).size(size, size).clip_rounded(size / 2.0).shrink();
    }
    let letters = initials(&name);
    let inside = if letters.is_empty() {
        icon(&icons::PERSON, size * 0.46).color(pal.accent)
    } else {
        strong(letters, size * 0.34, pal.accent)
    };
    row().size(size, size).radius(size / 2.0).center().shrink().fill(pal.accent_soft).child(inside)
}

pub fn me(app: &App, pal: &Pal, split: bool, on: bool) -> El {
    let (name, papers, people) = {
        let state = app.state.read();
        let personal = &state.personal;
        (personal.profile.name.clone(), personal.papers.len(), personal.people.len())
    };
    let some = |count: usize, one: &str, many: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {many}")),
    };
    let kept: Vec<String> = some(papers, "document", "documents").into_iter().chain(some(people, "person", "people")).collect();
    let hint = if kept.is_empty() { "Name and documents".to_string() } else { kept.join(", ") };
    let title = if name.is_empty() { "Personalize".to_string() } else { name };
    let line = row()
        .key("setting-me")
        .role("button")
        .a11y_selected(on)
        .label("Personalize")
        .focusable(true)
        .w_full()
        .gap(if split { 12.0 } else { 16.0 })
        .center_y()
        .press_scale(0.985)
        .hover(pal.raised.alpha(0.5))
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.open_setting(Page::Personalize, tx);
            app.tap(tx);
        })
        .child(face(app, pal, if split { 36.0 } else { 52.0 }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(display(title, if split { 17.0 } else { 22.0 }, pal.text).w_full().truncate())
                .child(label(hint, 12.5, pal.muted).w_full().truncate()),
        );
    if split {
        let line = line.px(12.0).py(8.0).radius(12.0);
        return if on { line.fill(pal.raised) } else { line };
    }
    line.px(16.0)
        .py(16.0)
        .radius(20.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .child(icon(&icons::NEXT, 14.0).color(pal.muted).shrink())
}

fn head(app: &App, pal: &Pal) -> El {
    let (name, photo) = {
        let state = app.state.read();
        (state.personal.profile.name.clone(), !state.personal.profile.photo.is_empty())
    };
    let title = if name.is_empty() { "What should Orryn call you?".to_string() } else { name };
    let mut buttons = row().w_full().gap(8.0).flex_wrap().child(
        button(pal, "me-photo", if photo { "Change photo" } else { "Add a photo" }, Kind::Secondary)
            .on_press(|app: &mut App, tx: &mut Tx| app.pick_face(tx)),
    );
    if photo {
        buttons = buttons.child(
            button(pal, "me-photo-drop", "Remove", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| app.drop_face(tx)),
        );
    }
    row().w_full().gap(16.0).center_y().child(face(app, pal, 72.0)).child(
        col().grow(1.0).min_w(0.0).gap(10.0).child(display(title, 24.0, pal.text).w_full().wrap()).child(buttons),
    )
}

type Edit = fn(&mut Personalize) -> &mut TextEdit;

fn words(pal: &Pal, kit: &Kit, key: &'static str, title: &'static str, edit: &TextEdit, hint: &str, at: Edit) -> El {
    let input = entry(edit, hint)
        .label(title)
        .on_edit(move |app: &mut App| at(&mut app.personal))
        .on_change(|app: &mut App, tx| {
            app.personal.typed = Some(Instant::now());
            tx.wake_after(PAUSE);
        })
        .build(kit)
        .key(key);
    named(pal, title, field(pal, edit, input).w_full())
}

fn about(pal: &Pal, kit: &Kit, page: &Personalize) -> El {
    let fields = col()
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(words(pal, kit, "me-name", "Name", &page.name, "Sara Khan", |page| &mut page.name))
        .child(words(pal, kit, "me-written", "Name as written on your documents, in any script", &page.written, "سارة خان", |page| &mut page.written))
        .child(words(pal, kit, "me-city", "City", &page.city, "Rome", |page| &mut page.city))
        .child(words(pal, kit, "me-work", "Work", &page.work, "Nurse", |page| &mut page.work))
        .child(words(pal, kit, "me-answers", "How you like answers", &page.answers, "Short, with metric units", |page| &mut page.answers));
    group(pal, "About you", "", [fields])
}

fn use_of(app: &App, pal: &Pal, kit: &Kit) -> El {
    let state = app.state.read();
    let on = state.settings.use_personal;
    let mut rows = vec![switch(
        pal,
        kit,
        "Use this in chats",
        "Orryn knows your name, your people and which documents you saved. It reads a number or date only when you ask for it",
        on,
        |settings| settings.use_personal = !settings.use_personal,
    )];
    if state.accounts().any(cloud::Account::open) {
        let rule = match state.settings.cloud.get(cloud::Kind::Memories) {
            Rule::Allow => "They get your name and your people, as you allowed for memories",
            Rule::Ask => "They get nothing from this page until you say yes in that chat",
            Rule::Off => "They get nothing from this page",
        };
        rows.push(leads(pal, "Cloud models", rule).on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Cloud, tx)));
    }
    let shared = state.computers().any(|one| !one.own.none()) || state.devices.iter().any(|one| !one.own.none());
    let words = if shared { "Kept the same on a device you chose" } else { "Stays on this device. You can keep it the same on another one" };
    rows.push(leads(pal, "Your devices", words).on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Devices, tx)));
    group(pal, "How it is used", "Everything here is encrypted on this device, and is part of your backup.", rows)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    if app.state.read().personal.locked {
        let text = "What you saved here cannot be opened right now. Restart Orryn to try again. Nothing was deleted.";
        return vec![label(text, 14.0, pal.danger).w_full().wrap().role("alert")];
    }
    vec![
        head(app, pal),
        about(pal, kit, &app.personal),
        people::section(app, pal, kit),
        papers::section(app, pal, kit),
        use_of(app, pal, kit),
    ]
}
