use std::collections::BTreeSet;

use rune::{El, FileDialogOptions, TextEdit, Tx, col, row};
use rune_kit::{Kit, Switch};

use super::super::App;
use super::super::theme::{Kind, Pal, button, entry, field, label, strong};
use super::Page;
use super::fetch::Got;
use super::rows::{card, group, line, named};
use super::skills::{busy, preview};
use crate::bundle::{self, Bundle};
use crate::mcp::{Server, Way};
use crate::routines::{Routine, keep, put};
use crate::skills::{Origin, Skill, limits};

const LONGEST_ASK: usize = 200;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Part {
    Skill(usize),
    Service(usize),
    Routine(usize),
}

#[derive(Default)]
pub struct Making {
    name: TextEdit,
    about: TextEdit,
    skills: BTreeSet<String>,
    services: BTreeSet<String>,
    routines: BTreeSet<String>,
}

impl Making {
    pub fn sample(name: &str, skill: &str, service: &str) -> Self {
        Self { name: TextEdit::new(name), skills: [skill.into()].into(), services: [service.into()].into(), ..Self::default() }
    }
}

fn making(app: &mut App) -> &mut Making {
    app.shelf.making.get_or_insert_with(Making::default)
}

fn removed<T>(all: &mut Vec<T>, at: usize) -> Vec<T> {
    if at < all.len() { vec![all.remove(at)] } else { Vec::new() }
}

fn pulled(from: &mut Bundle, part: Option<Part>) -> Bundle {
    let Some(part) = part else {
        return std::mem::take(from);
    };
    let mut taken = Bundle::default();
    match part {
        Part::Skill(at) => {
            taken.skills = removed(&mut from.skills, at);
            taken.limits.extend(taken.skills.iter().filter_map(|skill| from.limits.remove_entry(&skill.name)));
        }
        Part::Service(at) => taken.services = removed(&mut from.services, at),
        Part::Routine(at) => taken.routines = removed(&mut from.routines, at),
    }
    taken
}

impl App {
    pub(super) fn take_part(&mut self, part: Option<Part>, tx: &mut Tx) {
        let taken = match &mut *self.shelf.found.now() {
            Got::Here(bundle) => pulled(bundle, part),
            _ => return,
        };
        self.close_empty();
        if !taken.is_empty() {
            self.add_bundle(taken, part.is_none(), tx);
        }
    }

    pub(super) fn skip_part(&mut self, part: Part, tx: &mut Tx) {
        if let Got::Here(bundle) = &mut *self.shelf.found.now() {
            pulled(bundle, Some(part));
        }
        self.close_empty();
        self.tap(tx);
    }

    fn close_empty(&mut self) {
        let empty = matches!(&*self.shelf.found.now(), Got::Here(bundle) if bundle.is_empty());
        if empty {
            self.shelf.found.clear();
            self.shelf.link.clear();
        }
    }

    fn add_bundle(&mut self, taken: Bundle, whole: bool, tx: &mut Tx) {
        let words = match (&taken.skills[..], &taken.services[..], &taken.routines[..]) {
            ([one], [], []) => format!("{} added", one.name),
            ([], [one], []) => format!("{} added. See it in Settings, MCP", one.name),
            ([], [], [one]) => format!("{} added, turned off. Turn it on in Settings, Routines", one.name),
            _ if taken.routines.is_empty() => format!("Added: {}", taken.holds()),
            _ => format!("Added: {}. Routines stay off until you turn them on", taken.holds()),
        };
        if !taken.routines.is_empty() {
            let mut state = self.state.write();
            for routine in taken.routines {
                put(&mut state.settings.routines, routine);
            }
            state.save_settings();
            drop(state);
            keep::hurry();
        }
        let (links, programs): (Vec<Server>, Vec<Server>) = taken.services.into_iter().partition(|server| matches!(server.way, Way::Link { .. }));
        let asks = !links.is_empty() || !programs.is_empty();
        if whole && asks {
            self.open_setting(Page::Mcp, tx);
        }
        self.join_services(links, tx);
        self.services.waiting.extend(programs);
        if taken.skills.is_empty() {
            self.say(words, tx);
        } else {
            self.keep_skills(taken.skills, taken.limits, words, None);
        }
        self.tap(tx);
    }

    fn made(&self) -> Bundle {
        let Some(form) = &self.shelf.making else {
            return Bundle::default();
        };
        let state = self.state.read();
        let mut bundle = Bundle {
            name: form.name.text.trim().into(),
            about: form.about.text.trim().into(),
            services: state.servers.iter().filter(|server| form.services.contains(&server.id)).map(Server::without_secrets).collect(),
            routines: state.settings.routines.iter().filter(|routine| form.routines.contains(&routine.id)).cloned().collect(),
            ..Bundle::default()
        };
        for (server, bare) in state.servers.iter().filter(|server| form.services.contains(&server.id)).zip(&mut bundle.services) {
            if let (Way::Link { headers, .. }, Way::Link { headers: blank, .. }) = (&server.way, &mut bare.way) {
                blank.extend(headers.keys().map(|name| (name.clone(), String::new())));
            }
        }
        for skill in state.skills.iter().filter(|skill| form.skills.contains(&skill.name)) {
            if let Ok(draft) = skill.draft() {
                bundle.skills.push(draft);
                bundle.limits.extend(state.settings.skill_limits.get_key_value(&skill.name).map(|(name, limits)| (name.clone(), limits.clone())));
            }
        }
        bundle
    }

    fn save_bundle(&mut self, tx: &mut Tx) {
        if self.shelf.making.as_ref().is_some_and(|form| form.name.text.trim().is_empty()) {
            return tx.focus("bundle-name", false);
        }
        let bundle = self.made();
        let packed = match bundle::pack(&bundle) {
            Ok(packed) => packed,
            Err(problem) => return self.say(problem, tx),
        };
        let options = FileDialogOptions {
            title: "Save the bundle".into(),
            file_name: Some(format!("{}.zip", crate::skills::name_of(&bundle.name))),
            ..Default::default()
        };
        tx.pick_save_file(options, move |app: &mut App, answer, tx| match answer {
            Ok(Some(file)) => {
                app.shelf.making = None;
                app.background(move || {
                    let saved = file.write_bytes(&packed);
                    (saved.map_or_else(|error| format!("Could not save the bundle: {error}"), |()| "Bundle saved. Anyone with Orryn can add it".into()), None)
                });
            }
            Ok(None) => {}
            Err(error) => app.say(format!("Could not open the save dialog: {error}"), tx),
        });
    }
}

fn offer(pal: &Pal, key: String, name: &str, about: Vec<(String, rune::Color)>, part: Part) -> El {
    col()
        .key(key.clone())
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .child(strong(name.to_string(), 14.5, pal.text).w_full().wrap())
        .children(about.into_iter().filter(|(words, _)| !words.is_empty()).map(|(words, ink)| label(words, 12.5, ink).w_full().wrap().max_lines(6)))
        .child(
            row()
                .w_full()
                .pt(4.0)
                .gap(8.0)
                .flex_wrap()
                .child(
                    button(pal, format!("{key}-add"), "Add", Kind::Secondary)
                        .label(format!("Add {name}"))
                        .on_press(move |app: &mut App, tx: &mut Tx| app.take_part(Some(part), tx)),
                )
                .child(
                    button(pal, format!("{key}-skip"), "Not now", Kind::Ghost)
                        .on_press(move |app: &mut App, tx: &mut Tx| app.skip_part(part, tx)),
                ),
        )
}

fn service(app: &App, pal: &Pal, server: &Server, at: usize) -> El {
    let known = app.state.read().servers.iter().any(|known| known.way == server.way);
    let what = match &server.way {
        Way::Link { .. } => format!("A service at {}", server.place()),
        Way::Local { .. } => format!("A program: {}. Orryn asks before it runs", server.place()),
    };
    let have = if known { "You already have it".into() } else { String::new() };
    offer(pal, format!("bundle-service-{at}"), &server.name, vec![(what, pal.muted), (have, pal.accent)], Part::Service(at))
}

fn routine(pal: &Pal, routine: &Routine, at: usize) -> El {
    let mut ask: String = routine.ask.chars().take(LONGEST_ASK).collect();
    if ask.len() < routine.ask.len() {
        ask.push('…');
    }
    let about = vec![(ask, pal.secondary), (format!("{}. It is added turned off", routine.when()), pal.muted)];
    offer(pal, format!("bundle-routine-{at}"), &routine.name, about, Part::Routine(at))
}

fn head(app: &App, pal: &Pal, bundle: &Bundle) -> Option<El> {
    if bundle.name.is_empty() && bundle.count() < 2 && bundle.notes.is_empty() {
        return None;
    }
    let mine: Vec<String> = {
        let state = app.state.read();
        let have = |name: &str| state.skills.iter().any(|skill| skill.name == name && skill.origin != Origin::Other);
        bundle.skills.iter().filter(|skill| have(&skill.name)).map(|skill| skill.name.clone()).collect()
    };
    let from = match (&bundle.maker[..], &bundle.source[..]) {
        ("", source) => format!("From {source}"),
        (maker, source) => format!("From {source}. Made by {maker}, as it says itself"),
    };
    let title = if bundle.name.is_empty() { bundle.holds() } else { bundle.name.clone() };
    let mut body = col().key("bundle-head").w_full().padding(16.0).gap(8.0).child(strong(title, 16.0, pal.text).w_full().wrap());
    if !bundle.about.is_empty() {
        body = body.child(label(bundle.about.clone(), 13.0, pal.secondary).w_full().wrap().max_lines(4));
    }
    if !bundle.name.is_empty() {
        body = body.child(label(bundle.holds(), 12.5, pal.secondary).w_full().wrap());
    }
    body = body.child(label(from, 12.5, pal.muted).w_full().wrap());
    if !mine.is_empty() {
        body = body.child(label(format!("You already have {}. Adding all replaces it", mine.join(", ")), 12.5, pal.accent).w_full().wrap());
    }
    for (skill, limited) in &bundle.limits {
        body = body.child(label(format!("{skill}: {}", limits::told(limited)), 12.5, pal.secondary).w_full().wrap());
    }
    for note in &bundle.notes {
        body = body.child(label(note.clone(), 12.5, pal.accent).w_full().wrap());
    }
    Some(card(
        pal,
        [body.child(
            row()
                .w_full()
                .pt(4.0)
                .gap(8.0)
                .flex_wrap()
                .child(button(pal, "bundle-add", "Add all", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.take_part(None, tx)))
                .child(button(pal, "bundle-close", "Not now", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                    app.shelf.found.clear();
                    app.tap(tx);
                })),
        )],
    ))
}

pub(super) fn found(app: &App, pal: &Pal, kit: &Kit) -> Option<El> {
    Some(match &*app.shelf.found.now() {
        Got::Nothing => return None,
        Got::Busy => busy(pal, kit, "Looking at what is in it…"),
        Got::Problem(problem) => card(pal, [label(problem.clone(), 13.5, pal.danger).w_full().wrap().padding(16.0)]),
        Got::Here(bundle) => {
            let skills = bundle.skills.iter().enumerate().map(|(at, draft)| preview(app, pal, draft, at, bundle.count() == 1));
            let services = bundle.services.iter().enumerate().map(|(at, server)| service(app, pal, server, at));
            let routines = bundle.routines.iter().enumerate().map(|(at, one)| routine(pal, one, at));
            let mut all = col().w_full().shrink().gap(12.0);
            if let Some(head) = head(app, pal, bundle) {
                all = all.child(head);
            }
            all.child(card(pal, skills.chain(services).chain(routines)))
        }
    })
}

fn pick(pal: &Pal, kit: &Kit, key: String, title: &str, about: String, on: bool, turn: impl Fn(&mut Making) + 'static) -> El {
    let switch = Switch::new(on)
        .label(title.to_string())
        .hide_label()
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| {
            turn(making(app));
            app.tap(tx);
        })
        .build(kit)
        .key(key);
    line(pal, title, about, switch)
}

fn turned(all: &mut BTreeSet<String>, one: &str) {
    if !all.remove(one) {
        all.insert(one.to_string());
    }
}

fn chosen(pal: &Pal, title: &'static str, rows: Vec<El>) -> Option<El> {
    (!rows.is_empty()).then(|| col().w_full().gap(4.0).child(label(title, 12.5, pal.muted).px(16.0)).children(rows))
}

fn form(app: &App, pal: &Pal, kit: &Kit, form: &Making) -> El {
    let (skills, servers, routines) = {
        let state = app.state.read();
        let skills: Vec<Skill> = state.skills.iter().filter(|skill| skill.from.is_none()).cloned().collect();
        (skills, state.servers.clone(), state.settings.routines.clone())
    };
    let skills = skills.iter().map(|skill| {
        let name = skill.name.clone();
        let on = form.skills.contains(&name);
        pick(pal, kit, format!("bundle-skill-{name}"), &skill.name, String::new(), on, move |form| turned(&mut form.skills, &name))
    });
    let services = servers.iter().map(|server| {
        let id = server.id.clone();
        let about = if bundle::keyless(server) { server.place() } else { "It has a key in it. The key is left out".into() };
        pick(pal, kit, format!("bundle-server-{id}"), &server.name, about, form.services.contains(&server.id), move |form| {
            turned(&mut form.services, &id);
        })
    });
    let routines = routines.iter().filter(|routine| bundle::movable(routine)).map(|routine| {
        let id = routine.id.clone();
        pick(pal, kit, format!("bundle-plan-{id}"), &routine.name, routine.when(), form.routines.contains(&routine.id), move |form| {
            turned(&mut form.routines, &id);
        })
    });
    let typed = |edit: &TextEdit, key: &'static str, hint: &'static str, at: fn(&mut App) -> &mut TextEdit| {
        field(pal, edit, entry(edit, hint).on_edit(at).build(kit).key(key)).w_full()
    };
    let fields = col()
        .w_full()
        .px(16.0)
        .gap(14.0)
        .child(named(pal, "Name", typed(&form.name, "bundle-name", "team-starter", |app| &mut making(app).name)))
        .child(named(pal, "What it is for", typed(&form.about, "bundle-about", "Everything a new colleague needs", |app| &mut making(app).about)));
    col()
        .key("bundle-form")
        .w_full()
        .py(16.0)
        .gap(14.0)
        .child(fields)
        .children(chosen(pal, "Skills", skills.collect()))
        .children(chosen(pal, "Services", services.collect()))
        .children(chosen(pal, "Routines", routines.collect()))
        .child(
            label("Keys, sign-ins and chats are never in it. Read your skills and routines once more: their words are in it as you wrote them.", 12.5, pal.muted)
                .w_full()
                .wrap()
                .px(16.0),
        )
        .child(
            row()
                .w_full()
                .px(16.0)
                .gap(8.0)
                .child(button(pal, "bundle-save", "Save as a file", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.save_bundle(tx)))
                .child(button(pal, "bundle-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                    app.shelf.making = None;
                    tx.blur();
                })),
        )
}

pub(super) fn share(app: &App, pal: &Pal, kit: &Kit) -> Option<El> {
    let any = {
        let state = app.state.read();
        state.skills.iter().any(|skill| skill.from.is_none()) || !state.servers.is_empty()
    };
    if !any {
        return None;
    }
    let inside = match &app.shelf.making {
        Some(making) => form(app, pal, kit, making),
        None => {
            let start = button(pal, "bundle-make", "Make one", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
                app.shelf.making = Some(Making::default());
                tx.focus("bundle-name", false);
            });
            line(pal, "Bundle", "Skills, services and routines in one file, for another person or another app that reads plugins", start)
        }
    };
    Some(group(pal, "Share", "", [inside]))
}
