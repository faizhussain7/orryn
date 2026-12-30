use rune::{El, FileDialogOptions, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, Spinner};

use super::super::motion::{LOOP, unfold};
use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, marked, pill, strong};
use super::super::{App, icons};
use super::faces::Face;
use super::rows::{group, named, tile};
use crate::personal::intake::{self, Taken};
use crate::personal::scan::Scan;
use crate::personal::{Copy, Document, Owner, Sort, dates};

const MOST: usize = 6;
const SOON: i64 = 60;

#[derive(Default)]
pub struct Form {
    id: String,
    sort: Option<Sort>,
    named: TextEdit,
    owner: Option<Owner>,
    name: TextEdit,
    number: TextEdit,
    expires: TextEdit,
    copies: Vec<Copy>,
    note: String,
    problem: String,
    sure: bool,
}

impl Form {
    pub fn of(paper: &Document) -> Self {
        Self {
            id: paper.id.clone(),
            sort: Some(paper.sort),
            named: TextEdit::new(paper.named.as_str()),
            owner: paper.owner.clone(),
            name: TextEdit::new(paper.name.as_str()),
            number: TextEdit::new(paper.number.as_str()),
            expires: TextEdit::new(paper.expires.map(dates::shown).unwrap_or_default()),
            copies: paper.copies.clone(),
            ..Self::default()
        }
    }

    pub fn take(&mut self, taken: Taken, owner: Option<Owner>) {
        let Taken { copy, scan } = taken;
        self.copies.push(copy);
        self.problem.clear();
        let fill = |edit: &mut TextEdit, text: &str| {
            if edit.text.trim().is_empty() && !text.is_empty() {
                *edit = TextEdit::new(text);
            }
        };
        fill(&mut self.name, &scan.name);
        fill(&mut self.number, &scan.number);
        fill(&mut self.expires, &scan.expires.map(dates::shown).unwrap_or_default());
        self.sort = self.sort.or(scan.sort);
        if self.owner.is_none() {
            self.owner = owner;
        }
        self.note = match &scan {
            scan if scan.empty() => "Orryn could not read this one. Fill in what you need, or leave it empty".into(),
            Scan { unsure: true, .. } => "Read from the scan, but some of it was not clear. Please check every line".into(),
            _ => "Read from the scan. Please check it before you save".into(),
        };
    }

    fn paper(&self) -> Result<Document, String> {
        let sort = self.sort.ok_or("Choose what kind of document it is")?;
        let written = self.expires.text.trim();
        let expires = dates::typed(written);
        if expires.is_none() && !written.is_empty() {
            return Err("Write the date like 31 March 2028".into());
        }
        if sort == Sort::Other && self.named.text.trim().is_empty() {
            return Err("Give the document a name".into());
        }
        Ok(Document {
            id: self.id.clone(),
            sort,
            named: if sort == Sort::Other { self.named.text.clone() } else { String::new() },
            owner: self.owner.clone(),
            name: self.name.text.clone(),
            number: self.number.text.clone(),
            expires,
            copies: self.copies.clone(),
            changed_at: 0,
        })
    }
}

fn form(app: &mut App) -> &mut Form {
    app.personal.paper.get_or_insert_with(Form::default)
}

impl App {
    fn pick_scan(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose a photo or PDF of the document".into(), ..Default::default() };
        tx.pick_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                let known = app.state.read().personal.names();
                app.read_scan(move || {
                    let from = file.reader().map_err(|e| format!("Could not read that file: {e}"))?;
                    intake::take(file.name(), from, &known)
                });
                tx.request_poll();
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    pub fn read_scan(&mut self, read: impl FnOnce() -> Result<Taken, String> + Send + 'static) {
        self.personal.reading = true;
        let (taken, wake) = (self.personal.taken.clone(), self.wake());
        std::thread::spawn(move || {
            let found = read();
            taken.lock().push(found);
            wake();
        });
    }

    pub fn papers_arrived(&mut self, tx: &mut Tx) -> bool {
        let taken = std::mem::take(&mut *self.personal.taken.lock());
        if taken.is_empty() {
            return false;
        }
        self.personal.reading = false;
        for one in taken {
            match one {
                Ok(one) => {
                    let owner = self.state.read().personal.whose(&one.scan.name);
                    form(self).take(one, owner);
                }
                Err(problem) => self.say(problem, tx),
            }
        }
        true
    }

    fn save_paper(&mut self, tx: &mut Tx) {
        let paper = match form(self).paper() {
            Ok(paper) => paper,
            Err(problem) => {
                form(self).problem = problem;
                return;
            }
        };
        let dated = paper.expires.is_some();
        let kept = self.state.write().keep_paper(paper);
        match kept {
            Ok(_) => {
                if dated {
                    crate::notify::ask_once();
                }
                self.close_paper("Saved in My documents", tx);
            }
            Err(problem) => form(self).problem = format!("Not saved: {problem}"),
        }
    }

    fn drop_paper(&mut self, tx: &mut Tx) {
        let now = form(self);
        if !std::mem::replace(&mut now.sure, true) {
            return self.tap(tx);
        }
        let id = now.id.clone();
        let kept = self.state.write().forget_paper(&id);
        match kept {
            Ok(()) => self.close_paper("Document removed", tx),
            Err(problem) => self.say(problem, tx),
        }
    }

    fn close_paper(&mut self, words: &str, tx: &mut Tx) {
        self.personal.paper = None;
        crate::link::share::hurry();
        tx.blur();
        self.say(words, tx);
        tx.request_poll();
    }
}

fn words(pal: &Pal, kit: &Kit, key: &'static str, title: &'static str, edit: &TextEdit, hint: &str, at: fn(&mut Form) -> &mut TextEdit) -> El {
    let input = entry(edit, hint)
        .label(title)
        .on_edit(move |app: &mut App| at(form(app)))
        .on_submit(|app: &mut App, tx: &mut Tx| app.save_paper(tx))
        .build(kit)
        .key(key);
    named(pal, title, field(pal, edit, input).w_full())
}

fn kinds(pal: &Pal, now: &Form) -> El {
    let mut pills = row().w_full().gap(8.0).flex_wrap();
    for sort in Sort::ALL {
        pills = pills.child(pill(pal, format!("paper-kind-{sort:?}"), sort.title(), now.sort == Some(sort)).on_press(
            move |app: &mut App, tx: &mut Tx| {
                let now = form(app);
                now.sort = Some(sort);
                now.problem.clear();
                app.tap(tx);
            },
        ));
    }
    named(pal, "What it is", pills)
}

fn owners(app: &App, pal: &Pal, now: &Form) -> Option<El> {
    let mut people: Vec<Owner> = app.state.read().personal.people.iter().map(Owner::from).collect();
    if let Some(owner) = &now.owner
        && !people.iter().any(|one| one.id == owner.id)
    {
        people.push(owner.clone());
    }
    if people.is_empty() {
        return None;
    }
    let mine = [(None, "Mine".to_string())];
    let all = mine.into_iter().chain(people.into_iter().map(|one| (Some(one.clone()), one.name)));
    let mut pills = row().w_full().gap(8.0).flex_wrap();
    for (at, (owner, name)) in all.enumerate() {
        let on = now.owner.as_ref().map(|one| &one.id) == owner.as_ref().map(|one| &one.id);
        pills = pills.child(pill(pal, format!("paper-owner-{at}"), name, on).on_press(move |app: &mut App, tx: &mut Tx| {
            form(app).owner.clone_from(&owner);
            app.tap(tx);
        }));
    }
    Some(named(pal, "Whose it is", pills))
}

fn reads(pal: &Pal, kit: &Kit) -> El {
    row()
        .key("paper-reading")
        .w_full()
        .min_h(36.0)
        .gap(10.0)
        .center_y()
        .child(Spinner::new().fps(LOOP).build(kit).size(14.0, 14.0))
        .child(label("Reading the document on this device…", 13.0, pal.secondary).grow(1.0).min_w(0.0).wrap())
}

fn scans(app: &App, pal: &Pal, kit: &Kit, now: &Form) -> El {
    let mut list = col().w_full().gap(8.0);
    for (at, copy) in now.copies.iter().enumerate() {
        list = list.child(
            row()
                .key(format!("paper-scan-{at}"))
                .w_full()
                .gap(10.0)
                .center_y()
                .child(tile(pal, if copy.name.ends_with(".pdf") { &icons::FILE } else { &icons::PHOTO }, 36.0, pal.secondary))
                .child(label(copy.name.clone(), 13.5, pal.text).grow(1.0).min_w(0.0).truncate())
                .child(icon_button(pal, format!("paper-scan-drop-{at}"), &icons::CLOSE, "Remove this scan").on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        let copies = &mut form(app).copies;
                        if at < copies.len() {
                            copies.remove(at);
                        }
                        app.tap(tx);
                    },
                )),
        );
    }
    let more = if now.copies.is_empty() { "Add a photo or PDF" } else { "Add another side" };
    if app.personal.reading {
        list = list.child(reads(pal, kit));
    } else if now.copies.len() < MOST {
        list = list.child(row().child(button(pal, "paper-scan-add", more, Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| app.pick_scan(tx))));
    }
    named(pal, "Scans, encrypted on this device", list)
}

fn fields(app: &App, pal: &Pal, kit: &Kit, now: &Form) -> El {
    let known = !now.id.is_empty();
    let mut body = col().key("paper-form").w_full().padding(16.0).gap(14.0).transition(unfold());
    if !known {
        body = body.child(strong("New document", 14.5, pal.text));
    }
    if !now.note.is_empty() {
        body = body.child(label(now.note.clone(), 13.0, pal.secondary).w_full().wrap());
    }
    body = body.child(kinds(pal, now));
    if now.sort == Some(Sort::Other) {
        body = body.child(words(pal, kit, "paper-named", "Name of the document", &now.named, "Library card", |form| &mut form.named));
    }
    body = body
        .children(owners(app, pal, now))
        .child(words(pal, kit, "paper-name", "Name on it", &now.name, "As written on the document", |form| &mut form.name))
        .child(words(pal, kit, "paper-number", "Number", &now.number, "Document number", |form| &mut form.number))
        .child(words(pal, kit, "paper-expires", "Expiry date. Orryn reminds you 60, 30 and 7 days before", &now.expires, "31 March 2028", |form| &mut form.expires))
        .child(scans(app, pal, kit, now));
    if !now.problem.is_empty() {
        body = body.child(label(now.problem.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    let remove = known.then(|| {
        button(pal, "paper-drop", if now.sure { "Tap again to remove" } else { "Remove" }, Kind::Danger)
            .on_press(|app: &mut App, tx: &mut Tx| app.drop_paper(tx))
    });
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .child(button(pal, "paper-save", "Save", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.save_paper(tx)))
            .child(button(pal, "paper-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.paper = None;
                tx.blur();
            }))
            .children(remove),
    )
}

fn mark(app: &App, pal: &Pal, owner: Option<&Face>) -> El {
    let tile = tile(pal, &icons::CARD, 40.0, pal.accent);
    let Some(owner) = owner else {
        return tile;
    };
    let small = row().absolute(23.0, 22.0).padding(2.0).radius(11.0).fill(pal.card).child(owner.draw(app, pal, 18.0));
    row().size(40.0, 40.0).shrink().child(tile).child(small)
}

fn one(app: &App, pal: &Pal, title: &str, paper: &Document, owner: Option<&Face>) -> El {
    let today = chrono::Local::now().date_naive();
    let ink = match paper.left(today) {
        Some(left) if left < 0 => pal.danger,
        Some(left) if left <= SOON => pal.accent,
        _ => pal.muted,
    };
    let words = paper.standing(today).unwrap_or_else(|| "No expiry date saved".into());
    let (shown, changed, blank) = (paper.id.clone(), paper.clone(), paper.copies.is_empty());
    row()
        .key(format!("paper-{}", paper.id))
        .w_full()
        .min_h(64.0)
        .pr(8.0)
        .gap(4.0)
        .center_y()
        .child(
            row()
                .key(format!("paper-open-{}", paper.id))
                .role("button")
                .label(format!("{} {title}, {words}", if blank { "Change" } else { "Open" }))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .min_h(64.0)
                .pl(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .hover(pal.raised.alpha(0.5))
                .press_fill(pal.raised)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    if blank { app.change_paper(&shown, tx) } else { app.open_paper(&shown, tx) }
                })
                .child(mark(app, pal, owner))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(title, 14.0, pal.text).w_full().wrap())
                        .child(label(words, 12.5, ink).w_full().wrap()),
                ),
        )
        .child(icon_button(pal, format!("paper-change-{}", paper.id), &icons::EDIT, "Change this document").on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.personal.paper = Some(Form::of(&changed));
                app.tap(tx);
            },
        ))
}

impl App {
    fn change_paper(&mut self, id: &str, tx: &mut Tx) {
        let form = self.state.read().personal.paper(id).map(Form::of);
        self.personal.paper = form;
        self.tap(tx);
    }
}

pub fn section(app: &App, pal: &Pal, kit: &Kit) -> El {
    let (papers, titles, faces) = {
        let state = app.state.read();
        let faces: Vec<(String, Face)> = state.personal.people.iter().map(|person| (person.id.clone(), Face::from(person))).collect();
        (state.personal.papers.clone(), state.personal.titles(), faces)
    };
    let whose = |paper: &Document| paper.owner.as_ref().and_then(|owner| faces.iter().find(|(id, _)| *id == owner.id)).map(|(_, face)| face);
    let now = app.personal.paper.as_ref();
    let mut rows: Vec<El> = Vec::new();
    for (paper, (_, title)) in papers.iter().zip(&titles) {
        rows.push(match now.filter(|form| form.id == paper.id) {
            Some(form) => fields(app, pal, kit, form),
            None => one(app, pal, title, paper, whose(paper)),
        });
    }
    rows.push(match now.filter(|form| form.id.is_empty()) {
        Some(form) => fields(app, pal, kit, form),
        None => add(app, pal, kit),
    });
    group(
        pal,
        "My documents",
        "Say \"Show my passport\" and it opens at once. Models see only which documents you have, never what is on them unless you ask.",
        rows,
    )
}

fn add(app: &App, pal: &Pal, kit: &Kit) -> El {
    let body = col().key("paper-add").w_full().padding(16.0).gap(12.0);
    if app.personal.reading {
        return body.child(reads(pal, kit));
    }
    body.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(icon(&icons::CARD, 20.0).color(pal.accent).shrink())
            .child(label("Your ID, passport, licence and others, ready when you need them", 13.5, pal.secondary).grow(1.0).min_w(0.0).wrap()),
    )
    .child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .child(
                marked(pal, "paper-add-file", &icons::PLUS, "Add a photo or PDF", Kind::Primary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.pick_scan(tx)),
            )
            .child(button(pal, "paper-add-typed", "Type it in", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.paper = Some(Form::default());
                app.tap(tx);
            })),
    )
}
