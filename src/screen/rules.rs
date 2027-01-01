use super::steps::{Keys, Step, Target, Weight, Way};
use super::{App, Item, NOW, PHONE, Screen, TYPED, Work, called, failed, fields, item, plain_search, searches, short, words};
use crate::access::Access;
use crate::browse;
use crate::house::{About, BARRED};
use crate::platform::screens;
use crate::tools::{Always, Approval, Check, ToolCall, ToolOutput, plain_output};

pub const SHADE: &str = "android.shade";
const TERMINALS: &str = "terminals";
const OPENED: &[&str] = &[TERMINALS, "password apps", "banking and payment apps"];

fn refuse(text: impl Into<String>) -> Check {
    Check::Refuse(failed(text))
}

pub fn under(screen: &Screen, x: u16, y: u16) -> Option<usize> {
    let (x, y) = (i32::from(x), i32::from(y));
    let holds = |place: &[i32; 4]| {
        (place[0]..=place[0] + place[2]).contains(&x) && (place[1]..=place[1] + place[3]).contains(&y)
    };
    screen
        .items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| Some((at, item.place.filter(holds)?)))
        .min_by_key(|(_, place)| i64::from(place[2]) * i64::from(place[3]))
        .map(|(at, _)| super::number(&screen.items, at))
}

fn meet(id: &str, name: &str, access: Access, outside: bool, work: &mut Work) -> Check {
    if let Some(kind) = blocked(id, name) {
        return refuse(match kind {
            "itself" => "Orryn itself is in front. Open the app you need first.".to_string(),
            kind => format!("Orryn does not use {kind}. The user has to do that."),
        });
    }
    let rule = work.house.app(id, name);
    if rule == Some(false) {
        return refuse(BARRED);
    }
    work.offered = Some(id.to_string());
    if work.apps.contains(id) || access.works_alone() || rule == Some(true) {
        return Check::Go;
    }
    Check::Ask(Approval {
        id: 0,
        title: "Let Orryn use this app?",
        text: name.to_string(),
        note: Some(if outside {
            "It will read the screen, tap and type there. This reply has already read other content, so check that this is what you want.".into()
        } else {
            "It will read the screen, tap and type there until this reply ends.".into()
        }),
        accept: "Allow",
        always: (!outside).then(|| Always::allow(About::App, name)),
        rest: true,
        choices: Vec::new(),
        steps: Vec::new(),
    })
}

fn looks_only(step: &Step) -> bool {
    matches!(
        step,
        Step::Look
            | Step::Picture
            | Step::Go(_)
            | Step::Scroll { .. }
            | Step::Find(_)
            | Step::Wait { .. }
            | Step::Point { .. }
    )
}

const BROWSERS: &[&str] = &[
    "chrome", "edge", "firefox", "brave", "opera", "vivaldi", "chromium", "arc", "duckduckgo", "samsung internet", "safari",
];

pub fn browser(name: &str) -> bool {
    let name = words(&name.to_lowercase()).join(" ");
    unnamed(&name) || BROWSERS.iter().any(|one| format!(" {name} ").contains(&format!(" {one} ")))
}

pub fn already_open(call: &ToolCall, work: &Work) -> Option<String> {
    let ToolCall::Browse { url, .. } = call else {
        return None;
    };
    let now = NOW.lock().clone().filter(|now| !now.web() && work.apps.contains(&now.id) && browser(&now.name))?;
    (browse::host_of(&shows(&now)?) == browse::host_of(url)).then(|| {
        format!("Not opened again: that site is already open in {}, the user's own browser. Go on there with control.", now.name)
    })
}

pub fn shows(screen: &Screen) -> Option<String> {
    screen.items.iter().filter(|item| item.edit).find_map(|item| browse::address(&item.value))
}

fn unnamed(name: &str) -> bool {
    ["browser", "web browser", "default browser"].contains(&name.trim().to_lowercase().as_str())
}

pub fn find(app: &str) -> Result<App, String> {
    if unnamed(app)
        && let Some(found) = BROWSERS.iter().find_map(|one| screens::find(one).ok())
    {
        return Ok(found);
    }
    screens::find(app.trim())
}

pub fn blocked(id: &str, name: &str) -> Option<&'static str> {
    const PARTS: &[(&str, &str)] = &[
        ("orryn", "itself"),
        ("com.android.systemui", "the system's own controls"),
        ("packageinstaller", "installers and permission screens"),
        ("permissioncontroller", "installers and permission screens"),
        ("securityagent", "installers and permission screens"),
        ("terminal", TERMINALS),
        ("termux", TERMINALS),
        ("iterm", TERMINALS),
        ("powershell", TERMINALS),
        ("alacritty", TERMINALS),
        ("ghostty", TERMINALS),
        ("wezterm", TERMINALS),
        ("scripteditor", TERMINALS),
        ("keychain", "password apps"),
        ("password", "password apps"),
        ("bitwarden", "password apps"),
        ("dashlane", "password apps"),
        ("keepass", "password apps"),
        ("authenticator", "password apps"),
        ("bank", "banking and payment apps"),
        ("paytm", "banking and payment apps"),
        ("phonepe", "banking and payment apps"),
        ("paisa", "banking and payment apps"),
        ("paypal", "banking and payment apps"),
        ("wallet", "banking and payment apps"),
        ("coinbase", "banking and payment apps"),
        ("binance", "banking and payment apps"),
    ];
    const WORDS: &[(&str, &str)] = &[
        ("cmd", TERMINALS),
        ("kitty", TERMINALS),
        ("warp", TERMINALS),
        ("regedit", "the registry"),
        ("authy", "password apps"),
        ("upi", "banking and payment apps"),
        ("gpay", "banking and payment apps"),
        ("sbi", "banking and payment apps"),
        ("yono", "banking and payment apps"),
        ("bhim", "banking and payment apps"),
        ("cred", "banking and payment apps"),
        ("venmo", "banking and payment apps"),
        ("revolut", "banking and payment apps"),
        ("groww", "banking and payment apps"),
        ("zerodha", "banking and payment apps"),
    ];
    if id == SHADE {
        return None;
    }
    let whole = format!("{id} {name}").to_lowercase();
    let joined = whole.replace(' ', "");
    let names = words(&whole);
    PARTS
        .iter()
        .find(|(part, _)| joined.contains(part))
        .or_else(|| {
            WORDS
                .iter()
                .find(|(word, _)| names.iter().any(|name| name == word))
        })
        .map(|(_, kind)| *kind)
}

pub fn leave_open(name: &str, kind: &str) -> ToolOutput {
    if !crate::platform::intents::open_app(name) {
        return failed(format!("{name} could not be opened."));
    }
    let next = if kind == TERMINALS {
        "Orryn does not type in it. To run or find something there, call run_command now, then tell the user the result."
    } else {
        "Orryn does not use it. The user goes on from there."
    };
    plain_output(&format!("Opened {name}"), true, format!("{name} is open on the user's screen. {next}"))
}

pub fn settings(screen: &Screen) -> bool {
    const PARTS: &[&str] = &["systempreferences", "immersivecontrolpanel", "systemsettings"];
    let whole = format!("{} {}", screen.id, screen.name).to_lowercase();
    screen.id == SHADE || PARTS.iter().any(|part| whole.contains(part)) || words(&whole).iter().any(|word| word == "settings")
}

pub fn guarded(item: &Item) -> bool {
    const GUARDED: &[&str] = &[
        "privacy", "security", "password", "passwords", "passkey", "passkeys", "passcode", "pin",
        "biometric", "biometrics", "fingerprint", "face", "touchid", "accessibility", "developer",
        "administrator", "admin", "admins", "permission", "permissions", "erase", "reset", "recovery",
        "profiles", "users", "accounts", "certificate", "certificates", "encryption", "filevault",
        "firewall", "vpn", "unknown",
    ];
    words(&format!("{} {}", item.label, item.tag.replace(['_', '.', '-'], " ")))
        .iter()
        .any(|word| GUARDED.contains(&word.as_str()))
}

fn unread(item: &Item) -> bool {
    !item.label.chars().any(|c| c.is_ascii_alphanumeric()) || item.tag.split(' ').any(|word| word == "foreign")
}

fn commits(item: &Item) -> bool {
    const ACTS: &[&str] = &[
        "send",
        "post",
        "publish",
        "share",
        "submit",
        "pay",
        "buy",
        "purchase",
        "order",
        "checkout",
        "book",
        "subscribe",
        "transfer",
        "withdraw",
        "donate",
        "delete",
        "remove",
        "erase",
        "clear",
        "reset",
        "empty",
        "uninstall",
        "install",
        "update",
        "call",
        "dial",
        "confirm",
        "accept",
        "agree",
        "allow",
        "grant",
        "approve",
        "authorize",
        "authorise",
        "sign",
        "logout",
        "log",
        "block",
        "report",
        "reply",
        "forward",
        "leave",
        "unsubscribe",
        "follow",
        "unfollow",
        "invite",
        "ok",
        "yes",
        "done",
        "save",
        "join",
        "answer",
        "decline",
        "restart",
        "reboot",
        "power",
        "shut",
        "end",
    ];
    const CASUAL: &[&str] = &["ok", "yes", "done"];
    let label = words(&item.label);
    let button = label.len() <= 3;
    let most = if item.label.chars().count() <= 60 {
        label.len()
    } else {
        3
    };
    let tag = item.tag.rsplit(['/', '.', ':']).next().unwrap_or_default();
    let unread = unread(item);
    unread
        || label.iter().take(most).any(|word| {
            ACTS.contains(&word.as_str()) && (button || !CASUAL.contains(&word.as_str()))
        })
        || words(&tag.replace('_', " "))
            .iter()
            .any(|word| ACTS[..12].contains(&word.as_str()))
}

pub fn risky(item: &Item, web: bool) -> bool {
    if !web {
        return commits(item);
    }
    if item.tag.split(' ').any(|word| word == "cookies") {
        return false;
    }
    let named = item.label.chars().any(|c| c.is_ascii_alphanumeric());
    match item.kind.as_str() {
        "link" => named && words(&item.label).len() <= 3 && commits(item),
        "tab" | "radio" => false,
        _ => commits(item),
    }
}

pub fn written(screen: &Screen) -> bool {
    screen
        .items
        .iter()
        .any(|item| item.edit && !item.value.is_empty() && !searches(item))
}

fn matters(item: &Item, screen: &Screen) -> bool {
    const LIGHT: &[&str] = &[
        "ok", "yes", "done", "save", "join", "answer", "decline", "log", "logout", "follow",
        "unfollow", "update", "install", "accept", "agree", "allow", "clear",
    ];
    if unread(item) {
        return written(screen);
    }
    let label = words(&item.label);
    let most = if label.len() <= 4 { label.len() } else { 1 };
    let heavy = Item {
        label: label
            .into_iter()
            .take(most)
            .filter(|word| !LIGHT.contains(&word.as_str()))
            .collect::<Vec<_>>()
            .join(" "),
        ..item.clone()
    };
    heavy.label.is_empty() && written(screen) || !heavy.label.is_empty() && commits(&heavy)
}

fn scene(screen: &Screen, work: &Work) -> String {
    let mut lines = Vec::new();
    let heading: Vec<String> = screen
        .items
        .iter()
        .filter(|item| item.kind == "text" && !item.label.is_empty())
        .take(2)
        .map(|item| short(&item.label, 50))
        .collect();
    if !heading.is_empty() {
        lines.push(format!("On screen: {}", heading.join(" · ")));
    }
    if let Some(step) = work.done.last() {
        lines.push(format!("Step before: {step}"));
    }
    for item in screen.items.iter().filter(|item| !item.value.is_empty()) {
        lines.push(format!("Typed: {}", short(&item.value, 200)));
    }
    lines.join("\n")
}

pub const STEP: &str = "Go ahead with this step?";

pub fn check(call: &ToolCall, access: Access, outside: bool, work: &mut Work) -> Check {
    work.alone = access.works_alone();
    let web_now = super::on_web();
    match call {
        ToolCall::Browse { url, .. } if browse::searched(url).is_none() && work.house.bars_site(url) => return refuse(BARRED),
        ToolCall::Browse { .. } => return Check::Go,
        ToolCall::UseApp { app, .. } => {
            return match find(app) {
                Ok(found) => match blocked(&found.id, &found.name).filter(|kind| OPENED.contains(kind)) {
                    Some(kind) => {
                        work.left = Some((found.name, kind));
                        Check::Go
                    }
                    None => meet(&found.id, &found.name, access, outside, work),
                },
                Err(error) => refuse(error),
            };
        }
        ToolCall::Screenshot { to } if to.is_empty() => return Check::Go,
        ToolCall::Screenshot { to } => {
            return match find(to) {
                Ok(found) => {
                    let check = meet(&found.id, &found.name, access, outside, work);
                    work.toward = Some(found);
                    check
                }
                Err(error) => refuse(error),
            };
        }
        ToolCall::Step(Step::Look | Step::Picture) if !web_now => {
            return match screens::look() {
                Ok(screen) => meet(&screen.id, &screen.name, access, outside, work),
                Err(error) => refuse(error),
            };
        }
        ToolCall::Step(Step::Go(to)) if !PHONE && *to != super::steps::Place::Back => {
            return refuse("That is only on phones. Use open with an app's name, or change_setting.");
        }
        ToolCall::Step(Step::Go(_) | Step::Wait { .. } | Step::Look) => return Check::Go,
        _ => {}
    }
    let Some(screen) = NOW.lock().clone().filter(|now| work.apps.contains(&now.id)) else {
        return refuse(
            "Nothing is open yet. Call use_app with the app's name and the task, do the step look to use what is in front, or browse with a site, first.",
        );
    };
    let web = screen.web();
    if web && work.house.bars_site(&screen.url) {
        return refuse(BARRED);
    }
    if web
        && let Some(kind) = std::iter::once(browse::host_of(&screen.url))
            .chain(sites(call))
            .filter_map(|site| blocked(&site, ""))
            .find(|kind| kind.starts_with("bank") || kind.starts_with("password"))
        && !matches!(call, ToolCall::Step(step) if looks_only(step))
        && !matches!(call, ToolCall::Browser { action, .. } if browse::reads_only(action))
    {
        return refuse(format!(
            "Orryn reads but does not press or type in {kind}. The user has to do that."
        ));
    }
    if let ToolCall::Step(Step::Drag { from, to, app }) = call
        && !app.is_empty()
    {
        if PHONE || web {
            return refuse("Dragging works inside one app here. Use the app's share button, or copy and paste.");
        }
        let found = match find(app) {
            Ok(found) => found,
            Err(error) => return refuse(error),
        };
        if let Some(kind) = blocked(&found.id, &found.name) {
            return refuse(format!("Orryn does not use {kind}. The user has to do that."));
        }
        let what = format!("Drag {} from {} to {} in {}", described(from), screen.name, described(to), found.name);
        work.toward = Some(found);
        return Desk { screen: &screen, work, access, outside, web, settings: false }.ask(what);
    }
    let desk = Desk { screen: &screen, work, access, outside, web, settings: !web && settings(&screen) };
    let check = match call {
        ToolCall::Step(step) => desk.step(step),
        ToolCall::Browser { action, text, item: number, fields, .. } => desk.browser(action, text, *number, fields),
        _ => refuse("Nothing was done."),
    };
    let strange = if web && access != Access::Full && gives(call, &screen) { elsewhere(&screen, work) } else { None };
    let Some(site) = strange else {
        return check;
    };
    let check = match check {
        Check::Refuse(out) => return Check::Refuse(out),
        Check::Ask(approval) => Check::Ask(Approval { note: Some(format!("{site} is not a site you named. {}", approval.note.unwrap_or_default())), ..approval }),
        Check::Go => strange_site(&site, call, outside),
    };
    work.entering = Some(site);
    check
}

fn gives(call: &ToolCall, screen: &Screen) -> bool {
    let typed = |number: usize, text: &str| item(number).is_some_and(|field| field.kind == "field" && !plain_search(&field, text));
    match call {
        ToolCall::Step(Step::Type { into: Target::Item(number), text, .. }) => typed(*number, text),
        ToolCall::Step(Step::Tap { on: Target::Item(number), .. }) => written(screen) && item(*number).is_some_and(|one| one.tag.split(' ').any(|word| word == "submit")),
        ToolCall::Browser { action, fields, .. } => match action.as_str() {
            "fill" => fields.iter().any(|(on, text)| on.parse().is_ok_and(|number| typed(number, text))),
            "upload" | "page_tool" => true,
            _ => false,
        },
        _ => false,
    }
}

fn elsewhere(screen: &Screen, work: &Work) -> Option<String> {
    let site = browse::site_of(&screen.url);
    let known = work.sites.contains(&site) || browse::named_in(&work.goal, &screen.url) || work.house.site(&screen.url) == Some(true);
    (!known && !site.is_empty()).then_some(site)
}

fn strange_site(site: &str, call: &ToolCall, outside: bool) -> Check {
    let what = match call {
        ToolCall::Step(Step::Type { text, .. }) => format!("“{}”", short(text, 200)),
        ToolCall::Browser { fields, .. } => listed(fields),
        _ => String::new(),
    };
    Check::Ask(Approval {
        id: 0,
        title: "Give this to another site?",
        text: format!("{site}\n{what}").trim().to_string(),
        note: Some("You did not name this site, and a page led here. Check that it should get this.".into()),
        accept: "Allow",
        always: (!outside).then(|| Always::allow(About::Site, site)),
        rest: true,
        choices: Vec::new(),
        steps: Vec::new(),
    })
}

fn listed(fields: &[(String, String)]) -> String {
    let line = |(on, text): &(String, String)| {
        let name = on.parse().ok().and_then(item).map_or_else(|| on.clone(), |field| short(field.label.split(" (").next().unwrap_or_default(), 60));
        format!("{name}: {}", short(text, 200))
    };
    fields.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn sites(call: &ToolCall) -> Vec<String> {
    let numbers: Vec<usize> = match call {
        ToolCall::Step(step) => {
            let mut step = step.clone();
            step.targets_mut().into_iter().filter_map(|on| if let Target::Item(number) = on { Some(*number) } else { None }).collect()
        }
        ToolCall::Browser { item, to, .. } => vec![*item, *to],
        _ => Vec::new(),
    };
    numbers.into_iter().filter_map(item).map(|found| found.site).filter(|site| !site.is_empty()).collect()
}

fn described(on: &Target) -> String {
    match on {
        Target::Item(number) => item(*number).map_or_else(String::new, |found| called(&found)),
        Target::Named(name) => format!("“{}”", short(name, 60)),
        Target::Focus => "the window".into(),
        Target::At(..) => "a place on the screen".into(),
    }
}

fn missing() -> Check {
    refuse("There is no item with that number. Use a number from the screen.")
}

struct Desk<'a> {
    screen: &'a Screen,
    work: &'a Work,
    access: Access,
    outside: bool,
    web: bool,
    settings: bool,
}

impl Desk<'_> {
    fn approval(&self, what: String, note: &str) -> Check {
        let scene = scene(self.screen, self.work);
        Check::Ask(Approval {
            id: 0,
            title: STEP,
            text: if scene.is_empty() { what } else { format!("{what}\n{scene}") },
            note: Some(note.into()),
            accept: "Allow",
            always: None,
            rest: true,
            choices: Vec::new(),
            steps: Vec::new(),
        })
    }

    fn ask(&self, what: String) -> Check {
        if self.access == Access::Full {
            return Check::Go;
        }
        self.approval(what, "This can send, buy, change or delete something, so Orryn asks.")
    }

    fn step(&self, step: &Step) -> Check {
        let name = &self.screen.name;
        match step {
            Step::Tap { on, .. } => self.tap(on),
            Step::Type { into, text, enter } => self.typing(into, text, *enter),
            Step::Pick { from, text } => self.typing(from, text, false),
            Step::Key(keys) => self.keys(keys),
            Step::Drag { from: Target::Item(_), to: Target::Item(_), app } if self.web && app.is_empty() => Check::Go,
            Step::Zoom { .. } | Step::Swipe { .. } | Step::Drag { .. } if self.web => {
                refuse("On a page use tap, type and scroll, drag from one item to another, or the browser tool.")
            }
            Step::Swipe { way: Way::Left | Way::Right, on: Target::Item(number) } => match item(*number) {
                Some(row) => self.ask(format!("Swipe {} in {name}", called(&row))),
                None => missing(),
            },
            Step::Drag { from, to, .. } => {
                let bin = |label: &str| {
                    words(label).iter().any(|word| ["trash", "bin", "delete", "remove"].contains(&word.as_str()))
                };
                let (from, to) = (described(from), described(to));
                if self.access.works_alone() && !bin(&to) {
                    return Check::Go;
                }
                self.ask(format!("Drag {from} to {to} in {name}"))
            }
            _ => Check::Go,
        }
    }

    fn tap(&self, on: &Target) -> Check {
        let name = &self.screen.name;
        let number = match on {
            Target::Item(number) => Some(*number),
            Target::At(x, y) => under(self.screen, *x, *y),
            _ => return missing(),
        };
        let Some(number) = number else {
            if self.web && !self.work.sees {
                return refuse("Tap a numbered item on a page.");
            }
            if self.settings {
                return refuse("In settings Orryn presses only items it can read. Use a number from the screen.");
            }
            if self.access == Access::Run && !written(self.screen) {
                return Check::Go;
            }
            return self.ask(format!("Press a place in {name} that has no name"));
        };
        match item(number) {
            Some(found) if self.web && found.kind == "choice" && found.edit => refuse(&format!("That is a list. Write choose {number} 'one of its entries'.")),
            Some(found) if self.web && !found.tap && matches!(on, Target::Item(_)) => refuse("That item is only text and cannot be tapped."),
            Some(found) if self.settings && guarded(&found) => refuse(
                "Orryn does not change security, privacy, password, account or permission settings. The user has to do that.",
            ),
            Some(found)
                if self.settings
                    && matches!(found.kind.as_str(), "on" | "off")
                    && (self.outside || !self.access.works_alone()) =>
            {
                let to = if found.kind == "on" { "off" } else { "on" };
                self.approval(
                    format!("Switch {} {to} in {name}", called(&found)),
                    "This changes how your device works, so Orryn asks.",
                )
            }
            Some(found)
                if found.kind != "field"
                    && risky(&found, self.web)
                    && (self.access != Access::Run || matters(&found, self.screen)) =>
            {
                self.ask(format!("Press {} in {name}", called(&found)))
            }
            Some(_) => Check::Go,
            None => missing(),
        }
    }

    fn typing(&self, into: &Target, text: &str, enter: bool) -> Check {
        let name = &self.screen.name;
        let field = match into {
            Target::Item(number) => match item(*number) {
                Some(found) => Some(found),
                None => return refuse(format!("There is no item {number} on this screen. {}.", fields(&self.screen.items))),
            },
            Target::Focus if self.web => return refuse(format!("Give the number of the field to type in. {}.", fields(&self.screen.items))),
            Target::Focus => None,
            _ => return refuse("Tap that place first, then type without a number."),
        };
        let start = text.trim_start().to_lowercase();
        if text.chars().count() > TYPED || text.contains('\0') {
            return refuse("That text is too long to type.");
        }
        if ["javascript:", "data:", "vbscript:"].iter().any(|scheme| start.starts_with(scheme)) {
            return refuse("Orryn does not type scripts into apps.");
        }
        if let Some(found) = &field {
            if found.kind == "password" {
                return refuse("Orryn does not type into password fields. The user has to do that.");
            }
            if !found.edit {
                return refuse("That item is not a text field.");
            }
            if words(&found.label).iter().any(|word| ["terminal", "console", "shell"].contains(&word.as_str())) {
                return refuse("Orryn does not type into terminals inside apps. Use run_command.");
            }
        }
        let easy = field.as_ref().is_some_and(|field| {
            plain_search(field, text) || self.access == Access::Run && searches(field)
        });
        if !enter || easy {
            return Check::Go;
        }
        let place = field.map_or_else(|| "the field in use".into(), |field| called(&field));
        self.ask(format!("Type “{}” into {place} and press Enter in {name}", short(text, 300)))
    }

    fn keys(&self, keys: &Keys) -> Check {
        let plain = keys.mods.is_empty();
        if PHONE && !(plain && keys.key == "enter") {
            return refuse("A phone has only the key enter. Use tap, type, scroll, swipe, back or home.");
        }
        if self.web && !(plain && ["enter", "escape"].contains(&keys.key.as_str())) {
            return refuse("On a page only enter works as a key. Use tap, type and scroll.");
        }
        let quiet = self.access == Access::Run && !written(self.screen);
        match keys.weight() {
            Weight::Never(why) => refuse(why),
            Weight::Heavy if plain && ["enter", "space"].contains(&keys.key.as_str()) && quiet => Check::Go,
            Weight::Heavy => self.ask(format!("Press {keys} in {}", self.screen.name)),
            Weight::Light => Check::Go,
        }
    }

    fn fill(&self, number: usize, fields: &[(String, String)]) -> Check {
        for (on, text) in fields {
            let Some(field) = on.parse().ok().and_then(item) else {
                return refuse(format!("There is no field {on} on this page. {}.", super::fields(&self.screen.items)));
            };
            if field.kind == "password" {
                return refuse("Orryn does not type into password fields. Leave it out, and tell the user to fill it in.");
            }
            if field.edit
                && let Check::Refuse(out) = self.typing(&Target::Item(field.no), text, false)
            {
                return Check::Refuse(out);
            }
        }
        if number == 0 {
            return Check::Go;
        }
        let name = &self.screen.name;
        match item(number) {
            Some(button) if button.kind == "field" || button.kind == "choice" => refuse("The item for fill is the button to press after it, not a field."),
            Some(button) if risky(&button, true) => {
                let typed = Screen { items: Vec::new(), ..self.screen.clone() };
                let what = format!("Fill in this form on {name}, then press {}\n{}", called(&button), listed(fields));
                Desk { screen: &typed, ..*self }.ask(what)
            }
            Some(_) => Check::Go,
            None => missing(),
        }
    }

    fn browser(&self, action: &str, text: &str, number: usize, fields: &[(String, String)]) -> Check {
        if !self.web {
            return refuse(format!(
                "Not done: that tool is only for your own browser, and you are in {}, the user's own app. Go on there with control.",
                self.screen.name
            ));
        }
        if !browse::ACTIONS.contains(&action) {
            return refuse("Unknown browser action.");
        }
        if action == "fill" {
            return self.fill(number, fields);
        }
        if action == "page_tool" {
            let Some(tool) = self.screen.tools.iter().find(|tool| tool.name == text) else {
                return refuse("This page offers no tool with that name.");
            };
            if tool.reads {
                return Check::Go;
            }
            return self.ask(format!("Use “{}” of {name}: {}\n{}", tool.name, tool.about, listed(fields), name = self.screen.name));
        }
        let found = item(number);
        let needs = ["select", "check", "hover", "drag", "upload", "download"].contains(&action);
        if needs && found.is_none() {
            return missing();
        }
        if ["select", "check"].contains(&action) && found.as_ref().is_some_and(|field| field.kind == "password") {
            return refuse("Orryn does not use password fields. The user has to do that.");
        }
        if !browse::asks_first(action) {
            return Check::Go;
        }
        let name = &self.screen.name;
        if action == "answer" {
            let Some(question) = browse::asked::open() else {
                return refuse("The page has not asked anything that is still open.");
            };
            return self.ask(format!("Answer “{}” to this question of {name}:\n“{}”", short(text, 200), short(&question, 300)));
        }
        self.ask(match action {
            "upload" => format!("Attach the file {} to this page", short(text, 200)),
            "download" => {
                let what = found.map_or_else(String::new, |item| called(&item));
                format!("Download {what} from {name} to your Downloads/Orryn folder")
            }
            _ => format!("Run this script on {name}:\n{}", short(text, 400)),
        })
    }
}
