use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, Switch};

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, label, strong};
use super::super::{App, icons};
use super::cloud::traits;
use super::mobile;
use super::rows::{group, line, opener, pressable, waits};
use crate::cloud::{self as hub, Account, Phase};
use crate::link::find::{self, Found};
use crate::link::meet::{self, Stage};
use crate::link::share::{self, SYNC};
use crate::link::{Device, PORT, SERVES, guest, host, own_address};

const SHARE: &str = "Let my other devices use this computer";
const TASKS: &str = "May give this computer tasks";

#[derive(Default)]
pub struct Devices {
    link: TextEdit,
    pub open: Option<String>,
    pub stage: Stage,
    pub hosting: bool,
}

impl Devices {
    pub fn leave(&mut self) {
        if self.stage != Stage::Idle {
            meet::close();
        }
        *self = Self::default();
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
                self.devices.open = {
                    let state = self.state.read();
                    if self.devices.hosting {
                        state.devices.last().map(|device| device.id.clone())
                    } else {
                        state.computers().last().map(|account| account.id.clone())
                    }
                };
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

    pub fn ask_computers(&self) {
        let computers: Vec<String> = self.state.read().computers().map(|account| account.id.clone()).collect();
        for id in computers {
            hub::refresh(&id, &self.state);
        }
    }

    fn share_computer(&mut self, tx: &mut Tx) {
        let set = |app: &App, on: bool| {
            let mut state = app.state.write();
            state.settings.share = on;
            state.save_settings();
        };
        let on = !self.state.read().settings.share;
        set(self, on);
        if let Err(problem) = host::sync(&self.state) {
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
            "Add a device",
            "Your phone, or another computer with Orryn",
            button(pal, "device-add", "Add", Kind::Secondary).on_press(new),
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
        .child(icon(&icons::DEVICES, 20.0).color(pal.secondary).shrink())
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
            "Connect a computer",
            "In Orryn on that computer, open Your devices and press Add first",
            button(pal, "device-find", "Find", Kind::Secondary).on_press(look),
        ),
    }
}

fn last(device: &Device) -> String {
    use chrono::{Local, TimeZone};
    let when = Local.timestamp_opt(device.seen, 0).single().filter(|_| device.seen > 0);
    let when = when.map(|at| {
        if at.date_naive() == Local::now().date_naive() {
            format!("last here at {}", at.format("%H:%M"))
        } else {
            format!("last here on {}", at.format("%-d %b"))
        }
    });
    format!("{} · {}", device.system, when.unwrap_or_else(|| "not used yet".into()))
}

fn unfolds(app: &App, pal: &Pal, id: &str, title: &str, words: String, ink: rune::Color) -> (El, bool) {
    let open = app.devices.open.as_deref() == Some(id);
    let id = id.to_string();
    let head = opener(pal, &format!("device-{id}"), title, words, ink, open).on_press(move |app: &mut App, tx: &mut Tx| {
        let open = app.devices.open.as_ref() == Some(&id);
        app.devices.open = (!open).then(|| id.clone());
        app.tap(tx);
    });
    (head, open)
}

fn clock(at: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_opt(at, 0).single().map(|at| at.format("%H:%M").to_string()).unwrap_or_default()
}

fn device(app: &App, pal: &Pal, kit: &Kit, device: &Device) -> El {
    let (head, open) = unfolds(app, pal, &device.id, &device.name, last(device), pal.muted);
    let all = col().key(format!("device-{}", device.id)).w_full().shrink().child(head);
    if !open {
        return all;
    }
    let (id, gone, same) = (device.id.clone(), device.id.clone(), device.id.clone());
    let flip = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_device(&id, |device| device.tasks = !device.tasks);
        app.tap(tx);
    };
    let control = Switch::new(device.tasks).label(TASKS).hide_label().on_toggle_tx(flip.clone()).build(kit).key("device-tasks");
    let hint = "It works here with this computer's apps and files. Anything that needs your OK is asked on that device";
    let join = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_device(&same, |device| device.sync = !device.sync);
        app.tap(tx);
    };
    let both = Switch::new(device.sync).label(SYNC).hide_label().on_toggle_tx(join.clone()).build(kit).key("device-sync");
    let same = "Chats, memories and projects become the same on both. Turn it on there too";
    let remove = button(pal, "device-remove", "Remove", Kind::Danger).on_press(move |app: &mut App, tx: &mut Tx| {
        app.state.write().drop_device(&gone);
        app.devices.open = None;
        app.say("Removed. It cannot connect any more", tx);
    });
    all.child(
        col()
            .key(format!("device-inside-{}", device.id))
            .w_full()
            .transition(unfold())
            .child(pressable(pal, line(pal, TASKS, hint, control), TASKS).on_press(flip))
            .child(pressable(pal, line(pal, SYNC, same, both), SYNC).on_press(join))
            .child(acts([remove]).px(16.0).pt(4.0).pb(16.0)),
    )
}

fn state_of(app: &App, pal: &Pal, account: &Account, phase: &Phase) -> (String, rune::Color) {
    match phase {
        Phase::Busy => return ("Asking how it is…".into(), pal.accent),
        Phase::Failed(words) => return (words.clone(), pal.danger),
        _ => {}
    }
    let used = app.state.read().in_cloud().is_some_and(|(now, _)| now.id == account.id);
    let words = match account.models.first() {
        Some(model) if used => format!("Using {}", model.name),
        Some(model) => model.name.clone(),
        None => "No model there yet".into(),
    };
    (words, pal.muted)
}

fn in_step(pal: &Pal, kit: &Kit, account: &Account) -> El {
    let name = &account.name;
    let id = account.id.clone();
    let flip = move |app: &mut App, tx: &mut Tx| {
        app.state.write().change_cloud(&id, |account| account.sync = !account.sync);
        share::start(&id, &app.state);
        app.tap(tx);
        tx.request_poll();
    };
    let phase = share::phase(&account.id).filter(|_| account.sync);
    let trouble = match &phase {
        Some(share::Phase::Failed(words)) => Some(label(words, 12.5, pal.danger).w_full().wrap().px(16.0).pb(8.0).role("alert")),
        _ => None,
    };
    let hint = match phase {
        Some(share::Phase::Busy) => "Syncing now…".to_string(),
        Some(share::Phase::Done(at)) => format!("The same on both, checked at {}", clock(at)),
        _ => format!("Chats, memories and projects become the same here and on {name}. Turning it on deletes nothing"),
    };
    let control = Switch::new(account.sync).label(SYNC).hide_label().on_toggle_tx(flip.clone()).build(kit).key("device-sync");
    col().w_full().child(pressable(pal, line(pal, SYNC, hint, control), SYNC).on_press(flip)).children(trouble)
}

fn computer(app: &App, pal: &Pal, kit: &Kit, account: &Account) -> El {
    let phase = hub::phase(&account.id);
    let (words, ink) = state_of(app, pal, account, &phase);
    let (head, open) = unfolds(app, pal, &account.id, &account.name, words, ink);
    let all = col().key(format!("device-{}", account.id)).w_full().shrink().child(head);
    if !open {
        return all;
    }
    let name = &account.name;
    let id = guest::model_of(account);
    let used = app.state.read().settings.active_model.as_ref() == Some(&id);
    let model = match account.models.first() {
        Some(model) => {
            let control = if used {
                icon(&icons::CHECK, 18.0).color(pal.accent)
            } else {
                button(pal, "device-use", "Use", Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| {
                    app.select_model(id.clone(), tx);
                    tx.request_poll();
                })
            };
            line(pal, model.name.clone(), traits(model), control)
        }
        None => line(pal, "No model there yet", format!("Download one in Orryn on {name}, then check again"), row()),
    };
    let tasks = if account.tasks {
        format!("You can also give {name} tasks. Say it in a chat, like \"Find the lease on my computer and tell me when it ends\".")
    } else {
        format!("{name} does not take tasks from here. You can allow them in Orryn on that computer, under Your devices.")
    };
    let (again, gone) = (account.id.clone(), account.id.clone());
    let refresh = button(pal, "device-refresh", "Check again", Kind::Secondary).on_press(move |app: &mut App, tx: &mut Tx| {
        hub::refresh(&again, &app.state);
        share::start(&again, &app.state);
        app.tap(tx);
        tx.request_poll();
    });
    let remove = button(pal, "device-forget", "Remove", Kind::Danger).on_press(move |app: &mut App, tx: &mut Tx| {
        hub::forget(&gone, &app.state);
        app.devices.open = None;
        app.say("Removed from this device", tx);
    });
    all.child(
        col()
            .key(format!("device-inside-{}", account.id))
            .w_full()
            .transition(unfold())
            .child(model)
            .child(in_step(pal, kit, account))
            .child(said(pal, tasks).px(16.0).py(4.0))
            .child(acts([refresh, remove]).px(16.0).pt(8.0).pb(16.0)),
    )
}

fn sharing(app: &App, pal: &Pal, kit: &Kit) -> El {
    let (on, devices) = {
        let state = app.state.read();
        (state.settings.share, state.devices.clone())
    };
    let flip = |app: &mut App, tx: &mut Tx| app.share_computer(tx);
    let control = Switch::new(on).label(SHARE).hide_label().on_toggle_tx(flip).build(kit).key("device-share");
    let hint = "They use the model you downloaded here, while this computer is awake and Orryn is open";
    let mut rows = vec![pressable(pal, line(pal, SHARE, hint, control), SHARE).on_press(flip)];
    if !on {
        return group(pal, "This computer", "", rows);
    }
    rows.extend(devices.iter().map(|one| device(app, pal, kit, one)));
    rows.push(hosting(app, pal, kit));
    let note = "Only devices you add here can connect, and only from your own network. If this computer asks whether Orryn may accept connections, allow it.";
    group(pal, "This computer", note, rows)
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let computers: Vec<Account> = app.state.read().computers().cloned().collect();
    let mut parts = vec![
        label(
            mobile(
                "Use the bigger model on your own computer from this phone, and give that computer tasks, and keep your chats the same on both. It works over your own network, without an account, and everything between the two is encrypted.",
                "Use this computer's model from your phone or another computer, and give it tasks from there, and keep your chats the same on both. It works over your own network, without an account, and everything between the two is encrypted.",
            ),
            14.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    ];
    if SERVES {
        parts.push(sharing(app, pal, kit));
    }
    let note = if computers.is_empty() {
        ""
    } else {
        "When a computer cannot be reached, a model on this device answers instead, unless you turned that off in Cloud models."
    };
    let mut rows: Vec<El> = computers.iter().map(|one| computer(app, pal, kit, one)).collect();
    rows.push(visiting(app, pal, kit));
    parts.push(group(pal, mobile("Your computers", "Your other computers"), note, rows));
    parts
}
