use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, SegmentedControl, TextArea};

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, strong};
use super::super::{App, icons};
use super::rows::{line, named, pressable};
use crate::mcp::add::{self, Given};
use crate::mcp::{self as hub, LOCAL, Server, Way};

const TITLE: &str = "Add your own";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Link,
    Program,
    Setup,
}

#[derive(Default)]
struct Pair {
    name: TextEdit,
    value: TextEdit,
}

#[derive(Default)]
pub struct Own {
    pub id: Option<String>,
    pub sort: Sort,
    name: TextEdit,
    link: TextEdit,
    key: TextEdit,
    headers: Vec<Pair>,
    command: TextEdit,
    values: Vec<Pair>,
    setup: TextEdit,
    problem: String,
}

impl Own {
    pub fn of(server: &Server) -> Self {
        let pairs = |all: &std::collections::BTreeMap<String, String>, kept: fn(&str) -> bool| {
            all.iter()
                .filter(|(name, _)| kept(name))
                .map(|(name, value)| Pair { name: TextEdit::new(name.as_str()), value: TextEdit::new(value.as_str()) })
                .collect()
        };
        let mut own = Self { id: Some(server.id.clone()), name: TextEdit::new(server.name.as_str()), ..Self::default() };
        match &server.way {
            Way::Link { url, headers } => {
                own.link = TextEdit::new(url.as_str());
                own.key = TextEdit::new(headers.get(add::KEY).map(String::as_str).unwrap_or_default());
                own.headers = pairs(headers, |name| name != add::KEY);
            }
            Way::Local { command, args, env } => {
                own.sort = Sort::Program;
                own.command = TextEdit::new(add::line_of(command, args));
                own.values = pairs(env, |_| true);
            }
        }
        own
    }

    pub fn sample(sort: Sort) -> Self {
        let pair = |name: &str, value: &str| Pair { name: TextEdit::new(name), value: TextEdit::new(value) };
        Self {
            sort,
            name: TextEdit::new("Team wiki"),
            link: TextEdit::new("https://wiki.example.com/mcp"),
            headers: vec![pair("X-Team", "garden")],
            command: TextEdit::new("npx -y @acme/wiki-server"),
            values: vec![pair("WIKI_TOKEN", "sample")],
            ..Self::default()
        }
    }

    fn servers(&self) -> Result<Vec<Server>, String> {
        let told = |pairs: &[Pair]| pairs.iter().map(|pair| (pair.name.text.clone(), pair.value.text.clone())).collect();
        match self.sort {
            Sort::Link => add::by_link(&self.name.text, &self.link.text, &self.key.text, told(&self.headers)).map(|one| vec![one]),
            Sort::Program => add::by_command(&self.name.text, &self.command.text, told(&self.values)).map(|one| vec![one]),
            Sort::Setup => match add::read(&self.setup.text) {
                Given::Servers(servers) => Ok(servers),
                Given::Words(_) => Err("Paste the whole setup, from { to }".into()),
                Given::Problem(problem) => Err(problem),
            },
        }
    }

    fn pairs(&mut self) -> &mut Vec<Pair> {
        if self.sort == Sort::Program { &mut self.values } else { &mut self.headers }
    }
}

fn own(app: &mut App) -> &mut Own {
    app.services.own.get_or_insert_with(Own::default)
}

impl App {
    fn save_own(&mut self, tx: &mut Tx) {
        let form = own(self);
        match form.servers() {
            Err(problem) => form.problem = problem,
            Ok(mut servers) => {
                let known = form.id.take();
                self.services.own = None;
                match known {
                    Some(id) => self.remake_service(&id, servers.remove(0), tx),
                    None => self.take_services(servers, tx),
                }
            }
        }
    }

    fn remake_service(&mut self, id: &str, given: Server, tx: &mut Tx) {
        hub::close(id);
        self.state.write().remake_server(id, given);
        let Some(server) = self.state.read().server(id).cloned() else {
            return;
        };
        if !server.on && matches!(server.way, Way::Local { .. }) {
            self.services.waiting = vec![server];
        } else if server.on {
            hub::connect(id, &self.state, true);
        }
        tx.blur();
        self.tap(tx);
        tx.request_poll();
    }
}

fn pairs(pal: &Pal, kit: &Kit, form: &Own) -> El {
    let (all, title, more, hint) = match form.sort {
        Sort::Program => (&form.values, "Values the program needs", "Add a value", "API_KEY"),
        _ => (&form.headers, "Headers", "Add a header", "X-Team"),
    };
    let mut list = col().w_full().gap(8.0);
    for (at, pair) in all.iter().enumerate() {
        list = list.child(
            row()
                .key(format!("own-pair-{at}"))
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    field(
                        pal,
                        &pair.name,
                        entry(&pair.name, hint)
                            .label(format!("Name {}", at + 1))
                            .on_edit_opt(move |app: &mut App| own(app).pairs().get_mut(at).map(|pair| &mut pair.name))
                            .build(kit)
                            .key(format!("own-name-{at}")),
                    )
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0),
                )
                .child(
                    field(
                        pal,
                        &pair.value,
                        entry(&pair.value, "Value")
                            .label(format!("Value {}", at + 1))
                            .secure()
                            .on_edit_opt(move |app: &mut App| own(app).pairs().get_mut(at).map(|pair| &mut pair.value))
                            .build(kit)
                            .key(format!("own-value-{at}")),
                    )
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0),
                )
                .child(icon_button(pal, format!("own-drop-{at}"), &icons::CLOSE, "Remove this line").on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        let pairs = own(app).pairs();
                        if at < pairs.len() {
                            pairs.remove(at);
                        }
                        app.tap(tx);
                    },
                )),
        );
    }
    let at = all.len();
    let add = row().child(button(pal, "own-more", more, Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
        own(app).pairs().push(Pair::default());
        tx.focus(format!("own-name-{at}"), false);
    }));
    if all.is_empty() { add } else { named(pal, title, list.child(add)) }
}

fn words(pal: &Pal, kit: &Kit, key: &'static str, title: &'static str, edit: &TextEdit, hint: &str, at: fn(&mut Own) -> &mut TextEdit) -> El {
    let input = entry(edit, hint)
        .label(title)
        .on_edit(move |app: &mut App| at(own(app)))
        .on_submit(|app: &mut App, tx: &mut Tx| app.save_own(tx));
    let input = if key == "own-key" { input.secure() } else { input };
    named(pal, title, field(pal, edit, input.build(kit).key(key)).w_full())
}

pub fn form(pal: &Pal, kit: &Kit, form: &Own) -> El {
    let changes = form.id.is_some();
    let mut body = col().key("own-form").w_full().padding(16.0).gap(14.0).transition(unfold());
    if !changes {
        let sorts: &[(Sort, &str)] = if LOCAL {
            &[(Sort::Link, "Link"), (Sort::Program, "Program"), (Sort::Setup, "Setup text")]
        } else {
            &[(Sort::Link, "Link"), (Sort::Setup, "Setup text")]
        };
        let names: Vec<&str> = sorts.iter().map(|(_, name)| *name).collect();
        body = body.child(strong(TITLE, 14.5, pal.text)).child(
            row().w_full().child(
                SegmentedControl::new(&names, sorts.iter().position(|(sort, _)| *sort == form.sort))
                    .label("How to connect it")
                    .fit()
                    .on_pick(move |app: &mut App, at, tx: &mut Tx| {
                        let form = own(app);
                        form.sort = sorts[at].0;
                        form.problem.clear();
                        app.tap(tx);
                    })
                    .build(kit)
                    .key("own-sort"),
            ),
        );
    }
    let name = || words(pal, kit, "own-name", "Name", &form.name, "What to call it", |form| &mut form.name);
    body = match form.sort {
        Sort::Link => body
            .child(words(pal, kit, "own-link", "Link", &form.link, "https://example.com/mcp", |form| &mut form.link))
            .child(name())
            .child(words(pal, kit, "own-key", "Key or token, if it has one", &form.key, "Not needed when you sign in", |form| &mut form.key))
            .child(pairs(pal, kit, form)),
        Sort::Program => body
            .child(words(pal, kit, "own-command", "Command", &form.command, "npx -y @maker/server", |form| &mut form.command))
            .child(name())
            .child(pairs(pal, kit, form)),
        Sort::Setup => body.child(named(
            pal,
            "The setup from the service's guide. The one for Claude or Cursor works here",
            field(
                pal,
                &form.setup,
                TextArea::new(&form.setup)
                    .placeholder("{\n  \"mcpServers\": {\n    \"name\": { \"url\": \"https://example.com/mcp\" }\n  }\n}")
                    .on_edit(|app: &mut App| &mut own(app).setup)
                    .build(kit)
                    .key("own-setup"),
            )
            .w_full()
            .px(16.0)
            .min_h(144.0),
        )),
    };
    if !form.problem.is_empty() {
        body = body.child(label(form.problem.clone(), 13.0, pal.danger).w_full().wrap());
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .child(
                button(pal, "own-save", if changes { "Save" } else { "Add" }, Kind::Primary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.save_own(tx)),
            )
            .child(button(pal, "own-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.services.own = None;
                tx.blur();
            })),
    )
}

pub fn way_in(pal: &Pal) -> El {
    let hint = if LOCAL {
        "With a link, a program on this computer, or a setup copied from a guide"
    } else {
        "With a link, or a setup copied from a guide"
    };
    pressable(pal, line(pal, TITLE, hint, icon(&icons::PLUS, 18.0).color(pal.accent)), TITLE).on_press(
        |app: &mut App, tx: &mut Tx| {
            app.services.own = Some(Own::default());
            tx.focus("own-link", false);
        },
    )
}

pub fn change(pal: &Pal, id: &str) -> El {
    let id = id.to_string();
    button(pal, "mcp-change", "Change", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
        let form = app.state.read().server(&id).map(Own::of);
        app.services.own = form;
        app.tap(tx);
    })
}
