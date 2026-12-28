use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{NonNull, null, null_mut};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_foundation::{NSBundle, NSString};
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::desktop::{arrived, marked, moved, settled, until};
use super::macos::on_main;

const OPENING: Duration = Duration::from_secs(12);
const READING: Duration = Duration::from_secs(4);
const MOST: usize = 90;
const NODES: usize = 3_000;
const DEEPEST: usize = 70;
const LABEL: usize = 140;
const SHIFT: u64 = 1 << 17;
const CONTROL: u64 = 1 << 18;
const OPTION: u64 = 1 << 19;
const COMMAND: u64 = 1 << 20;
const ESCAPE: u16 = 53;
const HARDWARE: i32 = 1;
const ANY_INPUT: u32 = u32::MAX;
const HOLD: Duration = Duration::from_millis(700);
const ARRIVING: Duration = Duration::from_millis(150);
const FILLING: Duration = Duration::from_millis(250);
const LIFT: f64 = 14.0;
const AROUND: usize = 25;
const BUSY: i32 = -25204;
const CLICKS: u32 = 1;
const BROWSERS: &[&str] = &[
    "com.google.chrome",
    "org.chromium.",
    "com.microsoft.edgemac",
    "com.brave.browser",
    "com.vivaldi.",
    "com.operasoftware.",
    "company.thebrowser.",
    "ai.perplexity.",
];
const FACTS: [&str; 12] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXValue",
    "AXHelp",
    "AXPlaceholderValue",
    "AXIdentifier",
    "AXPosition",
    "AXSize",
    "AXEnabled",
    "AXSelected",
];

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        name: *const CFString,
        value: *mut *mut CFType,
    ) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(
        element: *const CFType,
        names: *const c_void,
        options: u32,
        values: *mut *mut CFType,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> *mut CFType;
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
    fn CGEventSetIntegerValueField(event: *const CFType, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *const CFType);
    fn CGEventSetLocation(event: *const CFType, at: CGPoint);
    fn CGEventCreate(source: *const c_void) -> *mut CFType;
    fn CGEventGetLocation(event: *const CFType) -> CGPoint;
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        unit: u32,
        wheels: u32,
        one: i32,
        two: i32,
        three: i32,
    ) -> *mut CFType;
    fn CGEventSourceSecondsSinceLastEventType(source: i32, kind: u32) -> f64;
    fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn AXUIElementCreateSystemWide() -> *mut CFType;
    fn AXUIElementCopyElementAtPosition(
        root: *const CFType,
        x: f32,
        y: f32,
        found: *mut *mut CFType,
    ) -> i32;
    fn AXUIElementGetPid(element: *const CFType, pid: *mut i32) -> i32;
    fn CGGetDisplaysWithPoint(at: CGPoint, most: u32, found: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const CFString;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: *const CFType, key: *const CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn IsSecureEventInputEnabled() -> bool;
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        held: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        most: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

pub fn media_key(action: &str) -> bool {
    const SYSTEM: usize = 14;
    const HELD: usize = 0xa00;
    let key: isize = match action {
        "play" | "pause" => 16,
        "next" => 17,
        "previous" => 18,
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

impl Place {
    fn share(self, inner: Place) -> Option<[i32; 4]> {
        let part = |value: f64, whole: f64| (value / whole * 1000.0).round() as i32;
        (self.wide > 0.0 && self.high > 0.0 && inner.wide > 0.0 && inner.high > 0.0).then(|| {
            [
                part(inner.x - self.x, self.wide),
                part(inner.y - self.y, self.high),
                part(inner.wide, self.wide),
                part(inner.high, self.high),
            ]
        })
    }

    fn at(self, x: f64, y: f64) -> CGPoint {
        CGPoint { x: self.x + self.wide * x / 1000.0, y: self.y + self.high * y / 1000.0 }
    }
}

#[derive(Default)]
struct Facts {
    role: String,
    subrole: String,
    title: String,
    about: String,
    value: String,
    help: String,
    hint: String,
    tag: String,
    place: Option<Place>,
    disabled: bool,
    selected: bool,
}

impl Facts {
    fn secret(&self) -> bool {
        self.subrole == "AXSecureTextField"
    }

    fn own(&self, edit: bool) -> String {
        let value = if self.role == "AXStaticText" { self.value.as_str() } else { "" };
        let hint = if edit { self.hint.as_str() } else { "" };
        [value, &self.title, &self.about, hint, &self.help]
            .into_iter()
            .map(clean)
            .find(|text| !text.is_empty())
            .unwrap_or_default()
    }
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
        self.get(name).map(|value| written(&value)).unwrap_or_default()
    }

    fn facts(&self) -> Facts {
        let names: Vec<CFRetained<CFString>> =
            FACTS.iter().map(|name| CFString::from_str(name)).collect();
        let names = CFArray::from_retained_objects(&names);
        let mut values = null_mut();
        let outcome = unsafe {
            AXUIElementCopyMultipleAttributeValues(
                self.raw(),
                CFRetained::as_ptr(&names).as_ptr().cast(),
                0,
                &mut values,
            )
        };
        let Some(values) = owned(values).filter(|_| outcome == 0).map(nodes) else {
            return Facts::default();
        };
        let text = |at: usize| values.get(at).map(|value| written(&value.0)).unwrap_or_default();
        Facts {
            role: text(0),
            subrole: text(1),
            title: text(2),
            about: text(3),
            value: text(4),
            help: text(5),
            hint: text(6),
            tag: text(7),
            place: values.get(8).zip(values.get(9)).and_then(|(at, size)| placed(&at.0, &size.0)),
            disabled: text(10) == "0",
            selected: text(11) == "1",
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
        matches!(unsafe { AXUIElementPerformAction(self.raw(), &*name) }, 0 | BUSY)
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
        placed(&at, &size)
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
            let facts = child.facts();
            if pressed(&facts.role) || edited(&facts.role) {
                continue;
            }
            let text = facts.own(false);
            if !text.is_empty() && !label.contains(&text) {
                if !label.is_empty() {
                    label.push_str(", ");
                }
                label.push_str(&text);
            }
            child.inner(label, depth + 1);
        }
    }

    fn describe(&self, facts: &Facts, edit: bool, tap: bool) -> String {
        let mut label = facts.own(edit);
        if tap && !edit && (label.is_empty() || facts.role == "AXRow") {
            self.inner(&mut label, 0);
        }
        clean(&label)
    }
}

fn written(value: &CFType) -> String {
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

fn placed(at: &CFType, size: &CFType) -> Option<Place> {
    let mut point = CGPoint { x: 0.0, y: 0.0 };
    let mut area = CGSize { width: 0.0, height: 0.0 };
    let read = unsafe {
        AXValueGetValue(at, 1, (&raw mut point).cast()) != 0
            && AXValueGetValue(size, 2, (&raw mut area).cast()) != 0
    };
    read.then_some(Place { x: point.x, y: point.y, wide: area.width, high: area.height })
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

fn launch(id: &str, link: &str) -> Result<(), String> {
    let started = std::process::Command::new("/usr/bin/open")
        .args(["-b", id])
        .args(Some(link).filter(|link| !link.is_empty()))
        .status()
        .is_ok_and(|status| status.success());
    if !started {
        return Err("That app could not be opened".into());
    }
    if !until(OPENING, || front().id == id) {
        return Err("The app did not come to the front".into());
    }
    std::thread::sleep(ARRIVING);
    Ok(())
}

fn running(id: &str) -> Option<Front> {
    let id = id.to_string();
    on_main(move |_| {
        let all = NSWorkspace::sharedWorkspace().runningApplications();
        all.iter().map(|app| facts(&app)).find(|app| app.id == id)
    })
    .flatten()
}

fn ensure(id: &str) -> Result<Front, String> {
    let now = front();
    if now.id == id {
        return Ok(now);
    }
    if now.pid != std::process::id() as i32 {
        return Err("A different app is in front now".into());
    }
    launch(id, "")?;
    Ok(front())
}

fn window(app: &Node) -> Option<Node> {
    ["AXFocusedWindow", "AXMainWindow"]
        .into_iter()
        .find_map(|name| app.get(name).map(Node))
        .or_else(|| app.list("AXWindows").into_iter().next())
}

#[derive(Default)]
struct Reader {
    items: Vec<(bool, Value, Seen)>,
    frame: Option<Place>,
    whole: Option<Place>,
    browser: bool,
    page: usize,
    visited: usize,
    started: Option<Instant>,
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

    fn spent(&self) -> bool {
        self.visited > NODES || self.started.is_some_and(|started| started.elapsed() > READING)
    }

    fn room(&self, page: bool) -> bool {
        if self.browser && !page {
            self.items.len() - self.page < AROUND
        } else if self.browser {
            self.page < MOST
        } else {
            self.items.len() < MOST
        }
    }

    fn add(&mut self, page: bool, kind: &str, label: String, facts: &Facts, node: &Node) {
        let (secret, edit) = (kind == "password", matches!(kind, "field" | "password"));
        let value = if kind == "field" { clean(&facts.value) } else { String::new() };
        self.page += usize::from(page);
        self.items.push((
            page,
            json!({
                "kind": kind,
                "label": label,
                "value": value,
                "tap": kind != "text",
                "edit": kind == "field",
                "tag": facts.tag,
                "place": facts.place.zip(self.whole).and_then(|(place, whole)| whole.share(place)),
            }),
            Seen { node: node.clone(), label, edit, secret },
        ));
    }

    fn walk(&mut self, node: &Node, inside: bool, page: bool, depth: usize) {
        self.visited += 1;
        if depth > DEEPEST || self.spent() {
            return;
        }
        let facts = node.facts();
        if facts.place.is_some_and(|place| self.hidden(place)) {
            return;
        }
        let role = facts.role.as_str();
        let page = page || role == "AXWebArea";
        let edit = edited(role);
        let tap = pressed(role)
            || matches!(role, "AXImage" | "AXStaticText" | "AXCell" | "AXGroup")
                && !inside
                && node.acts("AXPress");
        let named = matches!(role, "AXStaticText" | "AXHeading" | "AXImage");
        if (edit || tap || named && !inside) && !facts.disabled && self.room(page) {
            let label = node.describe(&facts, edit, tap);
            if edit || tap || !label.is_empty() {
                let kind = if edit && facts.secret() {
                    "password"
                } else if edit {
                    "field"
                } else if matches!(role, "AXCheckBox" | "AXRadioButton") {
                    if facts.value == "0" { "off" } else { "on" }
                } else if tap {
                    "button"
                } else {
                    "text"
                };
                self.add(page, kind, label, &facts, node);
            }
        }
        if edit || role == "AXMenuItem" && !facts.selected {
            return;
        }
        for child in node.children(role) {
            self.walk(&child, inside || tap, page, depth + 1);
        }
    }

    fn menus(&mut self, app: &Node) -> Vec<(Node, Facts)> {
        let bar: Vec<(Node, Facts)> = app
            .get("AXMenuBar")
            .map(|bar| Node(bar).list("AXChildren"))
            .unwrap_or_default()
            .into_iter()
            .skip(1)
            .map(|item| {
                let facts = item.facts();
                (item, facts)
            })
            .collect();
        for menu in app.list("AXChildren") {
            if menu.text("AXRole") == "AXMenu" {
                self.walk(&menu, false, false, 0);
            }
        }
        for (item, _) in bar.iter().filter(|(_, facts)| facts.selected) {
            for menu in item.list("AXChildren") {
                self.walk(&menu, false, false, 0);
            }
        }
        bar
    }

    fn enough(&self) -> bool {
        if self.browser { self.page > 0 } else { self.items.len() >= 4 }
    }
}

fn read(patient: bool) -> Result<Value, String> {
    let now = front();
    if now.pid == 0 {
        return Err("The screen could not be read".into());
    }
    if now.pid == std::process::id() as i32 {
        return Ok(json!({ "id": now.id, "name": now.name, "items": [] }));
    }
    let (shown, seen) = view(&now, patient)?;
    *SEEN.lock() = seen;
    Ok(marked(json!({ "id": now.id, "name": now.name, "items": shown })))
}

fn view(now: &Front, patient: bool) -> Result<(Vec<Value>, Vec<Seen>), String> {
    let app = owned(unsafe { AXUIElementCreateApplication(now.pid) })
        .map(Node)
        .ok_or("The app could not be read")?;
    unsafe { AXUIElementSetMessagingTimeout(app.raw(), 2.0) };
    let id = now.id.to_lowercase();
    let browser = BROWSERS.iter().any(|known| id.starts_with(known));
    app.set("AXManualAccessibility", CFBoolean::new(true));
    if browser {
        app.set("AXEnhancedUserInterface", CFBoolean::new(true));
    }
    let started = Instant::now();
    loop {
        let mut reader = Reader { browser, started: Some(Instant::now()), ..Reader::default() };
        let front = window(&app);
        reader.whole = front.as_ref().and_then(Node::place);
        let bar = reader.menus(&app);
        if reader.items.is_empty() {
            if let Some(window) = front {
                reader.frame = reader.whole;
                reader.walk(&window, false, false, 0);
            }
            if patient && !reader.enough() && started.elapsed() < READING {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            for (item, facts) in bar.iter().filter(|(_, facts)| !facts.title.is_empty()) {
                reader.add(false, "button", format!("{} menu", clean(&facts.title)), facts, item);
            }
        }
        let mut items = reader.items;
        items.sort_by_key(|(page, _, _)| browser && !page);
        return Ok(items.into_iter().map(|(_, item, seen)| (item, seen)).unzip());
    }
}

fn after() -> Result<Value, String> {
    settled(|| read(false))
}

fn post(event: *mut CFType, flags: u64) {
    if let Some(event) = owned(event) {
        let raw = CFRetained::as_ptr(&event).as_ptr();
        unsafe {
            CGEventSetFlags(raw, flags);
            CGEventPost(0, raw);
        }
        moved(false);
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn key(code: u16, flags: u64) {
    if code == ESCAPE {
        moved(true);
    }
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

fn mouse(kind: u32, at: CGPoint, button: u32, count: i64) {
    let event = unsafe { CGEventCreateMouseEvent(null(), kind, at, button) };
    if !event.is_null() {
        unsafe { CGEventSetIntegerValueField(event, CLICKS, count) };
    }
    post(event, 0);
}

fn click_at(at: CGPoint, how: &str) {
    mouse(5, at, 0, 0);
    let (down, up, button) = if how == "menu" { (3, 4, 1) } else { (1, 2, 0) };
    for count in 1..=if how == "double" { 2 } else { 1 } {
        mouse(down, at, button, count);
        mouse(up, at, button, count);
    }
}

fn click(place: Place, how: &str) {
    click_at(place.at(500.0, 500.0), how);
}

fn wheel(at: CGPoint, across: f64, down: f64) {
    const PARTS: i32 = 8;
    mouse(5, at, 0, 0);
    let part = |whole: f64| -(whole / f64::from(PARTS)).round() as i32;
    for _ in 0..PARTS {
        let event = unsafe { CGEventCreateScrollWheelEvent2(null(), 0, 2, part(down), part(across), 0) };
        if !event.is_null() {
            unsafe { CGEventSetLocation(event, at) };
        }
        post(event, 0);
    }
}

fn grab(at: CGPoint) {
    mouse(5, at, 0, 0);
    mouse(1, at, 0, 1);
    std::thread::sleep(HOLD / 3);
}

fn glide(from: CGPoint, to: CGPoint, parts: i32) {
    for part in 1..=parts {
        let share = f64::from(part) / f64::from(parts);
        let at = CGPoint { x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share };
        mouse(6, at, 0, 1);
    }
    std::thread::sleep(HOLD / 3);
}

fn drag(from: CGPoint, to: CGPoint) {
    grab(from);
    glide(from, to, 24);
    mouse(2, to, 0, 1);
}

fn carry(from: CGPoint, id: &str, x: f64, y: f64) -> Result<(), String> {
    let lifted = CGPoint { x: from.x + LIFT, y: from.y + LIFT };
    grab(from);
    glide(from, lifted, 6);
    let place = launch(id, "").and_then(|()| {
        let there = front();
        belongs(&there, frame(&there)?.at(x, y))
    });
    match place {
        Ok(to) => {
            glide(lifted, to, 30);
            mouse(2, to, 0, 1);
            Ok(())
        }
        Err(problem) => {
            key(ESCAPE, 0);
            mouse(2, lifted, 0, 1);
            Err(problem)
        }
    }
}

fn typed(letter: char) -> Option<(u16, u64)> {
    let wanted = letter.to_string();
    on_main(move |_| {
        let source = owned(unsafe { TISCopyCurrentASCIICapableKeyboardLayoutInputSource() })?;
        let raw = CFRetained::as_ptr(&source).as_ptr();
        let layout = unsafe { TISGetInputSourceProperty(raw, kTISPropertyUnicodeKeyLayoutData).as_ref() }?;
        let (layout, keyboard) = (layout.byte_ptr(), u32::from(unsafe { LMGetKbdType() }));
        let written = |code: u16, held: u32| {
            let (mut dead, mut length, mut text) = (0u32, 0usize, [0u16; 4]);
            let outcome = unsafe {
                UCKeyTranslate(
                    layout.cast(), code, 3, held, keyboard, 1, &mut dead, text.len(), &mut length, text.as_mut_ptr(),
                )
            };
            (outcome == 0).then(|| String::from_utf16_lossy(&text[..length.min(text.len())]))
        };
        [(0, 0), (2, SHIFT)].into_iter().find_map(|(held, flags)| {
            (0..64u16).find(|code| written(*code, held).as_ref() == Some(&wanted)).map(|code| (code, flags))
        })
    })
    .flatten()
}

fn combination(name: &str, held: &[Value]) -> Result<(), String> {
    const NAMED: &[(&str, u16)] = &[
        ("enter", 36), ("tab", 48), ("space", 49), ("delete", 51), ("escape", ESCAPE), ("left", 123), ("right", 124),
        ("down", 125), ("up", 126), ("page_up", 116), ("page_down", 121), ("home", 115), ("end", 119), ("f1", 122),
        ("f2", 120), ("f3", 99), ("f4", 118), ("f5", 96), ("f6", 97), ("f7", 98), ("f8", 100), ("f9", 101),
        ("f10", 109), ("f11", 103), ("f12", 111),
    ];
    let flags = held.iter().filter_map(Value::as_str).fold(0, |flags, part| {
        flags
            | match part {
                "cmd" => COMMAND,
                "ctrl" => CONTROL,
                "alt" => OPTION,
                "shift" => SHIFT,
                _ => 0,
            }
    });
    if let Some((_, code)) = NAMED.iter().find(|(known, _)| *known == name) {
        key(*code, flags);
        return Ok(());
    }
    let letter = name.chars().next().ok_or("That key is not supported")?;
    if flags & !SHIFT == 0 {
        let upper = flags == SHIFT;
        write(&if upper { letter.to_uppercase().to_string() } else { letter.to_string() });
        return Ok(());
    }
    let (code, more) = typed(letter).ok_or("That key is not on this keyboard")?;
    key(code, flags | more);
    Ok(())
}

pub fn idle() -> Duration {
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(HARDWARE, ANY_INPUT) };
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

pub fn escape_down() -> bool {
    unsafe { CGEventSourceKeyState(HARDWARE, ESCAPE) }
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

pub fn open(id: &str, _name: &str, link: &str) -> Result<Value, String> {
    launch(id, link)?;
    arrived(read)
}

pub fn peek(id: &str, _name: &str, back: &str) -> Result<Value, String> {
    let there = match running(id).filter(|app| frame(app).is_ok()) {
        Some(there) => there,
        None => {
            launch(id, "")?;
            let there = front();
            view(&there, true)?;
            launch(back, "")?;
            there
        }
    };
    let (items, _) = view(&there, true)?;
    Ok(json!({ "id": there.id, "name": there.name, "items": items }))
}

pub fn look() -> Result<Value, String> {
    read(true)
}

pub fn tap(id: &str, item: usize, label: &str, how: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    let facts = found.node.facts();
    let bar = facts.role == "AXMenuBarItem";
    if found.label != label
        || !bar && found.node.describe(&facts, found.edit, !found.edit) != label
    {
        return Err("The screen changed before the tap".into());
    }
    let done = match how {
        "press" if found.edit => found.node.set("AXFocused", CFBoolean::new(true)),
        "press" => {
            found.node.act("AXPress")
                || facts.role == "AXRow" && found.node.set("AXSelected", CFBoolean::new(true))
        }
        "menu" => found.node.acts("AXShowMenu") && found.node.act("AXShowMenu"),
        _ => false,
    };
    if !done {
        let place = facts
            .place
            .filter(|place| place.wide > 0.0 && place.high > 0.0)
            .ok_or("That item cannot be tapped")?;
        click(place, how);
    }
    after()
}

pub fn type_text(id: &str, item: usize, text: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    if found.secret || found.node.facts().secret() {
        return Err("Orryn does not type into password fields".into());
    }
    if !found.edit {
        return Err("That item is not a text field".into());
    }
    let focused = found.node.set("AXFocused", CFBoolean::new(true));
    std::thread::sleep(Duration::from_millis(60));
    let value = CFString::from_str(text);
    found.node.set("AXValue", &value);
    if !until(FILLING, || clean(&found.node.text("AXValue")) == clean(text)) {
        if !focused {
            match found.node.place() {
                Some(place) => click(place, "press"),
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
    after()
}

pub fn arrange(how: &str) -> Result<bool, String> {
    let now = front();
    if now.pid == std::process::id() as i32 {
        return Err("Bring the window to move to the front first".into());
    }
    if !super::macos::controls(false) {
        return Err("Orryn needs the permission to control other apps for that".into());
    }
    let room = on_main(|main| {
        let screen = objc2_app_kit::NSScreen::mainScreen(main)?;
        let (whole, free) = (screen.frame(), screen.visibleFrame());
        Some(Place {
            x: free.origin.x,
            y: whole.size.height - free.origin.y - free.size.height,
            wide: free.size.width,
            high: free.size.height,
        })
    })
    .flatten()
    .ok_or("The screen could not be measured")?;
    let window = owned(unsafe { AXUIElementCreateApplication(now.pid) })
        .map(Node)
        .and_then(|app| window(&app))
        .ok_or("There is no window to move")?;
    if how == "minimize" {
        return Ok(window.set("AXMinimized", CFBoolean::new(true)));
    }
    let half = room.wide / 2.0;
    let place = match how {
        "left" => Place { wide: half, ..room },
        "right" => Place { x: room.x + half, wide: half, ..room },
        "center" => Place {
            x: room.x + room.wide * 0.15,
            y: room.y + room.high * 0.1,
            wide: room.wide * 0.7,
            high: room.high * 0.8,
        },
        _ => room,
    };
    let at = CGPoint { x: place.x, y: place.y };
    let size = CGSize { width: place.wide, height: place.high };
    let at = owned(unsafe { AXValueCreate(1, (&raw const at).cast()) });
    let size = owned(unsafe { AXValueCreate(2, (&raw const size).cast()) });
    let (at, size) = at.zip(size).ok_or("The window could not be moved")?;
    Ok(window.set("AXPosition", &at) && window.set("AXSize", &size))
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

fn frame(now: &Front) -> Result<Place, String> {
    owned(unsafe { AXUIElementCreateApplication(now.pid) })
        .map(Node)
        .and_then(|app| window(&app)?.place())
        .filter(|place| place.wide > 0.0 && place.high > 0.0)
        .ok_or_else(|| format!("{} has no open window", now.name))
}

fn hit(root: *mut CFType, at: CGPoint) -> Option<(Node, i32)> {
    let root = owned(root)?;
    let (mut found, mut pid) = (null_mut(), 0);
    let outcome = unsafe {
        AXUIElementCopyElementAtPosition(CFRetained::as_ptr(&root).as_ptr(), at.x as f32, at.y as f32, &mut found)
    };
    let found = Node(owned(found).filter(|_| outcome == 0)?);
    unsafe { AXUIElementGetPid(found.raw(), &mut pid) };
    Some((found, pid))
}

fn floats(node: &Node) -> bool {
    let window = if node.text("AXRole") == "AXWindow" { Some(node.clone()) } else { node.get("AXWindow").map(Node) };
    window.is_none_or(|window| window.text("AXSubrole") != "AXStandardWindow")
}

fn belongs(now: &Front, at: CGPoint) -> Result<CGPoint, String> {
    let own = std::process::id() as i32;
    let covered = match hit(unsafe { AXUIElementCreateSystemWide() }, at) {
        Some((node, pid)) if pid == own && now.pid != own && floats(&node) => {
            hit(unsafe { AXUIElementCreateApplication(now.pid) }, at).is_none()
        }
        Some((_, pid)) => pid != now.pid,
        None => false,
    };
    if covered { Err("Something else covers that place".into()) } else { Ok(at) }
}

fn display_at(place: CGPoint) -> (u32, CGRect) {
    let (mut display, mut found) = (0, 0);
    let outcome = unsafe { CGGetDisplaysWithPoint(place, 1, &mut display, &mut found) };
    if outcome != 0 || found == 0 {
        display = unsafe { CGMainDisplayID() };
    }
    (display, unsafe { CGDisplayBounds(display) })
}

pub fn pointed() -> Option<[f64; 2]> {
    let at = pointer_at();
    Some([at.x, at.y])
}

fn pointer_at() -> CGPoint {
    owned(unsafe { CGEventCreate(null()) })
        .map(|event| unsafe { CGEventGetLocation(CFRetained::as_ptr(&event).as_ptr()) })
        .unwrap_or_default()
}

pub fn aim(id: &str, [x, y, wide, high]: [f64; 4]) -> Result<Value, String> {
    let whole = frame(&ensure(id)?)?;
    let at = whole.at(x, y);
    let (wide, high) = (whole.wide * wide / 1000.0, whole.high * high / 1000.0);
    let middle = CGPoint { x: at.x + wide / 2.0, y: at.y + high / 2.0 };
    let (display, room) = display_at(middle);
    Ok(json!({
        "display": display,
        "area": [at.x - room.origin.x, at.y - room.origin.y, wide, high],
        "room": [room.size.width, room.size.height],
    }))
}

pub fn picture(id: &str, path: &str) -> Result<(), String> {
    let whole = if id.is_empty() {
        let CGRect { origin, size } = display_at(pointer_at()).1;
        Place { x: origin.x, y: origin.y, wide: size.width, high: size.height }
    } else {
        frame(&ensure(id)?)?
    };
    if !unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() } {
        return Err("Orryn may not take pictures of the screen yet. Switch it on in System Settings, Privacy & Security, Screen Recording".into());
    }
    let area = format!("{},{},{},{}", whole.x, whole.y, whole.wide, whole.high);
    let taken = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-R", &area, "-t", "png", path])
        .status()
        .is_ok_and(|status| status.success());
    if taken { Ok(()) } else { Err("The picture could not be taken".into()) }
}

fn into_focus(now: &Front, text: &str) -> Result<(), String> {
    let focused = owned(unsafe { AXUIElementCreateApplication(now.pid) })
        .and_then(|app| Node(app).get("AXFocusedUIElement").map(Node))
        .ok_or("No field is in use. Tap one first")?;
    let facts = focused.facts();
    if facts.secret() || unsafe { IsSecureEventInputEnabled() } {
        return Err("Orryn does not type into password fields".into());
    }
    if pressed(&facts.role) {
        return Err("No field is in use. Tap one first".into());
    }
    write(text);
    Ok(())
}

pub fn act(id: &str, act: &Value) -> Result<Value, String> {
    let now = if id.is_empty() { front() } else { ensure(id)? };
    if now.pid == std::process::id() as i32 {
        return Err("Open an app first".into());
    }
    let word = |key: &str| act[key].as_str().unwrap_or_default();
    let spot = |x: &str, y: &str| {
        let number = |key: &str| act[key].as_f64().unwrap_or(500.0);
        belongs(&now, frame(&now)?.at(number(x), number(y)))
    };
    let opposite = |way: &str| match way {
        "up" => (0.0, 1.0),
        "down" => (0.0, -1.0),
        "left" => (1.0, 0.0),
        _ => (-1.0, 0.0),
    };
    let roll = |(across, down): (f64, f64)| {
        let room = frame(&now)?;
        wheel(spot("x", "y")?, across * room.wide * 0.6, down * room.high * 0.6);
        Ok::<(), String>(())
    };
    match word("op") {
        "look" => return read(true),
        "touch" => click_at(spot("x", "y")?, word("how")),
        "key" => combination(word("key"), act["mods"].as_array().map_or(&[], Vec::as_slice))?,
        "write" => into_focus(&now, word("text"))?,
        "go" if word("to") == "back" => combination("[", &[json!("cmd")])?,
        "scroll" => {
            let (across, down) = opposite(word("way"));
            roll((-across, -down))?;
        }
        "swipe" => roll(opposite(word("way")))?,
        "drag" => match act["into"]["id"].as_str() {
            Some(into) => {
                let share = |key: &str| act[key].as_f64().unwrap_or(500.0);
                carry(spot("x", "y")?, into, share("to_x"), share("to_y"))?;
            }
            None => drag(spot("x", "y")?, spot("to_x", "to_y")?),
        },
        "zoom" => combination(if act["closer"] == true { "=" } else { "-" }, &[json!("cmd")])?,
        _ => return Err("That step is not supported here".into()),
    }
    after()
}

pub fn press(id: &str, name: &str) -> Result<Value, String> {
    let now = ensure(id)?;
    match name {
        "enter" => key(36, 0),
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
    after()
}
