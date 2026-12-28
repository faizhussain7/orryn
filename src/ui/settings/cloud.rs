use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, SegmentedControl, Switch};

use super::super::motion::{chevron, unfold};
use super::super::theme::{Kind, Pal, button, chip, entry, field, find, finder, icon_button, label, marked, pill};
use super::super::{App, icons};
use super::mcp::RULES;
use super::rows::{group, line, pressable, switch, waits};
use crate::cloud::{self as hub, Account, Model, Phase, Service};
use crate::mcp::Rule;

const SHOWN: usize = 30;
const FREE: [Service; 3] = [Service::OpenRouter, Service::Gemini, Service::Groq];
const OWN: [Service; 4] = [Service::ChatGpt, Service::Claude, Service::OpenAi, Service::Other];

#[derive(Default)]
pub struct Clouds {
    key: TextEdit,
    link: TextEdit,
    find: TextEdit,
    pub open: Option<String>,
    pub keyed: bool,
    pub welcome: bool,
    free: bool,
    awaited: Option<Service>,
}

impl Clouds {
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    fn turn_to(&mut self, id: Option<String>) {
        *self = Self { open: id, ..Self::default() };
    }
}

impl App {
    pub fn watch_clouds(&mut self) -> bool {
        if !hub::changed() {
            return false;
        }
        if let Some(service) = self.clouds.awaited
            && hub::phase(&hub::door(service)) == Phase::Idle
        {
            let new = self.state.read().clouds.iter().rev().find(|one| one.service == service).map(|one| one.id.clone());
            if new.is_some() {
                self.clouds.turn_to(new);
                self.clouds.welcome = service == Service::ChatGpt;
            }
            self.clouds.awaited = None;
        }
        true
    }

    fn enter_cloud(&mut self, service: Service, tx: &mut Tx) {
        let known = self.state.read().clouds.iter().any(|one| one.service == service);
        self.clouds.awaited = (!known).then_some(service);
        hub::sign_in(service, &self.state);
        self.tap(tx);
        tx.request_poll();
    }

    fn join_cloud(&mut self, service: Service, tx: &mut Tx) {
        let key = self.clouds.key.text.trim().to_string();
        let base = if service == Service::Other {
            match hub::address(&self.clouds.link.text) {
                Ok(base) => base,
                Err(problem) => {
                    self.say(problem, tx);
                    return tx.focus("cloud-link", false);
                }
            }
        } else if key.is_empty() {
            return tx.focus("cloud-key", false);
        } else {
            String::new()
        };
        self.clouds.awaited = Some(service);
        hub::join(service, &base, &key, &self.state);
        tx.blur();
        tx.request_poll();
    }

    fn change_cloud_key(&mut self, id: &str, tx: &mut Tx) {
        let key = self.clouds.key.text.trim().to_string();
        if key.is_empty() {
            return tx.focus("cloud-key", false);
        }
        self.state.write().change_cloud(id, |account| account.key = key);
        self.clouds.key.clear();
        self.clouds.keyed = false;
        hub::refresh(id, &self.state);
        tx.blur();
        tx.request_poll();
    }

    fn use_cloud(&mut self, account: &str, model: &str, tx: &mut Tx) {
        self.state.write().change_cloud(account, |account| {
            if !account.picked.iter().any(|picked| picked == model) {
                account.picked.push(model.to_string());
            }
        });
        self.select_model(hub::model_id(account, model), tx);
        tx.request_poll();
    }
}

fn status(app: &App, pal: &Pal, account: &Account, phase: &Phase) -> (String, rune::Color) {
    match phase {
        Phase::Busy => return ("Getting its models…".into(), pal.accent),
        Phase::Browser(_) => return ("Finish signing in in your browser".into(), pal.accent),
        Phase::Failed(words) => return (words.clone(), pal.danger),
        Phase::Idle if !account.open() => return ("Sign in to use it".into(), pal.accent),
        Phase::Idle => {}
    }
    let state = app.state.read();
    let used = state.in_cloud().filter(|(now, _)| now.id == account.id).map(|(_, model)| model.name.as_str());
    let left = hub::left(&account.id).and_then(|limits| limits.words());
    let words = match (used, left) {
        (Some(name), Some(left)) => format!("Using {name} · {left}"),
        (Some(name), None) => format!("Using {name}"),
        (None, Some(left)) => left,
        (None, None) if account.models.len() == 1 => "1 model".into(),
        (None, None) => format!("{} models", account.models.len()),
    };
    (words, pal.muted)
}

fn head(pal: &Pal, id: String, title: &str, words: String, ink: rune::Color, open: bool) -> El {
    let key = format!("cloud-{id}");
    row()
        .key(format!("cloud-open-{id}"))
        .role("button")
        .label(format!("{title}, {words}"))
        .focusable(true)
        .w_full()
        .min_h(64.0)
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .hover(pal.raised.alpha(0.5))
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let open = app.clouds.open.as_ref() == Some(&id);
            app.clouds.turn_to((!open).then(|| id.clone()));
            app.tap(tx);
        })
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 14.0, pal.text).w_full().truncate())
                .child(label(words, 12.5, ink).w_full().wrap().max_lines(3)),
        )
        .child(chevron(pal, &key, open))
}

fn said(pal: &Pal, words: &str) -> El {
    label(words, 13.0, pal.secondary).w_full().wrap()
}

fn key_field(app: &App, pal: &Pal, kit: &Kit, hint: &str, save: impl Fn(&mut App, &mut Tx) + Send + Sync + 'static) -> El {
    let input = entry(&app.clouds.key, hint)
        .secure()
        .on_edit(|app: &mut App| &mut app.clouds.key)
        .on_submit(save)
        .build(kit)
        .key("cloud-key");
    field(pal, &app.clouds.key, input).w_full()
}

fn get_key(pal: &Pal, service: Service) -> Option<El> {
    let page = service.facts().keys;
    (!page.is_empty()).then(|| {
        button(pal, "cloud-get-key", "Get a key", Kind::Ghost)
            .on_press(move |app: &mut App, tx: &mut Tx| app.visit(page, tx))
    })
}

fn sign_in(pal: &Pal, service: Service, title: &'static str) -> El {
    let door = match service {
        Service::ChatGpt => marked(pal, "cloud-sign-in", &icons::CHATGPT, title, Kind::Primary),
        _ => button(pal, "cloud-sign-in", title, Kind::Primary),
    };
    door.on_press(move |app: &mut App, tx: &mut Tx| app.enter_cloud(service, tx))
}

fn waiting(pal: &Pal, kit: &Kit, phase: &Phase, id: String) -> Option<El> {
    let (words, page) = match phase {
        Phase::Busy => ("Connecting…", None),
        Phase::Browser(page) => ("Sign in in your browser, then come back here.", Some(page.clone())),
        _ => return None,
    };
    Some(waits(pal, kit, words, page, move |app| {
        app.clouds.awaited = None;
        hub::cancel(&id);
    }))
}

fn form(app: &App, pal: &Pal, kit: &Kit, service: Service) -> El {
    let facts = service.facts();
    let phase = hub::phase(&hub::door(service));
    let mut body = col().w_full().px(16.0).pb(16.0).gap(12.0);
    if !facts.free.is_empty() {
        body = body.child(said(pal, facts.free));
    }
    body = body.child(said(pal, facts.data));
    if let Some(waiting) = waiting(pal, kit, &phase, hub::door(service)) {
        return body.child(waiting);
    }
    if let Phase::Failed(words) = &phase {
        body = body.child(label(words.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    let mut acts = row().w_full().gap(8.0).flex_wrap();
    let join = move |app: &mut App, tx: &mut Tx| app.join_cloud(service, tx);
    if service.signs_in() && !app.clouds.keyed {
        let title = if service == Service::ChatGpt { "Continue with ChatGPT" } else { "Sign in" };
        acts = acts.child(sign_in(pal, service, title));
        if service.takes_key() {
            acts = acts.child(button(pal, "cloud-keyed", "Use a key", Kind::Secondary).on_press(
                |app: &mut App, tx: &mut Tx| {
                    app.clouds.keyed = true;
                    tx.focus("cloud-key", false);
                },
            ));
        }
        return body.child(acts);
    }
    if service == Service::Other {
        let input = entry(&app.clouds.link, "Address, like localhost:11434")
            .on_edit(|app: &mut App| &mut app.clouds.link)
            .on_submit(join)
            .build(kit)
            .key("cloud-link");
        body = body.child(field(pal, &app.clouds.link, input).w_full());
    }
    let hint = if service == Service::Other { "Key, if it needs one" } else { "Key" };
    body.child(key_field(app, pal, kit, hint, join)).child(
        acts.child(button(pal, "cloud-join", "Connect", Kind::Primary).on_press(join)).children(get_key(pal, service)),
    )
}

fn offer(app: &App, pal: &Pal, kit: &Kit, service: Service) -> El {
    let facts = service.facts();
    let door = hub::door(service);
    let open = app.clouds.open.as_ref() == Some(&door);
    let mut all = col()
        .key(format!("cloud-offer-{service:?}"))
        .w_full()
        .shrink()
        .child(head(pal, door, facts.name, facts.about.into(), pal.muted, open));
    if open {
        all = all.child(form(app, pal, kit, service).key(format!("cloud-form-{service:?}")).transition(unfold()));
    }
    all
}

fn count(tokens: u32) -> String {
    match tokens {
        0..=999 => tokens.to_string(),
        1_000..=999_999 => format!("{}k", tokens / 1_000),
        _ => format!("{}M", tokens / 1_000_000),
    }
}

fn traits(model: &Model) -> String {
    let mut parts = Vec::new();
    if model.context > 0 {
        parts.push(format!("Holds {} tokens", count(model.context)));
    }
    if model.sees {
        parts.push("Sees photos".into());
    }
    if !model.tools {
        parts.push("No tools".into());
    }
    parts.join(" · ")
}

fn model_row(app: &App, pal: &Pal, account: &Account, model: &Model) -> El {
    let id = hub::model_id(&account.id, &model.id);
    let on = app.state.read().settings.active_model.as_ref() == Some(&id);
    let picked = account.picked.contains(&model.id);
    let (at, of) = (model.id.clone(), account.id.clone());
    let detail = traits(model);
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(label(model.name.clone(), 13.5, if on { pal.accent } else { pal.text }).w_full().wrap().max_lines(2));
    if !detail.is_empty() {
        words = words.child(label(detail, 12.0, pal.muted).w_full().wrap());
    }
    let press = row()
        .key(format!("cloud-use-{}", model.id))
        .role("button")
        .a11y_selected(on)
        .label(format!("Use {}", model.name))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(52.0)
        .py(8.0)
        .gap(10.0)
        .center_y()
        .on_press(move |app: &mut App, tx: &mut Tx| app.use_cloud(&of, &at, tx))
        .child(words)
        .children(model.free.then(|| chip("Free", pal.success, pal.success.alpha(0.14))));
    let mut line = row().w_full().px(16.0).gap(4.0).center_y().hover(pal.raised.alpha(0.5)).child(press);
    if on {
        line = line.child(row().size(40.0, 40.0).center().child(icon(&icons::CHECK, 18.0).color(pal.accent)));
    } else if picked {
        let (at, of) = (model.id.clone(), account.id.clone());
        line = line.child(
            icon_button(pal, format!("cloud-drop-{}", model.id), &icons::CLOSE, "Take out of the model list").on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.state.write().change_cloud(&of, |account| account.picked.retain(|picked| *picked != at));
                    app.tap(tx);
                },
            ),
        );
    }
    line
}

fn models(app: &App, pal: &Pal, kit: &Kit, account: &Account) -> El {
    let words = app.clouds.find.text.trim().to_lowercase();
    let some_free = account.models.iter().any(|model| model.free) && account.models.iter().any(|model| !model.free);
    let free = app.clouds.free && some_free;
    let fits = |model: &&Model| {
        let hay = format!("{} {}", model.name, model.id).to_lowercase();
        (!free || model.free) && words.split_whitespace().all(|word| hay.contains(word))
    };
    let (mine, rest): (Vec<_>, Vec<_>) =
        account.models.iter().filter(fits).partition(|model| account.picked.contains(&model.id));
    let all = mine.len() + rest.len();
    let mut list = col().w_full().shrink().gap(4.0);
    if account.models.len() > 8 {
        let input = finder(&app.clouds.find, "Find a model")
            .on_edit(|app: &mut App| &mut app.clouds.find)
            .build(kit)
            .key("cloud-find");
        let mut tools = row().w_full().px(16.0).pb(4.0).gap(8.0).center_y().child(
            find(pal, &app.clouds.find, input).grow(1.0).min_w(0.0),
        );
        if some_free {
            tools = tools.child(pill(pal, "cloud-free", "Free", free).on_press(|app: &mut App, tx: &mut Tx| {
                app.clouds.free = !app.clouds.free;
                app.tap(tx);
            }));
        }
        list = list.child(tools);
    }
    list = list.children(mine.into_iter().chain(rest).take(SHOWN).map(|model| model_row(app, pal, account, model)));
    let more = match all {
        0 => "No model here matches".to_string(),
        all if all > SHOWN => format!("Type a name to find the other {}", all - SHOWN),
        _ => return list,
    };
    list.child(label(more, 12.5, pal.muted).w_full().wrap().px(16.0).py(8.0))
}

fn plan(pal: &Pal, welcome: bool) -> El {
    let usage = Service::ChatGpt.facts().keys;
    let manage = button(pal, "cloud-usage", "Manage usage", Kind::Secondary)
        .on_press(move |app: &mut App, tx: &mut Tx| app.visit(usage, tx));
    if !welcome {
        return row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(label("Using ChatGPT plan", 13.5, pal.text).grow(1.0).min_w(0.0).wrap())
            .child(manage);
    }
    col()
        .w_full()
        .gap(10.0)
        .child(said(
            pal,
            "You are signed in. Messages to these models use the ChatGPT plan you already have. Orryn itself stays free and charges nothing. You can see and limit this use in ChatGPT's settings.",
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(button(pal, "cloud-got-it", "Got it", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| {
                    app.clouds.welcome = false;
                    app.tap(tx);
                }))
                .child(manage),
        )
}

fn loose(pal: &Pal, kit: &Kit, account: &Account) -> El {
    const TITLE: &str = "Allow companies that may keep messages";
    let id = account.id.clone();
    let flip = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_cloud(&id, |account| account.any_rules = !account.any_rules);
        app.tap(tx);
    };
    let control = Switch::new(account.any_rules)
        .label(TITLE)
        .hide_label()
        .on_toggle_tx(flip.clone())
        .build(kit)
        .key("cloud-loose");
    pressable(
        pal,
        line(
            pal,
            TITLE,
            "Off means OpenRouter only uses companies that say they do not keep your messages or train on them. Many free models need this on",
            control,
        ),
        TITLE,
    )
    .on_press(flip)
}

fn inside(app: &App, pal: &Pal, kit: &Kit, account: &Account, phase: &Phase) -> El {
    let service = account.service;
    let id = account.id.clone();
    let mut top = col().w_full().px(16.0).pb(12.0).gap(12.0);
    if account.plan.is_some() {
        top = top.child(plan(pal, app.clouds.welcome));
    }
    top = top.child(said(
        pal,
        if account.here() { "This server is on your own network, so nothing goes to the internet" } else { service.facts().data },
    ));
    let waiting = waiting(pal, kit, phase, if matches!(phase, Phase::Browser(_)) { hub::door(service) } else { id.clone() });
    let busy = waiting.is_some();
    top = top.children(waiting);
    if let Phase::Failed(words) = phase {
        top = top.child(label(words.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    if app.clouds.keyed {
        let (save, press) = (id.clone(), id.clone());
        top = top
            .child(key_field(app, pal, kit, "New key", move |app, tx| app.change_cloud_key(&save, tx)))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .flex_wrap()
                    .child(
                        button(pal, "cloud-key-save", "Save key", Kind::Primary)
                            .on_press(move |app: &mut App, tx: &mut Tx| app.change_cloud_key(&press, tx)),
                    )
                    .children(get_key(pal, service)),
            );
    }
    let mut body = col().key(format!("cloud-inside-{id}")).w_full().transition(unfold()).child(top);
    if account.open() && !account.models.is_empty() {
        body = body.child(models(app, pal, kit, account));
    }
    if service == Service::OpenRouter {
        body = body.child(loose(pal, kit, account));
    }
    let mut acts = row().w_full().px(16.0).pt(8.0).pb(16.0).gap(8.0).flex_wrap();
    if !busy {
        if service.signs_in() && (matches!(phase, Phase::Failed(_)) || !account.open()) {
            let title = if service == Service::ChatGpt { "Continue with ChatGPT" } else { "Sign in again" };
            acts = acts.child(sign_in(pal, service, title));
        }
        let again = id.clone();
        acts = acts.child(button(pal, "cloud-refresh", "Check for new models", Kind::Secondary).on_press(
            move |app: &mut App, tx: &mut Tx| {
                hub::refresh(&again, &app.state);
                app.tap(tx);
                tx.request_poll();
            },
        ));
        if service.takes_key() && !app.clouds.keyed {
            acts = acts.child(button(pal, "cloud-change-key", "Change key", Kind::Secondary).on_press(
                |app: &mut App, tx: &mut Tx| {
                    app.clouds.keyed = true;
                    tx.focus("cloud-key", false);
                },
            ));
        }
    }
    let out = if service == Service::ChatGpt { "Sign out" } else { "Remove" };
    body.child(acts.child(button(pal, "cloud-remove", out, Kind::Danger).on_press(move |app: &mut App, tx: &mut Tx| {
        hub::forget(&id, &app.state);
        app.clouds.turn_to(None);
        app.say("Removed from this device", tx);
    })))
}

fn mine(app: &App, pal: &Pal, kit: &Kit, account: &Account) -> El {
    let phase = match (account.service, hub::phase(&hub::door(account.service))) {
        (Service::Other, _) | (_, Phase::Idle) => hub::phase(&account.id),
        (_, entering) => entering,
    };
    let open = app.clouds.open.as_ref() == Some(&account.id);
    let (words, ink) = status(app, pal, account, &phase);
    let mut all = col()
        .key(format!("cloud-{}", account.id))
        .w_full()
        .shrink()
        .child(head(pal, account.id.clone(), &account.name, words, ink, open));
    if open {
        all = all.child(inside(app, pal, kit, account, &phase));
    }
    all
}

fn rule(app: &App, pal: &Pal, kit: &Kit, kind: hub::Kind) -> El {
    let now = app.state.read().settings.cloud.get(kind);
    let at = RULES.iter().position(|(rule, _)| *rule == now);
    let about = label(kind.about(), 12.5, pal.muted).w_full().wrap();
    let title = label(kind.title(), 14.0, pal.text).grow(1.0).min_w(0.0).wrap();
    let picker = SegmentedControl::new(&RULES.map(|(_, title)| title), at)
        .label(kind.title())
        .fit()
        .on_pick(move |app: &mut App, at, tx: &mut Tx| {
            {
                let mut state = app.state.write();
                state.settings.cloud.set(kind, RULES[at].0);
                state.save_settings();
            }
            app.tap(tx);
        })
        .build(kit)
        .key(format!("cloud-rule-{kind:?}"));
    col()
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(4.0)
        .child(row().w_full().gap(12.0).center_y().child(title).child(picker))
        .child(about)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let (accounts, carries, all_allowed) = {
        let state = app.state.read();
        let allowed = hub::Kind::ALL.iter().all(|kind| state.settings.cloud.get(*kind) == Rule::Allow);
        (state.clouds.clone(), state.settings.cloud_fallback, allowed)
    };
    let mut parts = vec![
        label(
            "Orryn works without the internet. If you want a bigger model now and then, connect one here with your own account or key. Nothing is sent until you choose one of these models.",
            14.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    ];
    if !accounts.is_empty() {
        parts.push(group(
            pal,
            "Connected",
            "Press a model to use it. The ones you used stay in the model list of the chat. Keys and sign-ins are locked on this device and are left out of backups.",
            accounts.iter().map(|account| mine(app, pal, kit, account)),
        ));
    }
    let new = |service: &&Service| **service == Service::Other || !accounts.iter().any(|one| one.service == **service);
    for (title, note, services) in [
        ("Free models", "The service sets the limits and can change them. Open one to see what it may do with your messages.", &FREE[..]),
        ("Your own plan, key or server", "", &OWN[..]),
    ] {
        let mut offers = services.iter().filter(new).peekable();
        if offers.peek().is_some() {
            parts.push(group(pal, title, note, offers.map(|service| offer(app, pal, kit, *service))));
        }
    }
    parts.push(group(
        pal,
        "What a cloud model may see",
        if all_allowed {
            "Everything Orryn uses for an answer is sent without asking."
        } else {
            "Ask shows you what would be sent and waits for your answer. Off keeps it here. What you type, web pages, the skills it uses and the names of tools are always sent."
        },
        hub::Kind::ALL.map(|kind| rule(app, pal, kit, kind)),
    ));
    parts.push(group(
        pal,
        "",
        "",
        [switch(
            pal,
            kit,
            "Carry on with a model on this device",
            "When a limit is reached or there is no internet, a downloaded model answers instead",
            carries,
            |s| s.cloud_fallback = !s.cloud_fallback,
        )],
    ));
    parts
}
