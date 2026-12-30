use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, label, strong};
use super::super::{App, icons};
use super::rows::{group, line, named, pressable};
use crate::personal::Person;
use crate::personal::about::initials;

const TITLE: &str = "Add a person";

#[derive(Default)]
pub struct Form {
    id: String,
    name: TextEdit,
    relation: TextEdit,
    written: TextEdit,
    problem: String,
    sure: bool,
}

impl Form {
    pub fn of(person: &Person) -> Self {
        Self {
            id: person.id.clone(),
            name: TextEdit::new(person.name.as_str()),
            relation: TextEdit::new(person.relation.as_str()),
            written: TextEdit::new(person.written.as_str()),
            ..Self::default()
        }
    }
}

fn form(app: &mut App) -> &mut Form {
    app.personal.person.get_or_insert_with(Form::default)
}

impl App {
    fn save_person(&mut self, tx: &mut Tx) {
        let now = form(self);
        let person = Person {
            id: now.id.clone(),
            name: now.name.text.clone(),
            relation: now.relation.text.clone(),
            written: now.written.text.clone(),
            ..Person::default()
        };
        let kept = self.state.write().keep_person(person);
        if let Err(problem) = kept {
            form(self).problem = problem;
            return;
        }
        self.close_person(tx);
    }

    fn drop_person(&mut self, tx: &mut Tx) {
        let now = form(self);
        if !std::mem::replace(&mut now.sure, true) {
            return self.tap(tx);
        }
        let id = now.id.clone();
        let kept = self.state.write().forget_person(&id);
        match kept {
            Ok(()) => self.close_person(tx),
            Err(problem) => self.say(problem, tx),
        }
    }

    fn close_person(&mut self, tx: &mut Tx) {
        self.personal.person = None;
        crate::link::share::hurry();
        tx.blur();
        self.tap(tx);
        tx.request_poll();
    }
}

fn words(pal: &Pal, kit: &Kit, key: &'static str, title: &'static str, edit: &TextEdit, hint: &str, at: fn(&mut Form) -> &mut TextEdit) -> El {
    let input = entry(edit, hint)
        .label(title)
        .on_edit(move |app: &mut App| at(form(app)))
        .on_submit(|app: &mut App, tx: &mut Tx| app.save_person(tx))
        .build(kit)
        .key(key);
    named(pal, title, field(pal, edit, input).w_full())
}

fn fields(pal: &Pal, kit: &Kit, now: &Form) -> El {
    let known = !now.id.is_empty();
    let mut body = col().key("person-form").w_full().padding(16.0).gap(14.0).transition(unfold());
    if !known {
        body = body.child(strong(TITLE, 14.5, pal.text));
    }
    body = body
        .child(words(pal, kit, "person-name", "Name", &now.name, "Omar Khan", |form| &mut form.name))
        .child(words(pal, kit, "person-relation", "Who they are to you", &now.relation, "Brother", |form| &mut form.relation))
        .child(words(pal, kit, "person-written", "Name as written on their documents, in any script", &now.written, "عمر خان", |form| &mut form.written));
    if !now.problem.is_empty() {
        body = body.child(label(now.problem.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    let remove = known.then(|| {
        button(pal, "person-drop", if now.sure { "Tap again to remove" } else { "Remove" }, Kind::Danger)
            .on_press(|app: &mut App, tx: &mut Tx| app.drop_person(tx))
    });
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .child(
                button(pal, "person-save", if known { "Save" } else { "Add" }, Kind::Primary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.save_person(tx)),
            )
            .child(button(pal, "person-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.person = None;
                tx.blur();
            }))
            .children(remove),
    )
}

fn one(pal: &Pal, person: &Person) -> El {
    let shown = person.clone();
    let hint = [&person.relation, &person.written].into_iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join(", ");
    let mark = row()
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .shrink()
        .fill(pal.raised)
        .child(strong(initials(&person.name), 12.5, pal.secondary));
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(label(person.name.clone(), 14.0, pal.text).w_full().wrap());
    if !hint.is_empty() {
        words = words.child(label(hint, 12.5, pal.muted).w_full().wrap());
    }
    row()
        .key(format!("person-{}", person.id))
        .role("button")
        .label(format!("Change {}", person.name))
        .focusable(true)
        .w_full()
        .min_h(56.0)
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .hover(pal.raised.alpha(0.5))
        .press_fill(pal.raised)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.personal.person = Some(Form::of(&shown));
            app.tap(tx);
        })
        .child(mark)
        .child(words)
        .child(icon(&icons::EDIT, 15.0).color(pal.muted).shrink())
}

pub fn section(app: &App, pal: &Pal, kit: &Kit) -> El {
    let people = app.state.read().personal.people.clone();
    let now = app.personal.person.as_ref();
    let mut rows: Vec<El> = Vec::new();
    for person in &people {
        rows.push(match now.filter(|form| form.id == person.id) {
            Some(form) => fields(pal, kit, form),
            None => one(pal, person),
        });
    }
    match now.filter(|form| form.id.is_empty()) {
        Some(form) => rows.push(fields(pal, kit, form)),
        None => rows.push(
            pressable(
                pal,
                line(pal, TITLE, "Family and others whose papers you keep", icon(&icons::PLUS, 18.0).color(pal.accent)),
                TITLE,
            )
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.person = Some(Form::default());
                tx.focus("person-name", false);
            }),
        ),
    }
    group(pal, "Your people", "So Orryn does not take a paper of your brother or your child for yours.", rows)
}
