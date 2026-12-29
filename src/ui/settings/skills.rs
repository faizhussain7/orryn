use std::path::PathBuf;

use rune::{El, FileDialogOptions, TextEdit, Tx, col, row};
use rune_kit::{Kit, Spinner, Switch, TextArea};

use super::super::motion::{LOOP, chevron, unfold};
use super::super::theme::{Kind, Pal, button, entry, field, label, strong};
use super::super::{App, MOBILE, Tab};
use super::Page;
use super::fetch::{Fetch, Got};
use super::rows::{card, fold, group, line, named};
use crate::skills::lesson::{self, Lesson};
use crate::skills::{Draft, Origin, Skill, get};
use crate::state::refresh_skills;

const PREVIEW: usize = 6_000;

#[derive(Default)]
pub struct Shelf {
    link: TextEdit,
    pub writing: Option<Writing>,
    pub open: Option<String>,
    pub reading: Option<String>,
    pub found: Fetch<Vec<Draft>>,
    pub learning: Fetch<lesson::Page>,
    paper: Fetch<String>,
}

#[derive(Default)]
pub struct Writing {
    before: String,
    name: TextEdit,
    about: TextEdit,
    body: TextEdit,
}

impl From<lesson::Page> for Writing {
    fn from(page: lesson::Page) -> Self {
        Self {
            before: page.before,
            name: TextEdit::new(page.name),
            about: TextEdit::new(page.about),
            body: TextEdit::new(page.body),
        }
    }
}

impl Shelf {
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    pub fn changed(&mut self) -> bool {
        let learned = self.learning.changed();
        if learned && let Got::Here(page) = std::mem::take(&mut *self.learning.now()) {
            self.writing = Some(page.into());
        }
        learned | self.found.changed() | self.paper.changed()
    }

    pub fn sample(found: Vec<Draft>) -> Self {
        Self { found: Fetch::of(Got::Here(found)), ..Self::default() }
    }
}

fn writing(app: &mut App) -> &mut Writing {
    app.shelf.writing.get_or_insert_with(Writing::default)
}

impl App {
    pub fn lesson(&self) -> Option<Lesson> {
        let state = self.state.read();
        if !(state.settings.learn_tasks && state.settings.use_tools) {
            return None;
        }
        let [.., asked, reply] = &self.chat.messages[..] else {
            return None;
        };
        let whole = asked.user && !reply.user && !reply.learned && !reply.streaming && reply.answered();
        whole.then(|| lesson::found(&asked.body, &reply.body, &reply.steps, &state.skills)).flatten()
    }

    pub fn settle_lesson(&mut self) {
        if let Some(reply) = self.chat.messages.last_mut() {
            reply.learned = true;
        }
        self.chat.persist(&self.state);
    }

    pub fn keep_lesson(&mut self, tx: &mut Tx) {
        let Some(lesson) = self.lesson() else {
            return;
        };
        let outside = self.chat.messages.last().and_then(|reply| reply.model_tag.as_deref()).is_some_and(crate::cloud::was_cloud)
            || self.state.read().in_cloud().is_some_and(|(account, model)| account.stays(model));
        self.settle_lesson();
        self.go(Tab::Settings, tx);
        self.open_setting(Page::Skills, tx);
        let (state, wake) = (self.state.clone(), self.wake());
        self.shelf.learning.start(wake, move || {
            let (skill, cloud) = {
                let state = state.read();
                let skill = lesson.better.as_ref().and_then(|name| state.skills.iter().find(|skill| skill.name == *name).cloned());
                (skill, state.settings.active_model.clone().filter(|_| outside && state.in_cloud().is_some()).map(crate::llm::Route::Chosen))
            };
            let engine = crate::llm::build_shaped_engine(&state, cloud.as_ref(), crate::llm::Shape::Words);
            Ok(lesson.write(skill.as_ref(), &state, engine.as_ref(), &Default::default()))
        });
        self.tap(tx);
    }

    fn fetch_skills(&mut self, tx: &mut Tx, work: impl FnOnce() -> Result<Vec<Draft>, String> + Send + 'static) {
        let wake = self.wake();
        self.shelf.reading = None;
        self.shelf.found.start(wake, work);
        tx.request_poll();
    }

    fn link_skill(&mut self, tx: &mut Tx) {
        let text = self.shelf.link.text.trim().to_string();
        if text.is_empty() {
            return tx.focus("skill-link", false);
        }
        tx.blur();
        self.fetch_skills(tx, move || get::from_text(&text));
    }

    fn file_skill(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose a skill".into(), ..Default::default() };
        tx.pick_file(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => app.fetch_skills(tx, move || {
                let bytes = file.read_bytes().map_err(|error| format!("That file could not be read: {error}"))?;
                get::from_bytes(bytes, file.name())
            }),
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the file picker: {error}"), tx),
        });
    }

    fn folder_skill(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Choose a skill folder".into(), ..Default::default() };
        tx.open_folder(options, |app: &mut App, answer, tx| match answer {
            Ok(Some(folder)) => app.bring_skills(folder, tx),
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the folder picker: {error}"), tx),
        });
    }

    fn bring_skills(&mut self, folder: PathBuf, tx: &mut Tx) {
        self.fetch_skills(tx, move || get::from_folder(&folder));
    }

    fn keep_skills(&mut self, drafts: Vec<Draft>, words: String, before: Option<Skill>) {
        let state = self.state.clone();
        self.background(move || {
            let kept = drafts.iter().try_for_each(Draft::install);
            if let (Ok(()), Some(before)) = (&kept, before) {
                let _ = before.remove();
            }
            {
                let mut state = state.write();
                for draft in drafts.iter().filter(|_| kept.is_ok()) {
                    state.turn_skill(&draft.name, true);
                }
            }
            refresh_skills(&state);
            (kept.map_or_else(|problem| problem, |()| words), None)
        });
    }

    fn take_skill(&mut self, at: Option<usize>, tx: &mut Tx) {
        let taken = match &mut *self.shelf.found.now() {
            Got::Here(all) => match at {
                Some(at) if at < all.len() => vec![all.remove(at)],
                Some(_) => Vec::new(),
                None => std::mem::take(all),
            },
            _ => Vec::new(),
        };
        let words = match &taken[..] {
            [] => return,
            [one] => format!("{} added", one.name),
            many => format!("{} skills added", many.len()),
        };
        self.shelf.link.clear();
        self.close_empty();
        self.keep_skills(taken, words, None);
        self.tap(tx);
    }

    fn skip_skill(&mut self, at: usize, tx: &mut Tx) {
        if let Got::Here(all) = &mut *self.shelf.found.now()
            && at < all.len()
        {
            all.remove(at);
        }
        self.close_empty();
        self.tap(tx);
    }

    fn close_empty(&mut self) {
        let empty = matches!(&*self.shelf.found.now(), Got::Here(all) if all.is_empty());
        if empty {
            self.shelf.found.clear();
        }
    }

    fn save_skill(&mut self, tx: &mut Tx) {
        let Some(form) = &self.shelf.writing else {
            return;
        };
        let draft = match Draft::write(&form.name.text, &form.about.text, &form.body.text) {
            Ok(draft) => draft,
            Err(problem) => return self.say(problem, tx),
        };
        let before = form.before.clone();
        let known = |name: &str| {
            let state = self.state.read();
            state.skills.iter().find(|skill| skill.name == name && skill.origin != Origin::Other).cloned()
        };
        let old = known(&before);
        if draft.name != before && known(&draft.name).is_some() {
            return self.say(format!("You already have a skill called {}", draft.name), tx);
        }
        let mut draft = draft;
        if let Some(whole) = old.as_ref().and_then(|old| old.draft().ok()) {
            draft.files.extend(whole.files.into_iter().skip(1));
        }
        let gone = old.filter(|old| old.name != draft.name);
        self.shelf.writing = None;
        self.shelf.open = None;
        self.keep_skills(vec![draft], "Skill saved".into(), gone);
        tx.blur();
        self.tap(tx);
    }

    fn drop_skill(&mut self, skill: &Skill, tx: &mut Tx) {
        let words = match skill.remove() {
            Ok(()) => "Removed".to_string(),
            Err(problem) => problem,
        };
        self.shelf.open = None;
        refresh_skills(&self.state);
        self.say(words, tx);
    }

    fn use_skill(&mut self, name: &str, tx: &mut Tx) {
        self.go(Tab::Chat, tx);
        self.composer = TextEdit::new(format!("/{name} "));
        tx.focus("composer", false);
    }
}

fn from_words(skill: &Skill) -> String {
    match skill.origin {
        Origin::Own => "Written by you".into(),
        Origin::Service => match skill.files().len() {
            0 => format!("From the service {}. Orryn reads it from there when it is needed", skill.source),
            1 => format!("From the service {}, with 1 more file. Orryn reads it from there when it is needed", skill.source),
            many => format!("From the service {}, with {many} more files. Orryn reads them from there when they are needed", skill.source),
        },
        _ if skill.source.is_empty() => "Added by you".into(),
        _ => format!("From {}", skill.source),
    }
}

fn form(pal: &Pal, kit: &Kit, form: &Writing) -> El {
    col()
        .key("skill-form")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(named(
            pal,
            "Name",
            field(
                pal,
                &form.name,
                entry(&form.name, "weekly-report")
                    .on_edit(|app: &mut App| &mut writing(app).name)
                    .build(kit)
                    .key("skill-name"),
            )
            .w_full(),
        ))
        .child(named(
            pal,
            "When Orryn should use it",
            field(
                pal,
                &form.about,
                entry(&form.about, "When I ask for my weekly report")
                    .on_edit(|app: &mut App| &mut writing(app).about)
                    .build(kit)
                    .key("skill-about"),
            )
            .w_full(),
        ))
        .child(named(
            pal,
            "What Orryn should do, step by step",
            field(
                pal,
                &form.body,
                TextArea::new(&form.body)
                    .placeholder("1. Ask me what I finished this week.\n2. Write it as five short points.\n3. End with one plan for next week.")
                    .on_edit(|app: &mut App| &mut writing(app).body)
                    .build(kit)
                    .key("skill-body"),
            )
            .w_full()
            .px(16.0)
            .min_h(168.0),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(button(pal, "skill-save", "Save", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.save_skill(tx)))
                .child(button(pal, "skill-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                    app.shelf.writing = None;
                    tx.blur();
                })),
        )
}

fn text_of(pal: &Pal, key: &str, text: &str) -> El {
    let mut shown: String = text.chars().take(PREVIEW).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    col()
        .key(format!("skill-text-{key}"))
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(12.0)
        .fill(pal.raised.alpha(0.6))
        .transition(unfold())
        .child(label(shown, 12.5, pal.secondary).w_full().wrap().selectable(true))
}

fn read_button(app: &App, pal: &Pal, key: String, skill: Option<&Skill>) -> El {
    let open = app.shelf.reading.as_ref() == Some(&key);
    let from = skill.and_then(|skill| skill.from.clone());
    button(pal, format!("skill-read-{key}"), if open { "Hide text" } else { "Read it" }, Kind::Ghost).on_press(
        move |app: &mut App, tx: &mut Tx| {
            app.shelf.reading = (app.shelf.reading.as_ref() != Some(&key)).then(|| key.clone());
            if let Some(from) = from.clone().filter(|_| app.shelf.reading.is_some()) {
                let (state, wake) = (app.state.clone(), app.wake());
                app.shelf.paper.start(wake, move || from.page(&state));
            }
            app.tap(tx);
        },
    )
}

fn preview(app: &App, pal: &Pal, draft: &Draft, at: usize) -> El {
    let known = app.state.read().skills.iter().any(|skill| skill.name == draft.name && skill.origin != Origin::Other);
    let more = draft.files.len().saturating_sub(1);
    let from = match more {
        0 => format!("From {}", draft.source),
        1 => format!("From {}, with 1 more file", draft.source),
        many => format!("From {}, with {many} more files", draft.source),
    };
    let key = format!("new-{}", draft.name);
    let mut body = col()
        .key(format!("skill-new-{}", draft.name))
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .child(strong(draft.name.clone(), 14.5, pal.text).w_full().wrap())
        .child(label(draft.about.clone(), 13.0, pal.secondary).w_full().wrap().max_lines(4))
        .child(label(from, 12.5, pal.muted).w_full().wrap());
    for warning in &draft.warnings {
        body = body.child(label(warning.clone(), 12.5, pal.accent).w_full().wrap());
    }
    if app.shelf.reading.as_ref() == Some(&key) {
        body = body.child(text_of(pal, &key, &draft.text()));
    }
    body.child(
        row()
            .w_full()
            .pt(4.0)
            .gap(8.0)
            .flex_wrap()
            .child(
                button(pal, format!("skill-take-{at}"), if known { "Replace mine" } else { "Add" }, Kind::Primary)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.take_skill(Some(at), tx)),
            )
            .child(read_button(app, pal, key, None))
            .child(
                button(pal, format!("skill-skip-{at}"), "Not now", Kind::Ghost)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.skip_skill(at, tx)),
            ),
    )
}

fn busy(pal: &Pal, kit: &Kit, words: &'static str) -> El {
    card(
        pal,
        [row()
            .w_full()
            .padding(16.0)
            .gap(10.0)
            .center_y()
            .child(Spinner::new().fps(LOOP).build(kit).size(14.0, 14.0).shrink())
            .child(label(words, 13.5, pal.secondary))],
    )
}

fn found(app: &App, pal: &Pal, kit: &Kit) -> Option<El> {
    Some(match &*app.shelf.found.now() {
        Got::Nothing => return None,
        Got::Busy => busy(pal, kit, "Getting the skill…"),
        Got::Problem(problem) => card(pal, [label(problem.clone(), 13.5, pal.danger).w_full().wrap().padding(16.0)]),
        Got::Here(drafts) => {
            let mut all = col().w_full().shrink().gap(8.0);
            if drafts.len() > 1 {
                all = all.child(
                    row()
                        .w_full()
                        .px(4.0)
                        .gap(12.0)
                        .center_y()
                        .child(strong(format!("{} skills found", drafts.len()), 13.0, pal.secondary).grow(1.0).min_w(0.0))
                        .child(
                            button(pal, "skill-take-all", "Add all", Kind::Secondary)
                                .on_press(|app: &mut App, tx: &mut Tx| app.take_skill(None, tx)),
                        ),
                );
            }
            all.child(card(pal, drafts.iter().enumerate().map(|(at, draft)| preview(app, pal, draft, at))))
        }
    })
}

fn switch(kit: &Kit, skill: &Skill, on: bool) -> El {
    let switched = skill.clone();
    Switch::new(on)
        .label(skill.name.clone())
        .hide_label()
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| {
            app.state.write().switch_skill(&switched, !on);
            app.tap(tx);
        })
        .build(kit)
        .key(format!("skill-on-{}", skill.name))
}

fn acts(app: &App, pal: &Pal, skill: &Skill, on: bool) -> El {
    let mut acts = row().w_full().gap(4.0).flex_wrap();
    if on {
        let name = skill.name.clone();
        acts = acts.child(
            button(pal, "skill-use", "Use now", Kind::Secondary)
                .on_press(move |app: &mut App, tx: &mut Tx| app.use_skill(&name, tx)),
        );
    }
    if skill.origin == Origin::Own {
        let edited = skill.clone();
        acts = acts.child(button(pal, "skill-edit", "Edit", Kind::Ghost).on_press(move |app: &mut App, tx: &mut Tx| {
            match edited.body(&app.state) {
                Ok(body) => {
                    let (name, about) = (edited.name.clone(), edited.about.clone());
                    app.shelf.writing = Some(lesson::Page { before: name.clone(), name, about, body }.into());
                    tx.focus("skill-body", false);
                }
                Err(problem) => app.say(problem, tx),
            }
        }));
    }
    acts = acts.child(read_button(app, pal, skill.name.clone(), Some(skill)));
    if matches!(skill.origin, Origin::Own | Origin::Added) {
        let gone = skill.clone();
        acts = acts.child(
            button(pal, "skill-remove", "Remove", Kind::Danger)
                .on_press(move |app: &mut App, tx: &mut Tx| app.drop_skill(&gone, tx)),
        );
    }
    acts
}

fn one(app: &App, pal: &Pal, kit: &Kit, skill: &Skill, side: f32) -> El {
    let on = app.state.read().skill_on(skill);
    let open = app.shelf.open.as_ref() == Some(&skill.name);
    let name = skill.name.clone();
    let head = row()
        .w_full()
        .min_h(64.0)
        .px(side)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .key(format!("skill-open-{name}"))
                .role("button")
                .label(format!("{name}, {}", skill.about))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    let open = app.shelf.open.as_ref() == Some(&name);
                    app.shelf.open = (!open).then(|| name.clone());
                    app.shelf.reading = None;
                    app.tap(tx);
                })
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(skill.name.clone(), 14.0, if on { pal.text } else { pal.muted }).w_full().truncate())
                        .child(
                            label(skill.about.clone(), 12.5, pal.muted)
                                .w_full()
                                .wrap()
                                .max_lines(if open { 12 } else { 2 }),
                        ),
                )
                .child(chevron(pal, &format!("skill-{}", skill.name), open)),
        )
        .child(switch(kit, skill, on));
    let mut all = col().key(format!("skill-{}", skill.name)).w_full().shrink().child(head);
    if open {
        let mut body = col()
            .key(format!("skill-inside-{}", skill.name))
            .w_full()
            .px(side)
            .pb(14.0)
            .gap(10.0)
            .transition(unfold())
            .child(label(from_words(skill), 12.5, pal.muted).w_full().wrap());
        if app.shelf.reading.as_ref() == Some(&skill.name) {
            body = body.child(match &*app.shelf.paper.now() {
                _ if skill.from.is_none() => text_of(pal, &skill.name, &skill.body(&app.state).unwrap_or_else(|problem| problem)),
                Got::Here(text) | Got::Problem(text) => text_of(pal, &skill.name, text),
                _ => label("Getting the text…", 12.5, pal.muted),
            });
        }
        all = all.child(body.child(acts(app, pal, skill, on)));
    }
    all
}

fn intake(app: &App, pal: &Pal, kit: &Kit) -> El {
    let link = &app.shelf.link;
    let filled = !link.text.trim().is_empty();
    let mut ways = row().w_full().gap(8.0).flex_wrap().child(
        button(pal, "skill-file", "From a file", Kind::Secondary)
            .on_press(|app: &mut App, tx: &mut Tx| app.file_skill(tx)),
    );
    if !MOBILE {
        ways = ways.child(
            button(pal, "skill-folder", "From a folder", Kind::Secondary)
                .on_press(|app: &mut App, tx: &mut Tx| app.folder_skill(tx)),
        );
    }
    ways = ways.child(button(pal, "skill-write", "Write one", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
        app.shelf.writing = Some(Writing::default());
        tx.focus("skill-name", false);
    }));
    col()
        .w_full()
        .shrink()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    field(
                        pal,
                        link,
                        entry(link, "Link, or owner/project on GitHub")
                            .on_edit(|app: &mut App| &mut app.shelf.link)
                            .on_submit(|app: &mut App, tx: &mut Tx| app.link_skill(tx))
                            .build(kit)
                            .key("skill-link"),
                    )
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(
                    button(pal, "skill-get", "Get", if filled { Kind::Primary } else { Kind::Secondary })
                        .on_press(|app: &mut App, tx: &mut Tx| app.link_skill(tx)),
                ),
        )
        .child(ways)
}

fn terminal(pal: &Pal) -> Option<El> {
    let program = (!MOBILE).then(std::env::current_exe)?.ok()?.display().to_string();
    let whole = format!("\"{program}\" skill add ");
    let copy = button(pal, "skill-command", "Copy", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
        tx.copy(whole.clone());
        app.say("Command copied. Put a link or a folder after it", tx);
    });
    Some(group(pal, "In a terminal", "", [line(pal, "orryn skill add", "Adds a skill from a link, a folder or a file", copy)]))
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let skills = app.state.read().skills.clone();
    let (served, skills): (Vec<Skill>, Vec<Skill>) = skills.into_iter().partition(|skill| skill.origin == Origin::Service);
    let (others, mine): (Vec<Skill>, Vec<Skill>) = skills.into_iter().partition(|skill| skill.origin == Origin::Other);
    let mut parts = vec![
        label(
            "A skill teaches Orryn how to do one kind of work your way. Orryn picks the right one by itself, or you start it with a slash, like /weekly-report.",
            14.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    ];
    match &app.shelf.writing {
        Some(writing) => parts.push(card(pal, [form(pal, kit, writing)])),
        None if matches!(&*app.shelf.learning.now(), Got::Busy) => {
            parts.push(busy(pal, kit, "Writing down what worked, for you to check…"));
        }
        None => {
            parts.push(intake(app, pal, kit));
            parts.extend(found(app, pal, kit));
        }
    }
    if !mine.is_empty() {
        parts.push(group(pal, "Your skills", "", mine.iter().map(|skill| one(app, pal, kit, skill, 16.0))));
    }
    if !served.is_empty() {
        let about = "Your services wrote these. Turn on the ones Orryn may follow. If a service changes one, it turns off until you look at it again.";
        parts.push(group(pal, "From your services", about, served.iter().map(|skill| one(app, pal, kit, skill, 16.0))));
    }
    if !others.is_empty() {
        let on = others.iter().filter(|skill| app.state.read().skill_on(skill)).count();
        let count = if on == 0 { others.len().to_string() } else { format!("{on} of {} on", others.len()) };
        parts.push(card(
            pal,
            [fold(app, pal, "From other apps", count, || {
                col()
                    .w_full()
                    .child(
                        label("Skills that Claude Code, Codex, Gemini and Cursor keep on this computer. Turn on the ones Orryn may use.", 12.5, pal.muted)
                            .w_full()
                            .wrap(),
                    )
                    .children(others.iter().map(|skill| one(app, pal, kit, skill, 0.0)))
            })],
        ));
    }
    parts.extend(terminal(pal));
    if !app.state.read().settings.use_tools {
        parts.push(super::without_tools(pal));
    }
    parts
}
