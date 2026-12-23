use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFNumber, CFRetained, CFString, CFType, CGPoint, CGSize,
};
use objc2_foundation::{NSBundle, NSString};
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::macos::on_main;

const OPENING: Duration = Duration::from_secs(12);
const READING: Duration = Duration::from_secs(4);
const MOST: usize = 90;
const NODES: usize = 3_000;
const DEEPEST: usize = 70;
const LABEL: usize = 140;
const COMMAND: u64 = 1 << 20;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        name: *const CFString,
        value: *mut *mut CFType,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: *const CFType,
        name: *const CFString,
        value: *const CFType,
    ) -> i32;
    fn AXUIElementPerformAction(element: *const CFType, name: *const CFString) -> i32;
    fn AXUIElementCopyActionNames(element: *const CFType, names: *mut *mut CFType) -> i32;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, seconds: f32) -> i32;
    fn AXValueGetValue(value: *const CFType, kind: u32, out: *mut c_void) -> u8;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut CFType;
    fn CGEventKeyboardSetUnicodeString(event: *const CFType, length: usize, text: *const u16);
    fn CGEventCreateMouseEvent(
        source: *const c_void,
        kind: u32,
        at: CGPoint,
        button: u32,
    ) -> *mut CFType;
    fn CGEventSetFlags(event: *const CFType, flags: u64);
    fn CGEventPost(tap: u32, event: *const CFType);
}

pub fn media_key(action: &str) -> bool {
    const SYSTEM: usize = 14;
    const HELD: usize = 0xa00;
    let key: isize = match action {
        "play" | "pause" => 16,
        "next" => 17,
        "back" => 18,
        _ => return false,
    };
    if !super::macos::controls(false) {
        return false;
    }
    [(0xa, HELD), (0xb, 0xb00)].into_iter().all(|(state, flags)| {
        let data = (key << 16) | (state << 8);
        let event: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                class!(NSEvent),
                otherEventWithType: SYSTEM,
                location: CGPoint { x: 0.0, y: 0.0 },
                modifierFlags: flags,
                timestamp: 0.0f64,
                windowNumber: 0isize,
                context: null::<AnyObject>(),
                subtype: 8i16,
                data1: data,
                data2: -1isize
            ]
        };
        let Some(event) = event else {
            return false;
        };
        let raw: *const c_void = unsafe { msg_send![&*event, CGEvent] };
        if raw.is_null() {
            return false;
        }
        unsafe { CGEventPost(0, raw.cast()) };
        true
    })
}

#[derive(Clone)]
struct Node(CFRetained<CFType>);

unsafe impl Send for Node {}

#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    wide: f64,
    high: f64,
}

struct Seen {
    node: Node,
    label: String,
    edit: bool,
    secret: bool,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

fn owned(raw: *mut CFType) -> Option<CFRetained<CFType>> {
    NonNull::new(raw).map(|raw| unsafe { CFRetained::from_raw(raw) })
}

fn clean(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(LABEL)
        .collect()
}

impl Node {
    fn raw(&self) -> *const CFType {
        CFRetained::as_ptr(&self.0).as_ptr()
    }

    fn get(&self, name: &str) -> Option<CFRetained<CFType>> {
        let name = CFString::from_str(name);
        let mut value = null_mut();
        let outcome = unsafe { AXUIElementCopyAttributeValue(self.raw(), &*name, &mut value) };
        owned(value).filter(|_| outcome == 0)
    }

    fn text(&self, name: &str) -> String {
        let Some(value) = self.get(name) else {
            return String::new();
        };
        if let Some(text) = value.downcast_ref::<CFString>() {
            text.to_string()
        } else if let Some(number) = value.downcast_ref::<CFNumber>() {
            number.as_i64().unwrap_or_default().to_string()
        } else if let Some(flag) = value.downcast_ref::<CFBoolean>() {
            i32::from(flag.as_bool()).to_string()
        } else {
            String::new()
        }
    }

    fn list(&self, name: &str) -> Vec<Node> {
        self.get(name).map(nodes).unwrap_or_default()
    }

    fn set(&self, name: &str, value: &CFType) -> bool {
        let name = CFString::from_str(name);
        unsafe { AXUIElementSetAttributeValue(self.raw(), &*name, value) == 0 }
    }

    fn act(&self, name: &str) -> bool {
        let name = CFString::from_str(name);
        unsafe { AXUIElementPerformAction(self.raw(), &*name) == 0 }
    }

    fn acts(&self, name: &str) -> bool {
        let mut names = null_mut();
        let outcome = unsafe { AXUIElementCopyActionNames(self.raw(), &mut names) };
        owned(names).filter(|_| outcome == 0).is_some_and(|names| {
            nodes(names).iter().any(|found| {
                found
                    .0
                    .downcast_ref::<CFString>()
                    .is_some_and(|found| found.to_string() == name)
            })
        })
    }

    fn place(&self) -> Option<Place> {
        let (at, size) = (self.get("AXPosition")?, self.get("AXSize")?);
        let mut point = CGPoint { x: 0.0, y: 0.0 };
        let mut area = CGSize {
            width: 0.0,
            height: 0.0,
        };
        let read = unsafe {
            AXValueGetValue(CFRetained::as_ptr(&at).as_ptr(), 1, (&raw mut point).cast()) != 0
                && AXValueGetValue(
                    CFRetained::as_ptr(&size).as_ptr(),
                    2,
                    (&raw mut area).cast(),
                ) != 0
        };
        read.then_some(Place {
            x: point.x,
            y: point.y,
            wide: area.width,
            high: area.height,
        })
    }

    fn secret(&self) -> bool {
        self.text("AXSubrole") == "AXSecureTextField"
    }

    fn own(&self, role: &str, edit: bool) -> String {
        let mut names = vec!["AXTitle", "AXDescription"];
        if edit {
            names.push("AXPlaceholderValue");
        } else if role == "AXStaticText" {
            names.insert(0, "AXValue");
        }
        names.push("AXHelp");
        names
            .into_iter()
            .map(|name| clean(&self.text(name)))
            .find(|text| !text.is_empty())
            .unwrap_or_default()
    }

    fn children(&self, role: &str) -> Vec<Node> {
        if matches!(role, "AXTable" | "AXOutline") {
            let rows = self.list("AXVisibleRows");
            if !rows.is_empty() {
                return rows;
            }
        }
        self.list("AXChildren")
    }

    fn inner(&self, label: &mut String, depth: usize) {
        for child in self.list("AXChildren").into_iter().take(40) {
            if depth > 8 || label.chars().count() > LABEL {
                return;
            }
            let role = child.text("AXRole");
            if pressed(&role) || edited(&role) {
                continue;
            }
            let text = child.own(&role, false);
            if !text.is_empty() && !label.contains(&text) {
                if !label.is_empty() {
                    label.push_str(", ");
                }
                label.push_str(&text);
            }
            child.inner(label, depth + 1);
        }
    }

    fn describe(&self, role: &str, edit: bool, tap: bool) -> String {
        let mut label = self.own(role, edit);
        if tap && !edit && (label.is_empty() || role == "AXRow") {
            self.inner(&mut label, 0);
        }
        clean(&label)
    }
}

fn nodes(value: CFRetained<CFType>) -> Vec<Node> {
    let Some(list) = value.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    (0..list.count())
        .filter_map(|at| {
            let raw = unsafe { list.value_at_index(at) }
                .cast::<CFType>()
                .cast_mut();
            NonNull::new(raw).map(|raw| Node(unsafe { CFRetained::retain(raw) }))
        })
        .collect()
}

fn pressed(role: &str) -> bool {
    matches!(
        role,
        "AXButton"
            | "AXLink"
            | "AXCheckBox"
            | "AXRadioButton"
            | "AXPopUpButton"
            | "AXMenuButton"
            | "AXMenuItem"
            | "AXDisclosureTriangle"
            | "AXRow"
    )
}

fn edited(role: &str) -> bool {
    matches!(role, "AXTextField" | "AXTextArea" | "AXComboBox")
}

#[derive(Default)]
struct Front {
    id: String,
    name: String,
    pid: i32,
}

fn front() -> Front {
    on_main(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| facts(&app))
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

fn facts(app: &NSRunningApplication) -> Front {
    Front {
        id: app
            .bundleIdentifier()
            .map(|id| id.to_string())
            .unwrap_or_default(),
        name: app
            .localizedName()
            .map(|name| name.to_string())
            .unwrap_or_default(),
        pid: app.processIdentifier(),
    }
}

fn rank(name: &str, wanted: &str) -> Option<usize> {
    let plain = |text: &str| {
        text.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    let (name, wanted) = (plain(name), plain(wanted));
    if wanted.is_empty() {
        None
    } else if name == wanted {
        Some(0)
    } else {
        name.contains(&wanted).then_some(name.len())
    }
}

fn installed(wanted: &str) -> Vec<(usize, PathBuf, String)> {
    let mut folders: Vec<PathBuf> = [
        "/Applications",
        "/Applications/Utilities",
        "/System/Applications",
        "/System/Applications/Utilities",
        "/System/Library/CoreServices",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    folders.extend(dirs::home_dir().map(|home| home.join("Applications")));
    folders
        .into_iter()
        .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_stem()?.to_str()?.to_string();
            let app = path.extension().is_some_and(|end| end == "app");
            let rank = rank(&name, wanted).filter(|_| app)?;
            Some((rank, path, name))
        })
        .collect()
}

pub fn find(wanted: &str) -> Result<Value, String> {
    let name = wanted.to_string();
    let running = on_main(move |_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .map(|app| facts(&app))
            .filter_map(|app| rank(&app.name, &name).map(|rank| (rank, app.id, app.name)))
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    let mut found: Vec<(usize, String, String)> = running;
    found.extend(
        installed(wanted)
            .into_iter()
            .filter_map(|(rank, path, name)| {
                let path = NSString::from_str(path.to_str()?);
                let id = NSBundle::bundleWithPath(&path)?.bundleIdentifier()?;
                Some((rank, id.to_string(), name))
            }),
    );
    found
        .into_iter()
        .filter(|(_, id, _)| !id.is_empty())
        .min_by_key(|(rank, _, _)| *rank)
        .map(|(_, id, name)| json!({ "id": id, "name": name }))
        .ok_or_else(|| format!("No installed app is called {wanted}"))
}

fn launch(id: &str) -> Result<(), String> {
    let started = std::process::Command::new("/usr/bin/open")
        .args(["-b", id])
        .status()
        .is_ok_and(|status| status.success());
    if !started {
        return Err("That app could not be opened".into());
    }
    let asked = Instant::now();
    while front().id != id {
        if asked.elapsed() > OPENING {
            return Err("The app did not come to the front".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_millis(400));
    Ok(())
}

fn ensure(id: &str) -> Result<Front, String> {
    let now = front();
    if now.id == id {
        return Ok(now);
    }
    if now.pid != std::process::id() as i32 {
        return Err("A different app is in front now".into());
    }
    launch(id)?;
    Ok(front())
}

fn window(app: &Node) -> Option<Node> {
    ["AXFocusedWindow", "AXMainWindow"]
        .into_iter()
        .find_map(|name| app.get(name).map(Node))
        .or_else(|| app.list("AXWindows").into_iter().next())
}

struct Reader {
    items: Vec<Value>,
    seen: Vec<Seen>,
    frame: Option<Place>,
    visited: usize,
    started: Instant,
}

impl Reader {
    fn hidden(&self, place: Place) -> bool {
        self.frame.is_some_and(|frame| {
            place.wide > 0.0
                && place.high > 0.0
                && (place.x >= frame.x + frame.wide
                    || place.y >= frame.y + frame.high
                    || place.x + place.wide <= frame.x
                    || place.y + place.high <= frame.y)
        })
    }

    fn walk(&mut self, node: &Node, inside: bool, depth: usize) {
        self.visited += 1;
        if depth > DEEPEST
            || self.visited > NODES
            || self.items.len() >= MOST
            || self.started.elapsed() > READING
        {
            return;
        }
        if node.place().is_some_and(|place| self.hidden(place)) {
            return;
        }
        let role = node.text("AXRole");
        let edit = edited(&role);
        let tap = pressed(&role)
            || matches!(
                role.as_str(),
                "AXImage" | "AXStaticText" | "AXCell" | "AXGroup"
            ) && !inside
                && node.acts("AXPress");
        let named = matches!(role.as_str(), "AXStaticText" | "AXHeading" | "AXImage");
        if edit || tap || named && !inside {
            let secret = edit && node.secret();
            let label = node.describe(&role, edit, tap);
            if edit || tap || !label.is_empty() {
                let kind = if secret {
                    "password"
                } else if edit {
                    "field"
                } else if matches!(role.as_str(), "AXCheckBox" | "AXRadioButton") {
                    if node.text("AXValue") == "0" {
                        "off"
                    } else {
                        "on"
                    }
                } else if tap {
                    "button"
                } else {
                    "text"
                };
                let value = if edit && !secret {
                    clean(&node.text("AXValue"))
                } else {
                    String::new()
                };
                self.items.push(json!({
                    "kind": kind,
                    "label": label,
                    "value": value,
                    "tap": tap || edit,
                    "edit": edit && !secret,
                    "tag": node.text("AXIdentifier"),
                }));
                self.seen.push(Seen {
                    node: node.clone(),
                    label,
                    edit,
                    secret,
                });
            }
        }
        if edit {
            return;
        }
        for child in node.children(&role) {
            self.walk(&child, inside || tap, depth + 1);
        }
    }
}

fn read() -> Result<Value, String> {
    let now = front();
    if now.pid == 0 {
        return Err("The screen could not be read".into());
    }
    if now.pid == std::process::id() as i32 {
        return Ok(json!({ "id": now.id, "name": now.name, "items": [] }));
    }
    let app = owned(unsafe { AXUIElementCreateApplication(now.pid) })
        .map(Node)
        .ok_or("The app could not be read")?;
    unsafe { AXUIElementSetMessagingTimeout(app.raw(), 2.0) };
    app.set("AXManualAccessibility", CFBoolean::new(true));
    let started = Instant::now();
    loop {
        let mut reader = Reader {
            items: Vec::new(),
            seen: Vec::new(),
            frame: None,
            visited: 0,
            started: Instant::now(),
        };
        if let Some(window) = window(&app) {
            reader.frame = window.place();
            reader.walk(&window, false, 0);
        }
        if reader.items.len() >= 4 || started.elapsed() > READING {
            *SEEN.lock() = reader.seen;
            return Ok(json!({ "id": now.id, "name": now.name, "items": reader.items }));
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn settled() -> Result<Value, String> {
    std::thread::sleep(Duration::from_millis(700));
    read()
}

fn post(event: *mut CFType, flags: u64) {
    if let Some(event) = owned(event) {
        let raw = CFRetained::as_ptr(&event).as_ptr();
        unsafe {
            CGEventSetFlags(raw, flags);
            CGEventPost(0, raw);
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn key(code: u16, flags: u64) {
    for down in [true, false] {
        post(
            unsafe { CGEventCreateKeyboardEvent(null(), code, down) },
            flags,
        );
    }
}

fn write(text: &str) {
    let chars: Vec<char> = text.chars().collect();
    for part in chars.chunks(10) {
        let units: Vec<u16> = part.iter().collect::<String>().encode_utf16().collect();
        for down in [true, false] {
            let event = unsafe { CGEventCreateKeyboardEvent(null(), 0, down) };
            if !event.is_null() {
                unsafe { CGEventKeyboardSetUnicodeString(event, units.len(), units.as_ptr()) };
            }
            post(event, 0);
        }
    }
}

pub fn insert(text: &str) -> bool {
    let allowed = super::macos::controls(true);
    if allowed {
        write(text);
    }
    allowed
}

fn click(place: Place) {
    let at = CGPoint {
        x: place.x + place.wide / 2.0,
        y: place.y + place.high / 2.0,
    };
    for kind in [5, 1, 2] {
        post(unsafe { CGEventCreateMouseEvent(null(), kind, at, 0) }, 0);
    }
}

fn chosen(item: usize) -> Result<Seen, String> {
    let seen = SEEN.lock();
    item.checked_sub(1)
        .and_then(|at| seen.get(at))
        .map(|found| Seen {
            node: found.node.clone(),
            label: found.label.clone(),
            edit: found.edit,
            secret: found.secret,
        })
        .ok_or_else(|| "There is no item with that number".into())
}

pub fn open(id: &str, _name: &str) -> Result<Value, String> {
    launch(id)?;
    settled()
}

pub fn look() -> Result<Value, String> {
    read()
}

pub fn tap(id: &str, item: usize, label: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    let role = found.node.text("AXRole");
    if found.label != label || found.node.describe(&role, found.edit, !found.edit) != label {
        return Err("The screen changed before the tap".into());
    }
    let done = if found.edit {
        found.node.set("AXFocused", CFBoolean::new(true))
    } else {
        found.node.act("AXPress")
            || role == "AXRow" && found.node.set("AXSelected", CFBoolean::new(true))
    };
    if !done {
        let place = found
            .node
            .place()
            .filter(|place| place.wide > 0.0 && place.high > 0.0)
            .ok_or("That item cannot be tapped")?;
        click(place);
    }
    settled()
}

pub fn type_text(id: &str, item: usize, text: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    if found.secret || found.node.secret() {
        return Err("Orryn does not type into password fields".into());
    }
    if !found.edit {
        return Err("That item is not a text field".into());
    }
    let focused = found.node.set("AXFocused", CFBoolean::new(true));
    std::thread::sleep(Duration::from_millis(120));
    let value = CFString::from_str(text);
    found.node.set("AXValue", &value);
    std::thread::sleep(Duration::from_millis(150));
    if clean(&found.node.text("AXValue")) != clean(text) {
        if !focused {
            match found.node.place() {
                Some(place) => click(place),
                None => return Err("That field did not accept the text".into()),
            }
        }
        if front().id != id {
            return Err("A different app is in front now".into());
        }
        key(0, COMMAND);
        key(51, 0);
        write(text);
    }
    settled()
}

fn largest(node: &Node, depth: usize, best: &mut Option<(f64, Node)>) {
    if depth > 30 {
        return;
    }
    let role = node.text("AXRole");
    if matches!(role.as_str(), "AXScrollArea" | "AXWebArea")
        && let Some(place) = node.place()
        && best
            .as_ref()
            .is_none_or(|(area, _)| place.wide * place.high > *area)
        && node.acts("AXScrollDownByPage")
    {
        *best = Some((place.wide * place.high, node.clone()));
    }
    if matches!(role.as_str(), "AXTable" | "AXOutline" | "AXRow") {
        return;
    }
    for child in node.list("AXChildren").into_iter().take(60) {
        largest(&child, depth + 1, best);
    }
}

pub fn press(id: &str, name: &str) -> Result<Value, String> {
    let now = ensure(id)?;
    match name {
        "enter" => key(36, 0),
        "back" => key(53, 0),
        "scroll_down" | "scroll_up" => {
            let down = name == "scroll_down";
            let app = owned(unsafe { AXUIElementCreateApplication(now.pid) }).map(Node);
            let mut best = None;
            if let Some(window) = app.as_ref().and_then(window) {
                largest(&window, 0, &mut best);
            }
            let action = if down {
                "AXScrollDownByPage"
            } else {
                "AXScrollUpByPage"
            };
            if !best.is_some_and(|(_, area)| area.act(action)) {
                key(if down { 121 } else { 116 }, 0);
            }
        }
        _ => return Err("That key is not supported".into()),
    }
    settled()
}
