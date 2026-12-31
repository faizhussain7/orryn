use rune::{El, TextEdit, Tx, col, row};
use rune_kit::{Kit, SegmentedControl, Spinner, Switch};

use super::super::motion::{LOOP, chevron, unfold};
use super::super::theme::{Kind, Pal, button, entry, field, label, pill, strong};
use super::super::{App, shares};
use super::fetch::{Fetch, Got};
use super::own::{self, Own};
use super::rows::{card, group, line, waits};
use crate::access::Access;
use crate::mcp::add::{self, Found, Given};
use crate::mcp::signin::Client;
use crate::mcp::{self as hub, LOCAL, Phase, Rule, Server, TYPED_PORT, Tool, Way};

pub(super) const RULES: [(Rule, &str); 3] = [(Rule::Allow, "Allow"), (Rule::Ask, "Ask"), (Rule::Off, "Off")];
const TRY: [&str; 5] = ["Notion", "GitHub", "Linear", "Stripe", "Sentry"];

#[derive(Default)]
pub struct Services {
    link: TextEdit,
    key: TextEdit,
    client: TextEdit,
    secret: TextEdit,
    pub open: Option<String>,
    pub listed: Option<bool>,
    keyed: bool,
    pub waiting: Vec<Server>,
    searched: String,
    pub found: Fetch<Vec<Found>>,
    pub own: Option<Own>,
}

impl Services {
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    fn turn_to(&mut self, id: Option<String>) {
        self.open = id;
        self.listed = None;
        self.keyed = false;
        self.own = None;
        self.key.clear();
        self.client.clear();
        self.secret.clear();
    }

    pub fn sample(words: &str, found: Vec<Found>) -> Self {
        Self {
            link: TextEdit::new(words),
            searched: words.into(),
            found: Fetch::of(Got::Here(found)),
            ..Self::default()
        }
    }
}

impl App {
    fn add_service(&mut self, tx: &mut Tx) {
        let text = self.services.link.text.trim().to_string();
        if text.is_empty() {
            return tx.focus("mcp-link", false);
        }
        match add::read(&text) {
            Given::Servers(servers) => {
                self.services.link.clear();
                self.services.found.clear();
                self.take_services(servers, tx);
            }
            Given::Words(words) => self.search_services(words, tx),
            Given::Problem(problem) => self.say(problem, tx),
        }
    }

    pub(super) fn take_services(&mut self, servers: Vec<Server>, tx: &mut Tx) {
        let (programs, links): (Vec<_>, Vec<_>) =
            servers.into_iter().partition(|server| matches!(server.way, Way::Local { .. }));
        self.services.waiting = programs;
        self.join_services(links, tx);
    }

    fn search_services(&mut self, words: String, tx: &mut Tx) {
        self.services.searched = words.clone();
        let wake = self.wake();
        self.services.found.start(wake, move || add::search(&words));
        tx.blur();
        tx.request_poll();
    }

    pub(super) fn join_services(&mut self, servers: Vec<Server>, tx: &mut Tx) {
        let asked = servers.len() == 1;
        for server in servers {
            let id = self.state.write().add_server(server);
            self.state.write().change_server(&id, |server| server.on = true);
            if self.state.read().server(&id).is_some_and(|server| missing(server).is_none()) {
                hub::connect(&id, &self.state, asked);
            }
            self.services.turn_to(Some(id));
        }
        tx.blur();
        self.tap(tx);
        tx.request_poll();
    }

    fn turn_service(&mut self, id: &str, tx: &mut Tx) {
        let Some(server) = self.state.read().server(id).cloned() else {
            return;
        };
        let on = !server.on;
        if on && matches!(server.way, Way::Local { .. }) && server.tools.is_empty() {
            self.services.waiting = vec![server];
            return;
        }
        self.state.write().change_server(id, |server| server.on = on);
        if !on {
            hub::close(id);
        } else if server.tools.is_empty() {
            hub::connect(id, &self.state, true);
            self.services.turn_to(Some(id.to_string()));
        }
        self.tap(tx);
        tx.request_poll();
    }

    fn save_key(&mut self, id: &str, tx: &mut Tx) {
        let key = self.services.key.text.trim().to_string();
        if key.is_empty() {
            return tx.focus("mcp-key", false);
        }
        self.state.write().change_server(id, |server| match &mut server.way {
            Way::Link { headers, .. } => {
                headers.insert(add::KEY.into(), add::bearer(&key));
                server.pass = None;
            }
            Way::Local { env, .. } => {
                if let Some(value) = env.values_mut().find(|value| value.is_empty()) {
                    *value = key;
                }
            }
        });
        self.services.key.clear();
        self.services.keyed = false;
        if self.state.read().server(id).is_some_and(|server| missing(server).is_none()) {
            hub::connect(id, &self.state, true);
            tx.blur();
        }
        tx.request_poll();
    }

    fn save_client(&mut self, id: &str, issuer: String, tx: &mut Tx) {
        let client = self.services.client.text.trim().to_string();
        if client.is_empty() {
            return tx.focus("mcp-client", false);
        }
        let secret = self.services.secret.text.trim().to_string();
        self.state.write().change_server(id, |server| {
            server.client = Some(Client { issuer, id: client, secret, port: TYPED_PORT, typed: true, ..Client::default() });
        });
        self.services.client.clear();
        self.services.secret.clear();
        hub::connect(id, &self.state, true);
        tx.blur();
        tx.request_poll();
    }
}

fn missing(server: &Server) -> Option<&str> {
    match &server.way {
        Way::Local { env, .. } => env.iter().find(|(_, value)| value.is_empty()).map(|(name, _)| name.as_str()),
        Way::Link { .. } => None,
    }
}

fn status(pal: &Pal, server: &Server, phase: &Phase) -> (String, rune::Color) {
    let words = match phase {
        _ if !server.on => return ("Off".into(), pal.muted),
        Phase::Busy => "Connecting…",
        Phase::Browser(_) => "Finish signing in in your browser",
        Phase::SignIn => "Sign in to use it",
        Phase::Client(_) => "Needs a client ID",
        Phase::Key => "Needs a key",
        Phase::Failed(words) => return (words.clone(), pal.danger),
        Phase::Idle | Phase::Ready => {
            let used = server.tools.iter().filter(|tool| server.rule(&tool.name) != Rule::Off).count();
            let words = match (used, server.tools.len()) {
                (_, 0) if !server.shares.is_empty() => shares::counted(&server.shares).unwrap_or_default(),
                (_, 0) if *phase == Phase::Ready => "Connected. It offers no tools".into(),
                (_, 0) => "Not connected yet".into(),
                (1, 1) => "1 tool".into(),
                (used, all) if used == all => format!("{all} tools"),
                (used, all) => format!("{used} of {all} tools"),
            };
            return (words, pal.muted);
        }
    };
    (words.into(), pal.accent)
}

fn rules(kit: &Kit, key: String, name: &str, now: Option<Rule>, id: &str, tools: Vec<String>) -> El {
    let id = id.to_string();
    let at = now.and_then(|now| RULES.iter().position(|(rule, _)| *rule == now));
    SegmentedControl::new(&RULES.map(|(_, title)| title), at)
        .label(name)
        .fit()
        .on_pick(move |app: &mut App, at, tx: &mut Tx| {
            app.state.write().change_server(&id, |server| {
                for tool in &tools {
                    server.set_rule(tool, RULES[at].0);
                }
            });
            app.tap(tx);
        })
        .build(kit)
        .key(key)
        .shrink()
}

fn tool_row(pal: &Pal, kit: &Kit, server: &Server, tool: &Tool) -> El {
    let rule = server.rule(&tool.name);
    let shown = tool.shown();
    let mut row_of = col().w_full().px(16.0).py(10.0).gap(6.0).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                label(shown.clone(), 13.5, if rule == Rule::Off { pal.muted } else { pal.text })
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            )
            .child(rules(
                kit,
                format!("mcp-rule-{}-{}", server.id, tool.name),
                &shown,
                Some(rule),
                &server.id,
                vec![tool.name.clone()],
            )),
    );
    if !tool.about.is_empty() {
        row_of = row_of.child(label(tool.about.clone(), 12.5, pal.muted).w_full().wrap().max_lines(2));
    }
    row_of
}

fn tools(app: &App, pal: &Pal, kit: &Kit, server: &Server, reads: bool) -> Option<El> {
    let these: Vec<&Tool> = server.tools.iter().filter(|tool| tool.reads == reads).collect();
    let first = server.rule(&these.first()?.name);
    let same = these.iter().all(|tool| server.rule(&tool.name) == first).then_some(first);
    let open = app.services.listed == Some(reads);
    let title = match (reads, these.len() == server.tools.len()) {
        (true, _) => "Read only",
        (false, true) => "All tools",
        (false, false) => "Can change",
    };
    let count = if these.len() == 1 { "1 tool".to_string() } else { format!("{} tools", these.len()) };
    let head = row()
        .w_full()
        .min_h(56.0)
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .key(format!("mcp-tools-{reads}"))
                .role("button")
                .label(format!("{title}, {count}"))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(10.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    let open = app.services.listed == Some(reads);
                    app.services.listed = (!open).then_some(reads);
                    app.tap(tx);
                })
                .child(chevron(pal, &format!("mcp-tools-{reads}"), open))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(title, 14.0, pal.text).w_full().wrap())
                        .child(label(count, 12.5, pal.muted)),
                ),
        )
        .child(rules(
            kit,
            format!("mcp-rules-{reads}"),
            &format!("{title}, all of them"),
            same,
            &server.id,
            these.iter().map(|tool| tool.name.clone()).collect(),
        ));
    let mut all = col().w_full().shrink().child(head);
    if open {
        all = all.child(
            col()
                .key(format!("mcp-list-{reads}"))
                .w_full()
                .pl(22.0)
                .pb(8.0)
                .transition(unfold())
                .children(these.into_iter().map(|tool| tool_row(pal, kit, server, tool))),
        );
    }
    Some(all)
}

fn shared(pal: &Pal, server: &Server) -> Option<El> {
    let count = shares::counted(&server.shares)?;
    let see = button(pal, "mcp-shares", "See them", Kind::Secondary).shrink().on_press(|app: &mut App, tx: &mut Tx| app.open_shares(tx));
    Some(line(pal, count, "In the chat, write / for prompts and @ for files", see))
}

fn secret(pal: &Pal, kit: &Kit, key: &'static str, edit: &TextEdit, hint: &str, at: fn(&mut App) -> &mut TextEdit, id: &str) -> El {
    let id = id.to_string();
    let input = entry(edit, hint)
        .secure()
        .on_edit(at)
        .on_submit(move |app: &mut App, tx: &mut Tx| app.save_key(&id, tx))
        .build(kit)
        .key(key);
    field(pal, edit, input).w_full()
}

fn key_form(app: &App, pal: &Pal, kit: &Kit, server: &Server, named: &str, about: &str) -> El {
    let id = server.id.clone();
    col()
        .key("mcp-key-form")
        .w_full()
        .gap(10.0)
        .child(label(about, 13.0, pal.secondary).w_full().wrap())
        .child(secret(pal, kit, "mcp-key", &app.services.key, named, |app| &mut app.services.key, &server.id))
        .child(row().child(
            button(pal, "mcp-key-save", "Save key", Kind::Primary)
                .on_press(move |app: &mut App, tx: &mut Tx| app.save_key(&id, tx)),
        ))
}

fn client_form(app: &App, pal: &Pal, kit: &Kit, server: &Server, issuer: &str, other: El) -> El {
    let back = format!("http://127.0.0.1:{TYPED_PORT}/callback");
    let (id, submit, issuer) = (server.id.clone(), server.id.clone(), issuer.to_string());
    let kept = issuer.clone();
    col()
        .key("mcp-client-form")
        .w_full()
        .gap(10.0)
        .child(
            label(
                format!(
                    "If {} gives out keys or tokens, using one is the easy way. Or make an app in its developer settings with this return address, and paste the client ID you get.",
                    server.name
                ),
                13.0,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(label(back.clone(), 13.0, pal.text).grow(1.0).min_w(0.0).wrap())
                .child(button(pal, "mcp-back-copy", "Copy", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
                    tx.copy(back.clone());
                    app.say("Return address copied", tx);
                })),
        )
        .child(
            field(
                pal,
                &app.services.client,
                entry(&app.services.client, "Client ID")
                    .on_edit(|app: &mut App| &mut app.services.client)
                    .on_submit(|_: &mut App, tx: &mut Tx| tx.focus("mcp-secret", false))
                    .build(kit)
                    .key("mcp-client"),
            )
            .w_full(),
        )
        .child(
            field(
                pal,
                &app.services.secret,
                entry(&app.services.secret, "Client secret, if it has one")
                    .secure()
                    .on_edit(|app: &mut App| &mut app.services.secret)
                    .on_submit(move |app: &mut App, tx: &mut Tx| app.save_client(&submit, kept.clone(), tx))
                    .build(kit)
                    .key("mcp-secret"),
            )
            .w_full(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(
                    button(pal, "mcp-client-save", "Save and sign in", Kind::Primary)
                        .on_press(move |app: &mut App, tx: &mut Tx| app.save_client(&id, issuer.clone(), tx)),
                )
                .child(other),
        )
}

fn connect(pal: &Pal, id: &str, title: &'static str, kind: Kind) -> El {
    let id = id.to_string();
    button(pal, "mcp-connect", title, kind).on_press(move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_server(&id, |server| server.on = true);
        hub::connect(&id, &app.state, true);
        app.tap(tx);
        tx.request_poll();
    })
}

fn waiting(pal: &Pal, kit: &Kit, words: &str, id: &str, page: Option<String>) -> El {
    let id = id.to_string();
    waits(pal, kit, words, page, move |_| hub::cancel(&id))
}

fn inside(app: &App, pal: &Pal, kit: &Kit, server: &Server, phase: &Phase) -> El {
    if let Some(form) = app.services.own.as_ref().filter(|form| form.id.as_ref() == Some(&server.id)) {
        return own::form(pal, kit, form);
    }
    let linked = matches!(server.way, Way::Link { .. });
    let id = &server.id;
    let say = |words: &str| label(words, 13.0, pal.secondary).w_full().wrap();
    let use_key = || {
        button(pal, "mcp-keyed", "Use a key", Kind::Secondary).on_press(|app: &mut App, tx: &mut Tx| {
            app.services.keyed = true;
            tx.focus("mcp-key", false);
        })
    };
    let mut top = col().w_full().px(16.0).pb(12.0).gap(12.0).child(label(server.place(), 12.5, pal.muted).w_full().wrap().selectable(true));
    if let Some(name) = missing(server) {
        top = top.child(key_form(app, pal, kit, server, name, &format!("This program needs {name} before it can start.")));
    } else if app.services.keyed {
        top = top.child(key_form(app, pal, kit, server, "Key", "Paste a key or token from the settings of this service."));
    } else {
        match phase {
            Phase::Busy => top = top.child(waiting(pal, kit, "Connecting…", id, None)),
            Phase::Browser(page) => {
                top = top.child(waiting(pal, kit, "Sign in in your browser, then come back here.", id, Some(page.clone())));
            }
            Phase::SignIn => {
                top = top.child(say("Your browser opens for this. Orryn never sees your password.")).child(
                    row().w_full().gap(8.0).flex_wrap().child(connect(pal, id, "Sign in", Kind::Primary)).child(use_key()),
                );
            }
            Phase::Client(issuer) => top = top.child(client_form(app, pal, kit, server, issuer, use_key())),
            Phase::Key => {
                top = top.child(key_form(app, pal, kit, server, "Key", "Paste a key or token from the settings of this service."));
            }
            Phase::Failed(words) => {
                let mut acts = row().w_full().gap(8.0).flex_wrap().child(connect(pal, id, "Try again", Kind::Primary));
                if linked {
                    acts = acts.child(use_key());
                }
                top = top.child(label(words.clone(), 13.0, pal.danger).w_full().wrap()).child(acts);
            }
            Phase::Idle | Phase::Ready if server.tools.is_empty() && server.shares.is_empty() && server.on => {
                top = top.child(row().child(connect(pal, id, "Connect", Kind::Primary)));
            }
            Phase::Idle | Phase::Ready => {}
        }
    }
    let mut body = col().key(format!("mcp-inside-{id}")).w_full().transition(unfold()).child(top);
    if server.on {
        body = body.children(tools(app, pal, kit, server, true)).children(tools(app, pal, kit, server, false)).children(shared(pal, server));
    }
    let (out, gone) = (id.clone(), id.clone());
    let mut acts = row().w_full().px(16.0).pt(4.0).pb(16.0).gap(8.0).flex_wrap();
    if server.on && !(server.tools.is_empty() && server.shares.is_empty()) && matches!(phase, Phase::Idle | Phase::Ready) {
        acts = acts.child(connect(pal, id, "Check for changes", Kind::Secondary));
    }
    acts = acts.child(own::change(pal, id));
    if server.pass.is_some() {
        acts = acts.child(button(pal, "mcp-out", "Sign out", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
            hub::sign_out(&out, &app.state);
            app.say("Signed out", tx);
        }));
    }
    body.child(acts.child(button(pal, "mcp-remove", "Remove", Kind::Danger).on_press(move |app: &mut App, tx: &mut Tx| {
        hub::forget(&gone, &app.state);
        app.services.turn_to(None);
        app.say("Removed", tx);
    })))
}

fn one(app: &App, pal: &Pal, kit: &Kit, server: &Server) -> El {
    let phase = hub::phase(&server.id);
    let open = app.services.open.as_ref() == Some(&server.id);
    let (words, ink) = status(pal, server, &phase);
    let (id, turned) = (server.id.clone(), server.id.clone());
    let head = row()
        .w_full()
        .min_h(64.0)
        .pl(16.0)
        .pr(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .key(format!("mcp-open-{id}"))
                .role("button")
                .label(format!("{}, {words}", server.name))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    let open = app.services.open.as_ref() == Some(&id);
                    app.services.turn_to((!open).then(|| id.clone()));
                    app.tap(tx);
                })
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(server.name.clone(), 14.0, if server.on { pal.text } else { pal.muted }).w_full().truncate())
                        .child(label(words, 12.5, ink).w_full().wrap().max_lines(2)),
                )
                .child(chevron(pal, &format!("mcp-{}", server.id), open)),
        )
        .child(
            Switch::new(server.on)
                .label(server.name.clone())
                .hide_label()
                .on_toggle_tx(move |app: &mut App, tx: &mut Tx| app.turn_service(&turned, tx))
                .build(kit)
                .key(format!("mcp-on-{}", server.id)),
        );
    let mut all = col().key(format!("mcp-{}", server.id)).w_full().shrink().child(head);
    if open {
        all = all.child(inside(app, pal, kit, server, &phase));
    }
    all
}

fn asks(pal: &Pal, server: &Server, at: usize) -> El {
    let given = match &server.way {
        Way::Local { env, .. } if !env.is_empty() => {
            format!("It is given {}", env.keys().cloned().collect::<Vec<_>>().join(", "))
        }
        _ => String::new(),
    };
    let mut body = col()
        .key(format!("mcp-ask-{}", server.id))
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .child(strong(format!("Run {} on this computer?", server.name), 14.5, pal.text).w_full().wrap())
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(12.0)
                .fill(pal.raised)
                .child(label(server.place(), 13.0, pal.text).grow(1.0).min_w(0.0).wrap().selectable(true)),
        );
    if !given.is_empty() {
        body = body.child(label(given, 12.5, pal.muted).w_full().wrap());
    }
    body.child(
        label(
            "This starts a program that can do anything you can do here. Go on only if you trust who made it.",
            13.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    )
    .child(
        row()
            .w_full()
            .gap(8.0)
            .child(button(pal, format!("mcp-run-{at}"), "Run it", Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| {
                if at < app.services.waiting.len() {
                    let server = app.services.waiting.remove(at);
                    app.join_services(vec![server], tx);
                }
            }))
            .child(button(pal, format!("mcp-skip-{at}"), "Cancel", Kind::Ghost).on_press(move |app: &mut App, tx: &mut Tx| {
                if at < app.services.waiting.len() {
                    app.services.waiting.remove(at);
                }
                app.tap(tx);
            })),
    )
}

fn result(app: &App, pal: &Pal, found: &Found) -> El {
    let known = app.state.read().servers.iter().any(|server| matches!(&server.way, Way::Link { url, .. } if *url == found.url));
    let picked = found.clone();
    let end = if known {
        label("Added", 13.0, pal.muted)
    } else {
        button(pal, format!("mcp-add-{}", found.url), "Add", Kind::Secondary)
            .label(format!("Add {} from {}", found.name, found.maker))
            .on_press(move |app: &mut App, tx: &mut Tx| app.join_services(vec![picked.server()], tx))
    };
    row()
        .key(format!("mcp-found-{}", found.url))
        .w_full()
        .min_h(64.0)
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(label(found.name.clone(), 14.0, pal.text).w_full().wrap())
                .child(label(found.maker.clone(), 12.5, pal.accent).w_full().truncate())
                .children(
                    (!found.about.is_empty())
                        .then(|| label(found.about.clone(), 12.5, pal.muted).w_full().wrap().max_lines(2)),
                ),
        )
        .child(end.shrink())
}

fn results(app: &App, pal: &Pal, kit: &Kit) -> Option<El> {
    let words = &app.services.searched;
    let told = |words: String| card(pal, [label(words, 13.5, pal.secondary).w_full().wrap().padding(16.0)]);
    Some(match &*app.services.found.now() {
        Got::Nothing => return None,
        Got::Busy => card(
            pal,
            [row()
                .w_full()
                .padding(16.0)
                .gap(10.0)
                .center_y()
                .child(Spinner::new().fps(LOOP).build(kit).size(14.0, 14.0).shrink())
                .child(label(format!("Looking for {words}…"), 13.5, pal.secondary).grow(1.0).min_w(0.0).truncate())],
        ),
        Got::Problem(problem) => told(problem.clone()),
        Got::Here(found) if found.is_empty() => {
            told(format!("Nothing called \"{words}\" is in the MCP registry. If you have its link, paste it above."))
        }
        Got::Here(found) => group(
            pal,
            "From the MCP registry",
            "Anyone can list a service there. Check who made it before you sign in.",
            found.iter().map(|one| result(app, pal, one)),
        ),
    })
}

fn box_of(app: &App, pal: &Pal, kit: &Kit) -> El {
    let services = &app.services;
    let hint = if LOCAL { "Link, name or command" } else { "Link or name" };
    let filled = !services.link.text.trim().is_empty();
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            field(
                pal,
                &services.link,
                entry(&services.link, hint)
                    .on_edit(|app: &mut App| &mut app.services.link)
                    .on_submit(|app: &mut App, tx: &mut Tx| app.add_service(tx))
                    .build(kit)
                    .key("mcp-link"),
            )
            .grow(1.0)
            .min_w(0.0),
        )
        .child(
            button(pal, "mcp-add", "Add", if filled { Kind::Primary } else { Kind::Secondary })
                .on_press(|app: &mut App, tx: &mut Tx| app.add_service(tx)),
        )
}

pub(super) fn wait_for_yes(app: &App, pal: &Pal) -> El {
    card(pal, app.services.waiting.iter().enumerate().map(|(at, server)| asks(pal, server, at)))
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let servers = app.state.read().servers.clone();
    let services = &app.services;
    let mut top = col()
        .w_full()
        .shrink()
        .gap(12.0)
        .child(
            label(
                "Connect a service like Notion or GitHub, and Orryn can use it for you. Only what a request needs is sent to that service.",
                14.0,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        )
        .child(box_of(app, pal, kit));
    let results = results(app, pal, kit);
    if servers.is_empty() && results.is_none() && services.waiting.is_empty() {
        top = top.child(row().w_full().gap(8.0).flex_wrap().children(TRY.map(|name| {
            pill(pal, format!("mcp-try-{name}"), name, false).label(format!("Search for {name}")).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.services.link = TextEdit::new(name);
                    app.search_services(name.into(), tx);
                },
            )
        })));
    }
    let mut parts = vec![top];
    if !services.waiting.is_empty() {
        parts.push(wait_for_yes(app, pal));
    }
    if let Some(results) = results {
        parts.push(col().w_full().shrink().gap(4.0).child(results).child(row().w_full().justify_end().child(
            button(pal, "mcp-found-close", "Close results", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.services.found.clear();
                app.services.link.clear();
                app.tap(tx);
            }),
        )));
    }
    parts.push(card(
        pal,
        [match services.own.as_ref().filter(|form| form.id.is_none()) {
            Some(form) => own::form(pal, kit, form),
            None => own::way_in(pal),
        }],
    ));
    let access = app.state.read().settings.access;
    if !servers.is_empty() {
        parts.push(group(
            pal,
            "Your services",
            if access == Access::Full {
                "Full access is on in Assistant, so Orryn uses these tools without asking. Off still hides a tool."
            } else {
                "Allow runs a tool without asking, unless the same reply has read something else. Ask shows you each request first. Off hides the tool."
            },
            servers.iter().map(|server| one(app, pal, kit, server)),
        ));
    }
    if !app.state.read().settings.use_tools {
        parts.push(super::without_tools(pal));
    }
    parts
}
