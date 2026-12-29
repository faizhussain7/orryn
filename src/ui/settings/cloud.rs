use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, SegmentedControl, Switch};

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, chip, entry, field, find, finder, icon_button, label, marked, pill, strong};
use super::super::{App, icons, marks};
use super::mcp::RULES;
use super::rows::{fold, group, line, opener, pressable, switch, tile, waits};
use super::{heading, mobile};
use crate::cloud::{self as hub, Account, Cost, Level, Model, Phase, Service, dollars};
use crate::mcp::Rule;

const SHOWN: usize = 10;
const MORE: usize = 30;
const LONG: u32 = 200_000;
const PAIR_AT: f32 = 560.0;
const LEVELS: [(Option<Level>, &str); 5] = [
    (None, "Auto"),
    (Some(Level::Low), "Low"),
    (Some(Level::Medium), "Medium"),
    (Some(Level::High), "High"),
    (Some(Level::Longest), "Most"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sift {
    Free,
    Sees,
    Long,
    Thinks,
}

impl Sift {
    const ALL: [Self; 4] = [Self::Free, Self::Sees, Self::Long, Self::Thinks];

    fn title(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Sees => "Sees photos",
            Self::Long => "Long memory",
            Self::Thinks => "Thinks",
        }
    }

    fn fits(self, model: &Model) -> bool {
        match self {
            Self::Free => model.free,
            Self::Sees => model.sees,
            Self::Long => model.context >= LONG,
            Self::Thinks => model.thinks,
        }
    }
}

#[derive(Default)]
pub struct Clouds {
    key: TextEdit,
    link: TextEdit,
    find: TextEdit,
    pub open: Option<String>,
    pub keyed: bool,
    pub welcome: bool,
    only: Option<String>,
    sifts: Vec<Sift>,
    more: usize,
    awaited: Option<Service>,
}

impl Clouds {
    pub fn leave(&mut self) {
        *self = Self::default();
    }

    fn turn_to(&mut self, id: Option<String>) {
        self.open = id;
        self.key.clear();
        self.link.clear();
        self.keyed = false;
        self.welcome = false;
    }

    fn show(&mut self, account: Option<String>) {
        self.only = account;
        self.sifts.clear();
        self.find.clear();
        self.more = 0;
    }
}

impl App {
    pub fn watch_clouds(&mut self, tx: &mut Tx) -> bool {
        if !hub::changed() {
            return false;
        }
        if let Some(service) = self.clouds.awaited
            && hub::phase(&hub::door(service)) == Phase::Idle
        {
            let new = self.state.read().clouds.iter().rev().find(|one| one.service == service).cloned();
            if let Some(new) = new {
                let greets = service == Service::ChatGpt;
                self.clouds.turn_to(greets.then(|| new.id.clone()));
                self.clouds.welcome = greets;
                self.clouds.show(Some(new.id.clone()));
                tx.scroll_into_view(if greets { format!("cloud-{}", new.id) } else { "cloud-models".into() });
                self.say(format!("{} is connected. Press a model to use it", new.name), tx);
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

fn head(pal: &Pal, account: &Account, words: String, ink: rune::Color, open: bool) -> El {
    let id = account.id.clone();
    let lead = tile(pal, marks::of(account.service), 40.0, pal.text);
    opener(pal, &format!("cloud-{id}"), lead, &account.name, words, ink, open).on_press(move |app: &mut App, tx: &mut Tx| {
        let open = app.clouds.open.as_ref() == Some(&id);
        app.clouds.turn_to((!open).then(|| id.clone()));
        app.tap(tx);
    })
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
    let hint = if service == Service::Other { "Key, if it needs one" } else { "Paste your key here" };
    body.child(key_field(app, pal, kit, hint, join)).child(
        acts.child(button(pal, "cloud-join", "Connect", Kind::Primary).on_press(join)).children(get_key(pal, service)),
    )
}

fn offer(app: &App, pal: &Pal, service: Service) -> El {
    let facts = service.facts();
    let door = hub::door(service);
    let open = app.clouds.open.as_ref() == Some(&door);
    let name = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(label(facts.name, 14.0, pal.text).min_w(0.0).truncate())
        .children((!facts.free.is_empty()).then(|| chip("Free plan", pal.success, pal.success.alpha(0.14)).h(20.0).px(8.0)));
    row()
        .key(format!("cloud-offer-{service:?}"))
        .role("button")
        .a11y_selected(open)
        .label(format!("Connect {}, {}", facts.name, facts.about))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(76.0)
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .radius(18.0)
        .fill(if open { pal.raised } else { pal.card })
        .border(1.0, if open { pal.accent.alpha(0.6) } else { pal.border })
        .hover(pal.raised)
        .press_scale(0.985)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let open = app.clouds.open.as_ref() == Some(&door);
            app.clouds.turn_to((!open).then(|| door.clone()));
            app.tap(tx);
        })
        .child(tile(pal, marks::of(service), 40.0, pal.text))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(name)
                .child(label(facts.about, 12.5, pal.muted).w_full().wrap().max_lines(2)),
        )
}

fn offers(app: &App, pal: &Pal, kit: &Kit, accounts: &[Account], width: f32) -> El {
    let new: Vec<Service> = Service::ALL
        .into_iter()
        .filter(|service| *service == Service::Other || !accounts.iter().any(|one| one.service == *service))
        .collect();
    let side = if width >= PAIR_AT { 2 } else { 1 };
    let mut all = col().w_full().shrink().gap(10.0).child(heading(pal, if accounts.is_empty() { "Connect a service" } else { "Connect another service" }));
    for pair in new.chunks(side) {
        let mut line = row().w_full().gap(10.0).items_stretch().children(pair.iter().map(|service| offer(app, pal, *service)));
        if pair.len() < side {
            line = line.child(row().grow(1.0));
        }
        all = all.child(line);
        if let Some(service) = pair.iter().find(|service| app.clouds.open.as_ref() == Some(&hub::door(**service))) {
            all = all.child(
                form(app, pal, kit, *service)
                    .key(format!("cloud-form-{service:?}"))
                    .pt(16.0)
                    .radius(18.0)
                    .fill(pal.card)
                    .border(1.0, pal.border)
                    .transition(unfold()),
            );
        }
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

pub fn traits(model: &Model) -> String {
    let mut parts = Vec::new();
    if model.context > 0 {
        parts.push(format!("Holds {} tokens", count(model.context)));
    }
    if model.sees {
        parts.push("Sees photos".into());
    }
    if model.thinks {
        parts.push("Thinks".into());
    }
    if !model.tools {
        parts.push("No tools".into());
    }
    parts.join(" · ")
}

fn amount(dollars: f64) -> String {
    let long = format!("{dollars:.3}");
    let short = long.trim_end_matches('0').trim_end_matches('.');
    match short.split_once('.') {
        Some((whole, part)) if part.len() == 1 => format!("${whole}.{part}0"),
        _ => format!("${short}"),
    }
}

fn price(cost: Cost) -> String {
    format!("{} in, {} out", amount(cost.read), amount(cost.write))
}

fn level(pal: &Pal, kit: &Kit, account: &Account, model: &Model) -> El {
    let now = account.levels.get(&model.id).copied();
    let levels = if account.service.thinks_longest() { &LEVELS[..] } else { &LEVELS[..4] };
    let titles: Vec<&str> = levels.iter().map(|(_, title)| *title).collect();
    let (of, at) = (account.id.clone(), model.id.clone());
    let picker = SegmentedControl::new(&titles, levels.iter().position(|(level, _)| *level == now))
        .label("How long it thinks")
        .fit()
        .on_pick(move |app: &mut App, pick, tx: &mut Tx| {
            app.state.write().change_cloud(&of, |account| match LEVELS[pick].0 {
                Some(level) => drop(account.levels.insert(at.clone(), level)),
                None => drop(account.levels.remove(&at)),
            });
            app.tap(tx);
        })
        .build(kit)
        .key("cloud-level");
    col()
        .key(format!("cloud-level-{}", model.id))
        .w_full()
        .px(16.0)
        .pb(12.0)
        .gap(8.0)
        .transition(unfold())
        .child(label("How long it thinks. More takes longer and uses more tokens", 12.5, pal.muted).w_full().wrap())
        .child(row().w_full().child(picker))
}

fn model_row(app: &App, pal: &Pal, kit: &Kit, account: &Account, model: &Model, several: bool) -> El {
    let id = hub::model_id(&account.id, &model.id);
    let on = app.state.read().settings.active_model.as_ref() == Some(&id);
    let picked = account.picked.contains(&model.id);
    let (at, of) = (model.id.clone(), account.id.clone());
    let detail = [
        if several { account.name.clone() } else { String::new() },
        traits(model),
        model.cost.filter(|_| !model.free).map(price).unwrap_or_default(),
    ];
    let detail = detail.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(label(model.name.clone(), 13.5, if on { pal.accent } else { pal.text }).w_full().wrap().max_lines(2));
    if !detail.is_empty() {
        words = words.child(label(detail, 12.0, pal.muted).w_full().wrap());
    }
    let press = row()
        .key(format!("cloud-use-{id}"))
        .role("button")
        .a11y_selected(on)
        .label(format!("Use {}", model.name))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(56.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .on_press(move |app: &mut App, tx: &mut Tx| app.use_cloud(&of, &at, tx))
        .child(tile(pal, marks::of(account.service), 32.0, if on { pal.accent } else { pal.secondary }))
        .child(words)
        .children(model.free.then(|| chip("Free", pal.success, pal.success.alpha(0.14))));
    let mut line = row().w_full().px(16.0).gap(4.0).center_y().hover(pal.raised.alpha(0.5)).child(press);
    if on {
        line = line.child(row().size(40.0, 40.0).center().child(icon(&icons::CHECK, 18.0).color(pal.accent)));
    } else if picked {
        let (at, of) = (model.id.clone(), account.id.clone());
        line = line.child(
            icon_button(pal, format!("cloud-drop-{id}"), &icons::CLOSE, "Take out of the model list of the chat").on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.state.write().change_cloud(&of, |account| account.picked.retain(|picked| *picked != at));
                    app.tap(tx);
                },
            ),
        );
    }
    if on && model.thinks { col().w_full().child(line).child(level(pal, kit, account, model)) } else { line }
}

fn sieve(app: &App, pal: &Pal, accounts: &[&Account]) -> El {
    let clouds = &app.clouds;
    let (mut services, mut pills) = (Vec::new(), Vec::new());
    if accounts.len() > 1 {
        for account in accounts {
            let on = clouds.only.as_ref() == Some(&account.id);
            let id = account.id.clone();
            services.push(pill(pal, format!("cloud-only-{id}"), account.name.clone(), on).on_press(move |app: &mut App, tx: &mut Tx| {
                app.clouds.only = if on { None } else { Some(id.clone()) };
                app.clouds.more = 0;
                app.tap(tx);
            }));
        }
    }
    let all: Vec<&Model> = accounts.iter().flat_map(|account| &account.models).collect();
    for sift in Sift::ALL {
        let some = all.iter().filter(|model| sift.fits(model)).count();
        if some == 0 || some == all.len() {
            continue;
        }
        let on = clouds.sifts.contains(&sift);
        pills.push(pill(pal, format!("cloud-sift-{}", sift.title()), sift.title(), on).on_press(move |app: &mut App, tx: &mut Tx| {
            if on {
                app.clouds.sifts.retain(|one| *one != sift);
            } else {
                app.clouds.sifts.push(sift);
            }
            app.clouds.more = 0;
            app.tap(tx);
        }));
    }
    let strip = |name: &str, pills: Vec<El>| {
        (!pills.is_empty()).then(|| row().key(name).w_full().gap(8.0).scroll_x().children(pills))
    };
    col().w_full().gap(8.0).children(strip("cloud-services", services)).children(strip("cloud-sifts", pills))
}

fn models(app: &App, pal: &Pal, kit: &Kit, accounts: &[Account]) -> Option<El> {
    let accounts: Vec<&Account> = accounts.iter().filter(|account| account.open() && !account.models.is_empty()).collect();
    if accounts.is_empty() {
        return None;
    }
    let clouds = &app.clouds;
    let words = clouds.find.text.trim().to_lowercase();
    let only = clouds.only.as_ref().filter(|only| accounts.iter().any(|account| account.id == **only));
    let active = app.state.read().settings.active_model.clone();
    let fits = |account: &Account, model: &Model| {
        let hay = format!("{} {} {}", model.name, model.id, account.name).to_lowercase();
        clouds.sifts.iter().all(|sift| sift.fits(model)) && words.split_whitespace().all(|word| hay.contains(word))
    };
    let mut all: Vec<(&Account, &Model)> = accounts
        .iter()
        .filter(|account| only.is_none_or(|only| account.id == *only))
        .flat_map(|account| account.models.iter().map(|model| (*account, model)))
        .filter(|(account, model)| fits(account, model))
        .collect();
    all.sort_by_key(|(account, model)| {
        let on = active.as_ref() == Some(&hub::model_id(&account.id, &model.id));
        (!on, !account.picked.contains(&model.id))
    });
    let input = finder(&clouds.find, if accounts.len() > 1 { "Find a model in all services" } else { "Find a model" })
        .on_edit(|app: &mut App| &mut app.clouds.find)
        .build(kit)
        .key("cloud-find");
    let top = col().w_full().px(16.0).py(16.0).gap(12.0).child(find(pal, &clouds.find, input)).child(sieve(app, pal, &accounts));
    let shown = SHOWN + clouds.more;
    let several = accounts.len() > 1 && only.is_none();
    let mut list = col().w_full().pb(8.0).children(
        all.iter().take(shown).map(|(account, model)| model_row(app, pal, kit, account, model, several)),
    );
    if all.is_empty() {
        list = list.child(said(pal, "No model matches. Try fewer filters or another word.").px(16.0).pb(8.0));
    } else if all.len() > shown {
        let more = format!("Show {} more", (all.len() - shown).min(MORE));
        list = list.child(row().w_full().px(8.0).pt(4.0).child(button(pal, "cloud-more", more, Kind::Ghost).on_press(
            |app: &mut App, tx: &mut Tx| {
                app.clouds.more += MORE;
                app.tap(tx);
            },
        )));
    }
    let priced = all.iter().any(|(_, model)| model.cost.is_some() && !model.free);
    let note = if priced {
        "Press a model to use it. Prices are for a million tokens you send and a million it writes, and one million tokens is about 750,000 English words. The service decides the real price."
    } else {
        "Press a model to use it. The ones you used stay in the model list of the chat."
    };
    Some(group(pal, "Models", note, [top, list]).key("cloud-models"))
}

fn usage(app: &App, pal: &Pal, account: &Account) -> Option<El> {
    let state = app.state.read();
    let spent = state.spent_by(&account.id)?;
    let cost = match account.service {
        Service::ChatGpt => "In your plan".to_string(),
        _ if account.here(&Model::default()) => "$0".into(),
        _ if spent.unpriced && spent.dollars <= 0.0 => "Not known".into(),
        _ if spent.unpriced => format!("over {}", dollars(spent.dollars)),
        _ => dollars(spent.dollars),
    };
    let tokens = u32::try_from(spent.read + spent.wrote).unwrap_or(u32::MAX);
    let fact = |value: String, title: &str| {
        col().grow(1.0).min_w(0.0).gap(2.0).child(strong(value, 17.0, pal.text).truncate()).child(label(title, 12.0, pal.muted).truncate())
    };
    Some(
        col()
            .w_full()
            .px(14.0)
            .py(14.0)
            .gap(10.0)
            .radius(14.0)
            .fill(pal.raised.alpha(0.6))
            .child(label("This month on this device", 12.5, pal.secondary))
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(fact(spent.asked.to_string(), "Answers"))
                    .child(fact(count(tokens), "Tokens"))
                    .child(fact(cost, "Cost, about")),
            ),
    )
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
        if account.here(&Model::default()) { "This server is on your own network, so nothing goes to the internet" } else { service.facts().data },
    ));
    top = top.children(usage(app, pal, account));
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
    if service == Service::OpenRouter {
        body = body.child(loose(pal, kit, account));
    }
    let mut acts = row().w_full().px(16.0).pt(8.0).pb(16.0).gap(8.0).flex_wrap();
    if account.open() && account.models.len() > 1 {
        let (only, words) = (id.clone(), format!("Show its {} models", account.models.len()));
        acts = acts.child(button(pal, "cloud-show", words, Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| {
            app.clouds.show(Some(only.clone()));
            tx.scroll_into_view("cloud-models");
            app.tap(tx);
        }));
    }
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
        .child(head(pal, account, words, ink, open));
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

fn takeover(app: &App, pal: &Pal, kit: &Kit) -> El {
    let (carries, chosen, picks) = {
        let state = app.state.read();
        let picks: Vec<_> = state
            .cloud_picks()
            .into_iter()
            .filter(|info| state.cloud(&info.id).is_some_and(|(account, _)| !account.mine()))
            .map(|info| (info.id, info.name))
            .collect();
        (state.settings.cloud_fallback, state.settings.cloud_backup.clone(), picks)
    };
    let mut rows = Vec::new();
    if picks.len() > 1 {
        let name = picks.iter().find(|(id, _)| Some(id) == chosen.as_ref()).map_or("None", |(_, name)| name.as_str());
        let short: String = if name.chars().count() > 24 { name.chars().take(23).chain(['…']).collect() } else { name.into() };
        rows.push(fold(app, pal, "Try another cloud model first", short, || {
            let choice = |id: Option<String>, name: &str| {
                let on = id == chosen;
                pill(pal, format!("cloud-backup-{}", id.as_deref().unwrap_or("none")), name, on).on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        {
                            let mut state = app.state.write();
                            state.settings.cloud_backup.clone_from(&id);
                            state.save_settings();
                        }
                        app.tap(tx);
                    },
                )
            };
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(choice(None, "None"))
                .children(picks.iter().map(|(id, name)| choice(Some(id.clone()), name)))
        }));
    }
    rows.push(switch(
        pal,
        kit,
        "Carry on with a model on this device",
        mobile("A model you downloaded to this phone answers instead", "A model you downloaded to this computer answers instead"),
        carries,
        |s| s.cloud_fallback = !s.cloud_fallback,
    ));
    group(pal, "When a limit is reached or there is no internet", "", rows)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit, width: f32) -> Vec<El> {
    let (accounts, all_allowed) = {
        let state = app.state.read();
        let allowed = hub::Kind::ALL.iter().all(|kind| state.settings.cloud.get(*kind) == Rule::Allow);
        (state.accounts().cloned().collect::<Vec<_>>(), allowed)
    };
    let mut parts = Vec::new();
    if accounts.is_empty() {
        parts.push(
            label(
                "Orryn works without the internet. If you want a bigger model now and then, connect a service with your own account or key. Nothing is sent until you choose one of its models.",
                14.0,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        );
    }
    parts.extend(models(app, pal, kit, &accounts));
    if !accounts.is_empty() {
        parts.push(group(
            pal,
            "Connected services",
            "Keys and sign-ins are locked on this device and are left out of backups.",
            accounts.iter().map(|account| mine(app, pal, kit, account)),
        ));
    }
    parts.push(offers(app, pal, kit, &accounts, width));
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
    parts.push(takeover(app, pal, kit));
    parts
}
