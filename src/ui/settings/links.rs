use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, pill, strong};
use super::super::{App, icons};
use super::Page;
use super::rows::{group, leads, line, named, pressable};
use crate::personal::links::{self, Link, MOST, Site};

const TITLE: &str = "Add a link";

#[derive(Default)]
pub struct Form {
    at: Option<usize>,
    site: Option<Site>,
    text: TextEdit,
    problem: String,
}

impl Form {
    pub fn of(at: usize, link: &Link) -> Self {
        Self { at: Some(at), site: Some(link.site), text: TextEdit::new(link.at.as_str()), ..Self::default() }
    }

    pub fn typed(text: &str) -> Self {
        Self { site: links::spotted(text), text: TextEdit::new(text), ..Self::default() }
    }
}

fn form(app: &mut App) -> &mut Form {
    app.personal.link.get_or_insert_with(Form::default)
}

impl App {
    fn change_links(&mut self, change: impl FnOnce(&mut Vec<Link>), tx: &mut Tx) {
        let kept = self.state.write().change_profile(|profile| change(&mut profile.links));
        if let Err(problem) = kept {
            return self.say(problem, tx);
        }
        self.personal.link = None;
        crate::link::share::hurry();
        tx.blur();
        self.tap(tx);
        tx.request_poll();
    }

    fn save_link(&mut self, tx: &mut Tx) {
        let now = form(self);
        let link = match links::read(&now.text.text, now.site) {
            Ok(link) => link,
            Err(problem) => {
                now.problem = problem;
                return;
            }
        };
        let at = now.at;
        self.change_links(
            |links| match at.and_then(|at| links.get_mut(at)) {
                Some(known) => *known = link,
                None => links.push(link),
            },
            tx,
        );
    }

    fn drop_link(&mut self, tx: &mut Tx) {
        let at = form(self).at;
        self.change_links(
            |links| {
                if let Some(at) = at.filter(|at| *at < links.len()) {
                    links.remove(at);
                }
            },
            tx,
        );
    }
}

fn sites(pal: &Pal, now: &Form) -> El {
    let mut pills = row().w_full().gap(8.0).flex_wrap();
    for site in Site::ALL {
        pills = pills.child(pill(pal, format!("link-site-{site:?}"), site.title(), now.site == Some(site)).on_press(
            move |app: &mut App, tx: &mut Tx| {
                let now = form(app);
                now.site = Some(site);
                now.problem.clear();
                app.tap(tx);
            },
        ));
    }
    named(pal, "Where it is", pills)
}

fn fields(pal: &Pal, kit: &Kit, now: &Form) -> El {
    let known = now.at.is_some();
    let (title, hint) = match now.site {
        Some(Site::Email) => ("Address", "sara@example.com"),
        Some(Site::Website) => ("Link", "example.com"),
        _ => ("Username or link", "sarakhan"),
    };
    let input = entry(&now.text, hint)
        .label(title)
        .on_edit(|app: &mut App| &mut form(app).text)
        .on_change(|app: &mut App, _| {
            let now = form(app);
            now.site = links::spotted(&now.text.text).or(now.site);
            now.problem.clear();
        })
        .on_submit(|app: &mut App, tx: &mut Tx| app.save_link(tx))
        .build(kit)
        .key("link-text");
    let mut body = col().key("link-form").w_full().padding(16.0).gap(14.0).transition(unfold());
    if !known {
        body = body.child(strong(TITLE, 14.5, pal.text));
    }
    body = body.child(sites(pal, now)).child(named(pal, title, field(pal, &now.text, input).w_full()));
    if !now.problem.is_empty() {
        body = body.child(label(now.problem.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    let remove = known.then(|| {
        button(pal, "link-drop", "Remove", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| app.drop_link(tx))
    });
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .child(
                button(pal, "link-save", if known { "Save" } else { "Add" }, Kind::Primary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.save_link(tx)),
            )
            .child(button(pal, "link-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.link = None;
                tx.blur();
            }))
            .children(remove),
    )
}

fn one(pal: &Pal, at: usize, link: &Link) -> El {
    let (title, to, changed) = (link.site.title(), link.open(), link.clone());
    let letter: String = title.chars().take(1).collect();
    let mark = row()
        .size(36.0, 36.0)
        .radius(10.0)
        .center()
        .shrink()
        .fill(pal.raised)
        .child(match link.site {
            Site::Website => icon(&icons::WEB, 17.0).color(pal.accent),
            _ => strong(letter, 14.0, pal.accent),
        });
    row()
        .key(format!("link-{at}"))
        .w_full()
        .min_h(56.0)
        .pr(8.0)
        .gap(4.0)
        .center_y()
        .child(
            row()
                .key(format!("link-open-{at}"))
                .role("button")
                .label(format!("Open {title}, {}", link.shown()))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .min_h(56.0)
                .pl(16.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .hover(pal.raised.alpha(0.5))
                .press_fill(pal.raised)
                .on_press(move |app: &mut App, tx: &mut Tx| app.visit(&to, tx))
                .child(mark)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(title, 14.0, pal.text).w_full())
                        .child(label(link.shown().to_string(), 12.5, pal.muted).w_full().truncate()),
                ),
        )
        .child(icon_button(pal, format!("link-change-{at}"), &icons::EDIT, "Change this link").on_press(
            move |app: &mut App, tx: &mut Tx| {
                app.personal.link = Some(Form::of(at, &changed));
                app.tap(tx);
            },
        ))
}

pub fn section(app: &App, pal: &Pal, kit: &Kit) -> El {
    let links = app.state.read().personal.profile.links.clone();
    let now = app.personal.link.as_ref();
    let mut rows: Vec<El> = Vec::new();
    for (at, link) in links.iter().enumerate() {
        rows.push(match now.filter(|form| form.at == Some(at)) {
            Some(form) => fields(pal, kit, form),
            None => one(pal, at, link),
        });
    }
    match now.filter(|form| form.at.is_none()) {
        Some(form) => rows.push(fields(pal, kit, form)),
        None if links.len() < MOST => rows.push(
            pressable(
                pal,
                line(pal, TITLE, "LinkedIn, Instagram, X, your website and others", icon(&icons::PLUS, 18.0).color(pal.accent)),
                TITLE,
            )
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.personal.link = Some(Form::default());
                tx.focus("link-text", false);
            }),
        ),
        None => {}
    }
    rows.push(
        leads(pal, "Connect an account", "GitHub, Notion and others that let Orryn work in them for you")
            .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Mcp, tx)),
    );
    group(pal, "Your links", "Orryn uses these when it writes for you, such as in a bio or under an email. It cannot sign in or post with them.", rows)
}
