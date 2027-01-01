use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use parking_lot::{Mutex, MutexGuard};
use serde_json::{Value, json};

use crate::browse::{self, Touch, host::Order};

const APPS: &[(&str, &str)] = &[
    ("com.google.Chrome", "Google Chrome"),
    ("com.apple.Terminal", "Terminal"),
    ("net.whatsapp.WhatsApp", "WhatsApp"),
    ("com.apple.Notes", "Notes"),
];

#[derive(Default)]
struct Desk {
    front: usize,
    address: String,
    bar: String,
    typed: String,
    in_page: bool,
    sent: Vec<String>,
    page: String,
    filled: BTreeMap<u64, String>,
    focus: u64,
    log: Vec<String>,
}

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
static ALONE: Mutex<()> = Mutex::new(());

pub struct Stage {
    _alone: MutexGuard<'static, ()>,
    over: Arc<AtomicBool>,
}

impl Stage {
    pub fn set() -> Self {
        let alone = ALONE.lock();
        *DESK.lock() = Some(Desk::default());
        let over = Arc::new(AtomicBool::new(false));
        let ended = over.clone();
        std::thread::spawn(move || {
            while !ended.load(Ordering::Relaxed) {
                browse::host::orders().into_iter().for_each(serve);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Self { _alone: alone, over }
    }

    pub fn took(&self) -> Vec<String> {
        DESK.lock().as_mut().map(|desk| std::mem::take(&mut desk.log)).unwrap_or_default()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        *DESK.lock() = None;
        browse::change(|view| *view = browse::View::default());
    }
}

fn item(kind: &str, label: &str, value: &str) -> Value {
    let edit = kind == "field" || kind == "password";
    json!({ "kind": kind, "label": label, "value": value, "tap": kind == "button" || kind == "link", "edit": edit, "tag": "", "place": [100, 100, 200, 40] })
}

fn login(address: &str, typed: &str) -> Vec<Value> {
    if address.contains("facebook") {
        vec![
            item("text", "Facebook helps you connect and share with the people in your life.", ""),
            item("field", "Email address or phone number", typed),
            item("password", "Password", ""),
            item("button", "Log in", ""),
        ]
    } else if address.ends_with("help.example") {
        vec![item("link", "E-417: the machine stops", ""), item("link", "Opening hours", "")]
    } else if address.contains("wikipedia") {
        vec![item("text", "The Eiffel Tower is a wrought-iron tower in Paris. It was built from 1887 to 1889 and is 330 metres tall.", "")]
    } else {
        vec![item("text", &format!("Welcome to {address}"), ""), item("button", "Read more", "")]
    }
}

fn booking() -> Vec<Value> {
    let tick = json!({ "kind": "checkbox", "label": "This is my first visit", "value": "off", "tap": true, "edit": false, "tag": "", "place": [100, 300, 200, 40] });
    let mut all = vec![item("field", "Full name", ""), item("field", "Email", ""), tick, item("button", "Book the visit", ""), item("button", "Prices", "")];
    all.iter_mut().for_each(|item| item["tap"] = json!(true));
    all
}

fn on_the_web(desk: &Desk) -> Vec<Value> {
    let first = desk.filled.values().next().map_or("", String::as_str);
    let mut items = if desk.page.contains("clinic") { booking() } else { login(&desk.page, first) };
    for (at, text) in desk.filled.iter().filter(|_| desk.page.contains("clinic")) {
        items[*at as usize - 1]["value"] = json!(text);
    }
    for (at, item) in items.iter_mut().enumerate() {
        if item["tap"] == true || item["edit"] == true {
            item["no"] = json!(at + 1);
        }
    }
    items
}

fn answer(desk: &mut Desk, request: &Value) -> Value {
    let title = browse::host_of(&desk.page);
    match request["op"].as_str().unwrap_or_default() {
        "state" => json!({ "url": desk.page, "title": title, "ready": "complete", "left": false, "size": 9 }),
        "aim" => json!({ "x": 10, "y": request["item"], "dots": 1, "clear": true }),
        "landed" => json!({ "hit": true, "doc": desk.page }),
        "keyed" => json!({ "clear": true, "doc": desk.page }),
        "type" => {
            let text = request["text"].as_str().unwrap_or_default();
            desk.filled.insert(request["item"].as_u64().unwrap_or_default(), text.into());
            desk.log.push(format!("orryn's browser, typed: {text}"));
            json!({})
        }
        "check" => {
            let on = if request["on"] == true { "on" } else { "off" };
            desk.filled.insert(request["item"].as_u64().unwrap_or_default(), on.into());
            desk.log.push(format!("orryn's browser, ticked: {on}"));
            json!({})
        }
        "got" => json!({ "value": desk.filled.get(&request["item"].as_u64().unwrap_or_default()), "problem": "" }),
        "tell" => only(desk, |item| item["no"] == request["item"]),
        "focused" => only(desk, |item| item["no"] == desk.focus),
        "link" => json!({ "url": format!("{}/page-{}", desk.page, request["item"]) }),
        _ => json!({
            "id": browse::ID,
            "name": title,
            "title": title,
            "url": desk.page,
            "doc": desk.page,
            "items": on_the_web(desk),
        }),
    }
}

fn only(desk: &Desk, fits: impl Fn(&Value) -> bool) -> Value {
    json!({ "items": on_the_web(desk).into_iter().filter(fits).collect::<Vec<_>>(), "doc": desk.page })
}

fn touched(desk: &mut Desk, touch: Touch) {
    let done = match touch {
        Touch::Click(at) => {
            let items = on_the_web(desk);
            let item = items.iter().find(|item| item["no"].as_f64() == Some(at.y));
            desk.focus = at.y as u64;
            format!("clicked: {}", item.and_then(|item| item["label"].as_str()).unwrap_or("nothing"))
        }
        Touch::Enter => "pressed: Enter".into(),
        Touch::Move(_) => "pointed".into(),
        Touch::Drag(..) => "dragged".into(),
    };
    desk.log.push(format!("orryn's browser, {done}"));
}

fn serve(order: Order) {
    let mut desk = DESK.lock();
    let Some(desk) = desk.as_mut() else { return };
    match order {
        Order::Go(url) => {
            desk.log.push(format!("orryn's browser: {url}"));
            desk.page = url;
            desk.filled.clear();
            desk.focus = 0;
        }
        Order::Run(_, script, reply) => {
            let request = script.rsplit_once(")(").map_or("", |(_, last)| last.trim_end_matches(')'));
            let request: Value = serde_json::from_str(request).unwrap_or_default();
            let _ = reply.send(answer(desk, &request).to_string());
        }
        Order::Touch(touch, reply) => {
            touched(desk, touch);
            let _ = reply.send(true);
        }
        _ => {}
    }
}

fn screen(desk: &Desk) -> Value {
    let (id, name) = APPS[desk.front];
    let items = match desk.front {
        0 => {
            let mut items = vec![item("button", "Back", ""), item("field", "Address and search bar", &desk.bar), item("button", "New Tab", "")];
            items.extend(login(&desk.address, &desk.typed));
            items
        }
        1 => vec![item("field", "shell", "user@mac ~ %")],
        _ => {
            let mut items = vec![
                item("button", "New", ""),
                item("button", "Sara Khan", ""),
                item("field", "Message", &desk.typed),
                item("button", "Send", ""),
            ];
            items.extend(desk.sent.iter().map(|sent| item("text", &format!("You: {sent}"), "")));
            items
        }
    };
    json!({ "id": id, "name": name, "items": items })
}

fn enter(desk: &mut Desk, text: &str) {
    if desk.front == 0 {
        desk.log.push(format!("Google Chrome went to: {text}"));
        desk.address = text.into();
        desk.bar = text.into();
        desk.typed.clear();
    }
}

fn write(desk: &mut Desk, item: usize, text: &str) {
    desk.log.push(format!("{} typed: {text}", APPS[desk.front].1));
    desk.in_page = desk.front != 0 || item > 3;
    if desk.in_page { desk.typed = text.into() } else { desk.bar = text.into() }
}

fn front(desk: &mut Desk, named: &str) -> Option<()> {
    let plain = named.to_lowercase();
    desk.front = APPS.iter().position(|(id, name)| *id == named || name.to_lowercase().contains(&plain))?;
    desk.log.push(format!("{} came to the front", APPS[desk.front].1));
    Some(())
}

pub fn reply(method: &str, args: &Value) -> Option<Result<Value, String>> {
    let mut desk = DESK.lock();
    let desk = desk.as_mut()?;
    let text = |key: &str| args[key].as_str().unwrap_or_default();
    Some(Ok(match method {
        "checkPermission" | "requestPermission" if ["control", "files"].contains(&text("key")) => json!(true),
        "screenWatch" => json!(true),
        "screenAim" => {
            let share = |at: usize| args["place"][at].as_f64().unwrap_or_default() / 1000.0;
            json!({ "display": 1, "area": [share(0) * 1440.0, share(1) * 900.0, share(2) * 1440.0, share(3) * 900.0], "room": [1440, 900] })
        }
        "screenBusy" => json!(false),
        "screenFind" => {
            let wanted = text("app").to_lowercase();
            match APPS.iter().find(|(_, name)| !wanted.is_empty() && name.to_lowercase().contains(&wanted)) {
                Some((id, name)) => json!({ "id": id, "name": name }),
                None => return Some(Err(format!("No installed app is called {}", text("app")))),
            }
        }
        "openApp" => json!(front(desk, text("name")).is_some()),
        "screenOpen" => {
            front(desk, text("id"));
            if !text("link").is_empty() {
                enter(desk, text("link"));
            }
            screen(desk)
        }
        "screenLook" => screen(desk),
        "screenPeek" => {
            let there = APPS.iter().position(|(id, _)| *id == text("id")).unwrap_or(0);
            screen(&Desk { front: there, ..Desk::default() })
        }
        "screenType" => {
            write(desk, args["item"].as_u64().unwrap_or(0) as usize, text("text"));
            screen(desk)
        }
        "screenPress" => {
            if text("key") == "enter" && !desk.in_page {
                let address = desk.bar.clone();
                enter(desk, &address);
            }
            screen(desk)
        }
        "screenTap" => {
            desk.log.push(format!("{} pressed: {}", APPS[desk.front].1, text("label")));
            if text("label") == "Send" && !desk.typed.is_empty() {
                let sent = std::mem::take(&mut desk.typed);
                desk.sent.push(sent);
            }
            screen(desk)
        }
        "screenAct" => {
            let act = &args["act"];
            if act["op"] == "write" {
                write(desk, 2, act["text"].as_str().unwrap_or_default());
            }
            if let Some(into) = act["into"]["id"].as_str() {
                desk.log.push(format!("{} dragged to {}, {}", APPS[desk.front].1, act["to_x"], act["to_y"]));
                front(desk, into);
            }
            screen(desk)
        }
        "screenPicture" => {
            let made = image::DynamicImage::new_rgb8(320, 200).save_with_format(text("path"), image::ImageFormat::Png);
            desk.log.push(format!("pictured: {}", if text("id").is_empty() { "the screen" } else { text("id") }));
            json!(made.is_ok())
        }
        "screenKeep" => {
            desk.log.push("a picture was saved".into());
            json!({ "link": format!("/{}", text("name")), "place": format!("Pictures/Screenshots/{}", text("name")) })
        }
        "controlState" => Value::Null,
        "controlSet" => {
            desk.log.push(format!("{} set to {}", text("name"), text("value")));
            json!(if text("value") == "play" { "unable" } else { "done" })
        }
        "screenHand" => {
            desk.log.push(format!("handed over: {}", text("link")));
            front(desk, text("id"));
            desk.typed = "the picture".into();
            screen(desk)
        }
        "deviceStatus" | "battery" => return None,
        _ => return Some(Err("Not on this device".into())),
    }))
}
