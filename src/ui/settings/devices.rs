use std::time::{Duration, Instant};

use rune::{El, TextEdit, Tx, col, el, icon, row};
use rune_kit::{Kit, Switch};

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, label, strong};
use super::super::{App, icons, marks};
use super::cloud::traits;
use super::mobile;
use super::rows::{card, group, line, opener, pressable, tile, waits};
use crate::cloud::{self as hub, Account, Model, Phase};
use crate::link::find::{self, Found};
use crate::link::meet::{self, Stage};
use crate::link::share::{self, SYNC, SYNC_ABOUT, SYNC_PAPERS};
use crate::link::{Device, Friend, PORT, SERVES, host, own_address};

const CLOUDS: &str = "May use my cloud models";
const AGAIN: Duration = Duration::from_secs(20);
const SHOWN: usize = 6;

#[derive(Default)]
pub struct Devices {
    link: TextEdit,
    pub open: Option<String>,
    pub stage: Stage,
    pub hosting: bool,
    all: bool,
    asked: Option<Instant>,
}

impl Devices {
    pub fn leave(&mut self) {
        if self.stage != Stage::Idle {
            meet::close();
        }
        *self = Self { asked: self.asked, ..Self::default() };
    }
}

impl App {
    pub fn watch_devices(&mut self, tx: &mut Tx) -> bool {
        if self.frozen {
            return false;
        }
        let mut changed = crate::link::changed();
        let now = meet::stage();
        if now != self.devices.stage {
            changed = true;
            if let Stage::Met(name) = &now {
                self.say(format!("{name} is connected"), tx);
                self.devices.open = self.state.read().devices.last().map(|device| device.id.clone());
                meet::close();
            }
            self.devices.stage = meet::stage();
        }
        if self.devices.stage == Stage::Open
            && let Some(left) = meet::left()
        {
            tx.wake_after(left);
        }
        changed
    }

    pub fn ask_devices(&mut self) {
        if self.frozen || self.devices.asked.is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        self.devices.asked = Some(Instant::now());
        let friends = self.state.read().friends();
        for account in friends.into_iter().filter_map(|friend| friend.account) {
            if !account.base.is_empty() || crate::link::near_now(&account) {
                hub::refresh(&account.id, &self.state);
            }
        }
    }

    fn share_this(&mut self, tx: &mut Tx) {
        let set = |app: &App, on: bool| {
            let mut state = app.state.write();
            state.settings.share = on;
            state.save_settings();
        };
        let on = !self.state.read().settings.share;
        set(self, on);
        if let Err(problem) = crate::link::sync(&self.state) {
            set(self, false);
            self.say(problem, tx);
        }
        self.tap(tx);
        tx.request_poll();
    }

    fn meet_as_host(&mut self, tx: &mut Tx) {
        self.devices.hosting = true;
        meet::open();
        self.tap(tx);
        tx.request_poll();
    }

    fn meet_as_guest(&mut self, tx: &mut Tx) {
        self.devices.hosting = false;
        meet::look();
        self.tap(tx);
        tx.request_poll();
    }

    fn call_computer(&mut self, tx: &mut Tx) {
        match find::address(&self.devices.link.text) {
            Ok(place) => {
                meet::call(place, place.ip().to_string(), &self.state);
                tx.blur();
                tx.request_poll();
            }
            Err(problem) => {
                self.say(problem, tx);
                tx.focus("device-link", false);
            }
        }
    }
}

fn said(pal: &Pal, words: impl Into<String>) -> El {
    label(words, 13.0, pal.secondary).w_full().wrap()
}

fn block(key: &str) -> El {
    col().key(key).w_full().px(16.0).py(14.0).gap(12.0).transition(unfold())
}

fn acts(all: impl IntoIterator<Item = El>) -> El {
    row().w_full().gap(8.0).flex_wrap().children(all)
}

fn stop(pal: &Pal, title: &str) -> El {
    button(pal, "device-stop", title, Kind::Secondary).on_press(|_: &mut App, tx: &mut Tx| {
        meet::close();
        tx.request_poll();
    })
}

fn compare(pal: &Pal, kit: &Kit, name: &str, code: &str, sure: bool) -> El {
    let number = block("device-compare")
        .child(said(pal, format!("Is this the same number that {name} shows?")))
        .child(strong(code, 34.0, pal.text).key("device-code").w_full());
    if sure {
        return number.child(waits(pal, kit, &format!("Now confirm it on {name} too"), None, |_| meet::close()));
    }
    let answer = |key: &str, title: &str, kind: Kind, yes: bool| {
        button(pal, key, title, kind).on_press(move |app: &mut App, tx: &mut Tx| {
            meet::say(yes);
            app.tap(tx);
            tx.request_poll();
        })
    };
    number
        .child(acts([
            answer("device-same", "Yes, the same", Kind::Primary, true),
            answer("device-other", "No", Kind::Secondary, false),
        ]))
        .child(label("If the numbers differ, press No. Something else may be answering in its place.", 12.5, pal.muted).w_full().wrap())
}

fn failed(pal: &Pal, words: &str, again: fn(&mut App, &mut Tx)) -> El {
    block("device-failed")
        .child(label(words, 13.0, pal.danger).w_full().wrap().role("alert"))
        .child(acts([button(pal, "device-again", "Try again", Kind::Primary).on_press(again), stop(pal, "Close")]))
}

fn hosting(app: &App, pal: &Pal, kit: &Kit) -> El {
    let new = |app: &mut App, tx: &mut Tx| app.meet_as_host(tx);
    match app.devices.stage.clone() {
        Stage::Open => {
            let address = own_address().map(|ip| match host::port() {
                Some(port) if port != PORT => format!("{ip}:{port}"),
                _ => ip.to_string(),
            });
            block("device-open")
                .child(said(
                    pal,
                    "On the other device, open Orryn, then Settings, then Your devices, and press Find. This computer shows up there by itself.",
                ))
                .children(address.map(|address| {
                    row()
                        .w_full()
                        .gap(8.0)
                        .flex_wrap()
                        .center_y()
                        .child(label("If it does not, type this address there:", 13.0, pal.secondary))
                        .child(strong(address, 15.0, pal.text))
                }))
                .child(waits(pal, kit, "Waiting for the other device…", None, |_| meet::close()))
        }
        Stage::Compare { name, code, sure } if app.devices.hosting => compare(pal, kit, &name, &code, sure),
        Stage::Failed(words) if app.devices.hosting => failed(pal, &words, new),
        _ => line(
            pal,
            "Add a phone or computer",
            "Press Add here first, then Find on the other device",
            button(pal, "device-add", "Add", Kind::Primary).on_press(new),
        ),
    }
}

fn place(app: &App, pal: &Pal, kit: &Kit) -> El {
    let join = |app: &mut App, tx: &mut Tx| app.call_computer(tx);
    let input = entry(&app.devices.link, "Address, like 192.168.1.20")
        .on_edit(|app: &mut App| &mut app.devices.link)
        .on_submit(join)
        .build(kit)
        .key("device-link");
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(field(pal, &app.devices.link, input).grow(1.0).min_w(0.0))
        .child(button(pal, "device-call", "Connect", Kind::Secondary).on_press(join).shrink())
}

fn seen(pal: &Pal, found: Found) -> El {
    let (at, name) = (found.at, found.name.clone());
    row()
        .key(format!("device-found-{at}"))
        .w_full()
        .gap(12.0)
        .center_y()
        .transition(unfold())
        .child(tile(pal, marks::device(&found.system), 40.0, pal.secondary))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(found.name, 14.0, pal.text).w_full().truncate())
                .child(label(found.system, 12.5, pal.muted).w_full().truncate()),
        )
        .child(button(pal, format!("device-take-{at}"), "Connect", Kind::Primary).on_press(
            move |app: &mut App, tx: &mut Tx| {
                meet::call(at, name.clone(), &app.state);
                app.tap(tx);
                tx.request_poll();
            },
        ))
}

fn visiting(app: &App, pal: &Pal, kit: &Kit) -> El {
    let look = |app: &mut App, tx: &mut Tx| app.meet_as_guest(tx);
    match app.devices.stage.clone() {
        Stage::Looking { found, over } => {
            let none = found.is_empty();
            let mut body = block("device-looking").children(found.into_iter().map(|one| seen(pal, one)));
            if over && none {
                body = body.child(said(
                    pal,
                    "No computer answered. In Orryn on that computer, open Settings, then Your devices, and press Add. Both devices need the same network, and guest networks often keep them apart.",
                ));
            }
            body = body.child(if over {
                acts([button(pal, "device-again", "Look again", Kind::Primary).on_press(look), stop(pal, "Close")])
            } else {
                waits(pal, kit, "Looking on your network…", None, |_| meet::close())
            });
            body.child(said(pal, "You can also type the address that the computer shows.")).child(place(app, pal, kit))
        }
        Stage::Calling(name) => {
            block("device-calling").child(waits(pal, kit, &format!("Connecting to {name}…"), None, |_| meet::close()))
        }
        Stage::Compare { name, code, sure } if !app.devices.hosting => compare(pal, kit, &name, &code, sure),
        Stage::Failed(words) if !app.devices.hosting => failed(pal, &words, look),
        _ => line(
            pal,
            mobile("Connect a computer", "Find a computer"),
            "In Orryn on that computer, open Your devices and press Add first",
            button(pal, "device-find", "Find", if SERVES { Kind::Secondary } else { Kind::Primary }).on_press(look),
        ),
    }
}

fn kind(phone: bool) -> &'static str {
    if phone { "phone" } else { "computer" }
}

fn last(device: &Device) -> Option<String> {
    use chrono::{Local, TimeZone};
    let when = Local.timestamp_opt(device.seen, 0).single().filter(|_| device.seen > 0)?;
    let today = when.date_naive() == Local::now().date_naive();
    Some(if today { format!("last here at {}", when.format("%H:%M")) } else { format!("last here on {}", when.format("%-d %b")) })
}

fn clock(at: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_opt(at, 0).single().map(|at| at.format("%H:%M").to_string()).unwrap_or_default()
}

fn standing(app: &App, pal: &Pal, friend: &Friend) -> (String, rune::Color) {
    let busy = friend.account.as_ref().is_some_and(|account| hub::phase(&account.id) == Phase::Busy);
    if friend.old() {
        return (format!("Install the newest Orryn on it, then open it there once"), pal.accent);
    }
    if friend.near() {
        let used = app.state.read().in_cloud().filter(|(now, _)| now.id == friend.id).map(|(_, model)| model.name.clone());
        let words = used.map_or_else(|| "Connected".to_string(), |name| format!("Connected · using {name}"));
        return (words, pal.success);
    }
    if busy {
        return ("Looking for it…".into(), pal.muted);
    }
    let last = friend.device.as_ref().and_then(last);
    (last.map_or_else(|| "Not reachable now".into(), |last| format!("Not reachable now, {last}")), pal.muted)
}

fn end(pal: &Pal, glyph: &'static rune::Icon, name: &str, ink: rune::Color) -> El {
    col()
        .w(84.0)
        .shrink()
        .gap(8.0)
        .items_center()
        .child(tile(pal, glyph, 60.0, ink))
        .child(label(name, 12.0, pal.text).max_w(84.0).truncate())
}

fn link(pal: &Pal, near: bool) -> El {
    let ink = if near { pal.success } else { pal.border_strong };
    let wire = || el().grow(1.0).h(1.5).radius(0.75).fill(ink);
    let lock = row()
        .size(28.0, 28.0)
        .radius(14.0)
        .center()
        .shrink()
        .border(1.0, ink)
        .child(icon(&icons::LOCK, 13.0).color(if near { pal.success } else { pal.muted }));
    row().grow(1.0).min_w(28.0).max_w(140.0).h(60.0).gap(6.0).center_y().child(wire()).child(lock).child(wire())
}

fn picture(pal: &Pal, friends: &[Friend]) -> El {
    let own = end(pal, marks::device(crate::link::system()), mobile("This phone", "This computer"), pal.accent);
    let near = friends.iter().any(Friend::near);
    let others: Vec<El> = match friends {
        [] => vec![end(pal, &icons::PLUS, "Add a device", pal.muted)],
        some => {
            let ink = |friend: &Friend| if friend.near() { pal.accent } else { pal.muted };
            some.iter().take(2).map(|one| end(pal, marks::device(&one.system), &one.name, ink(one)).key(format!("device-end-{}", one.id))).collect()
        }
    };
    let words = "Each device can use the other's models and give it tasks, in both directions. It works on your own network, without an account, and everything between them is encrypted.";
    card(
        pal,
        [col()
            .w_full()
            .px(20.0)
            .pt(24.0)
            .pb(20.0)
            .gap(18.0)
            .child(row().w_full().justify_center().items_start().child(own).child(link(pal, near)).children(others))
            .child(said(pal, words))],
    )
}

fn model_row(app: &App, pal: &Pal, friend: &Friend, model: &Model) -> El {
    let id = hub::model_id(&friend.id, &model.id);
    let used = app.state.read().settings.active_model.as_ref() == Some(&id);
    let control = if used {
        row().size(40.0, 36.0).center().child(icon(&icons::CHECK, 18.0).color(pal.accent))
    } else {
        button(pal, format!("device-use-{}", model.id), "Use", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
            app.select_model(id.clone(), tx);
            tx.request_poll();
        })
    };
    let traits = traits(model);
    let detail = match (model.via.is_empty(), traits.is_empty()) {
        (true, _) => traits,
        (false, true) => format!("Through {}", model.via),
        (false, false) => format!("Through {} · {traits}", model.via),
    };
    line(pal, model.name.clone(), detail, control).key(format!("device-model-{}", model.id))
}

fn models(app: &App, pal: &Pal, friend: &Friend, account: &Account) -> El {
    let name = &friend.name;
    if account.models.is_empty() {
        return line(pal, "No model there yet", format!("Download one in Orryn on {name}, then check again"), row());
    }
    let all = app.devices.all;
    let shown = if all { usize::MAX } else { SHOWN };
    let mut list = col().w_full().child(label(format!("Models on {name}"), 12.5, pal.muted).w_full().truncate().px(16.0).pt(4.0).pb(2.0));
    list = list.children(account.models.iter().take(shown).map(|model| model_row(app, pal, friend, model)));
    if account.models.len() > shown {
        let more = format!("Show all {}", account.models.len());
        list = list.child(acts([button(pal, "device-models-all", more, Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
            app.devices.all = true;
            app.tap(tx);
        })])
        .px(8.0));
    }
    list
}

fn may(pal: &Pal, kit: &Kit, device: &Device, title: &'static str, key: &str, hint: String, on: bool, flip: fn(&mut Device)) -> El {
    let id = device.id.clone();
    let press = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_device(&id, flip);
        app.tap(tx);
    };
    let control = Switch::new(on).label(title).hide_label().on_toggle_tx(press.clone()).build(kit).key(format!("device-{key}"));
    pressable(pal, line(pal, title, hint, control), title).on_press(press)
}

fn step(pal: &Pal, kit: &Kit, account: &Account, title: &'static str, key: &str, hint: String, on: bool, flip: fn(&mut Account)) -> El {
    let id = account.id.clone();
    let press = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_cloud(&id, flip);
        share::start(&id, &app.state);
        app.tap(tx);
        tx.request_poll();
    };
    let control = Switch::new(on).label(title).hide_label().on_toggle_tx(press.clone()).build(kit).key(format!("device-{key}"));
    pressable(pal, line(pal, title, hint, control), title).on_press(press)
}

fn in_step(pal: &Pal, kit: &Kit, account: &Account) -> El {
    let name = &account.name;
    let talks = format!("Chats, memories and projects become the same here and on {name}. Turning it on deletes nothing");
    let about = format!("Your name, your photo and the people in Personalize become the same here and on {name}");
    let papers = format!("Your documents and their scans are copied between here and {name}, and stay encrypted on both");
    let steps = col()
        .w_full()
        .child(step(pal, kit, account, SYNC, "sync", talks, account.sync, |account| account.sync = !account.sync))
        .child(step(pal, kit, account, SYNC_ABOUT, "sync-about", about, account.own.about, |account| account.own.about = !account.own.about))
        .child(step(pal, kit, account, SYNC_PAPERS, "sync-papers", papers, account.own.papers, |account| account.own.papers = !account.own.papers));
    let on = account.sync || !account.own.none();
    let word = share::phase(&account.id).filter(|_| on).map(|phase| match phase {
        share::Phase::Busy => label("Syncing now…", 12.5, pal.muted),
        share::Phase::Done(at) => label(format!("The same on both, checked at {}", clock(at)), 12.5, pal.success),
        share::Phase::Failed(words) => label(words, 12.5, pal.danger).role("alert"),
    });
    steps.children(word.map(|word| word.w_full().wrap().px(16.0).pt(2.0).pb(8.0)))
}

fn tasks(friend: &Friend, account: &Account) -> String {
    let name = &friend.name;
    match (account.tasks, friend.phone()) {
        (true, true) => format!(
            "You can give {name} tasks in any chat, like \"What is on my phone's calendar this week?\". The model you use here does the thinking. While the phone is locked, it can search files, contacts and the calendar, but it cannot use other apps."
        ),
        (true, false) => format!("You can give {name} tasks in any chat, like \"Find the lease on my computer and tell me when it ends\". The model you use here does the thinking."),
        (false, _) => format!("{name} does not take tasks from here. You can allow them in Orryn on that {}, under Your devices.", kind(friend.phone())),
    }
}

fn inside(app: &App, pal: &Pal, kit: &Kit, friend: &Friend) -> El {
    let name = &friend.name;
    let mut body = col().key(format!("device-inside-{}", friend.id)).w_full().transition(unfold());
    if let Some(account) = &friend.account {
        if let Phase::Failed(words) = hub::phase(&account.id)
            && !friend.near()
        {
            body = body.child(said(pal, words).px(16.0).pb(8.0));
        }
        body = body.child(models(app, pal, friend, account)).child(said(pal, tasks(friend, account)).px(16.0).py(8.0));
    }
    if let Some(device) = &friend.device {
        let here = mobile("this phone", "this computer");
        let title = mobile("May give this phone tasks", "May give this computer tasks");
        let hint = format!("It works here with the apps and files of {here}. Anything that needs your OK is asked on {name}");
        body = body.child(may(pal, kit, device, title, "tasks", hint, device.tasks, |device| device.tasks = !device.tasks));
        if app.state.read().accounts().any(Account::open) {
            let hint = "It answers with the accounts you connected here. Your keys stay on this device".to_string();
            body = body.child(may(pal, kit, device, CLOUDS, "clouds", hint, device.clouds, |device| device.clouds = !device.clouds));
        }
    }
    match (&friend.account, &friend.device) {
        (Some(account), _) if !account.base.is_empty() => body = body.child(in_step(pal, kit, account)),
        (_, Some(device)) => {
            let hint = format!("Chats, memories and projects become the same on both. Turn it on in Orryn on {name} too");
            let about = format!("Your name, your photo and the people in Personalize become the same on both. Turn it on in Orryn on {name} too");
            let papers = format!("Your documents and their scans are copied to {name}, and stay encrypted on both. Turn it on there too");
            body = body
                .child(may(pal, kit, device, SYNC, "sync", hint, device.sync, |device| device.sync = !device.sync))
                .child(may(pal, kit, device, SYNC_ABOUT, "sync-about", about, device.own.about, |device| device.own.about = !device.own.about))
                .child(may(pal, kit, device, SYNC_PAPERS, "sync-papers", papers, device.own.papers, |device| device.own.papers = !device.own.papers));
        }
        _ => {}
    }
    let (again, gone) = (friend.id.clone(), friend.id.clone());
    let refresh = friend.account.is_some().then(|| {
        button(pal, "device-refresh", "Check again", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
            crate::link::standby::hurry(false);
            hub::refresh(&again, &app.state);
            share::start(&again, &app.state);
            app.tap(tx);
            tx.request_poll();
        })
    });
    let remove = button(pal, "device-remove", "Remove", Kind::Danger).on_press(move |app: &mut App, tx: &mut Tx| {
        crate::link::part(&gone, &app.state);
        app.devices.open = None;
        app.say("Removed. The two cannot connect any more", tx);
        tx.request_poll();
    });
    body.child(acts(refresh.into_iter().chain([remove])).px(16.0).pt(8.0).pb(16.0))
}

fn friend(app: &App, pal: &Pal, kit: &Kit, one: &Friend) -> El {
    let (words, ink) = standing(app, pal, one);
    let open = app.devices.open.as_ref() == Some(&one.id);
    let lead = tile(pal, marks::device(&one.system), 40.0, if one.near() { pal.accent } else { pal.secondary });
    let id = one.id.clone();
    let head = opener(pal, &format!("device-{}", one.id), lead, &one.name, words, ink, open).on_press(
        move |app: &mut App, tx: &mut Tx| {
            let open = app.devices.open.as_ref() == Some(&id);
            app.devices.open = (!open).then(|| id.clone());
            app.devices.all = false;
            app.tap(tx);
        },
    );
    let all = col().key(format!("device-{}", one.id)).w_full().shrink().child(head);
    if open { all.child(inside(app, pal, kit, one)) } else { all }
}

fn sharing(app: &App, pal: &Pal, kit: &Kit) -> El {
    let title = mobile("Let my computers use this phone", "Let my other devices use this computer");
    let hint = mobile(
        "They can use its models and give it tasks, also while Orryn is in the background. A quiet notification shows that it is ready, and has a button to pause",
        "They can use its models and give it tasks, while it is awake and Orryn is open",
    );
    let flip = |app: &mut App, tx: &mut Tx| app.share_this(tx);
    let on = app.state.read().settings.share;
    let control = Switch::new(on).label(title).hide_label().on_toggle_tx(flip).build(kit).key("device-share");
    pressable(pal, line(pal, title, hint, control), title).on_press(flip)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let friends = app.state.read().friends();
    let mut parts = vec![picture(pal, &friends)];
    if !friends.is_empty() {
        let note = "When another device cannot be reached, a model on this one answers instead, unless you turned that off in Cloud models.";
        parts.push(group(pal, "Connected devices", note, friends.iter().map(|one| friend(app, pal, kit, one))));
    }
    let mut new = Vec::new();
    if SERVES {
        new.push(hosting(app, pal, kit));
    }
    new.push(visiting(app, pal, kit));
    let note = mobile(
        "Both need the same Wi-Fi. You compare a number on the two screens once, and they stay connected from then on.",
        "Both need the same network. You compare a number on the two screens once, and they stay connected from then on. If this computer asks whether Orryn may accept connections, allow it.",
    );
    parts.push(group(pal, "Add a device", note, new));
    if !friends.is_empty() {
        parts.push(group(pal, mobile("This phone", "This computer"), "Only devices you added can connect, and only from your own network.", [sharing(app, pal, kit)]));
    }
    parts
}
