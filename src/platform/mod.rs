#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_controls;
#[cfg(target_os = "macos")]
mod macos_scans;
#[cfg(target_os = "macos")]
mod macos_screen;
#[cfg(target_os = "macos")]
#[path = "macos_vault.rs"]
pub mod vault;
#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
pub mod jobs;
#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
pub mod lock;
#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
pub mod shell;
pub mod scans;
pub mod voice;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_controls;
#[cfg(target_os = "windows")]
mod windows_scans;
#[cfg(target_os = "windows")]
mod windows_screen;
#[cfg(unix)]
mod weight;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
fn raw_call(method: &str, _args: &str) -> Result<String, String> {
    Err(format!("{method} is not available on this device"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
use desktop::call as raw_call;
#[cfg(target_os = "windows")]
pub use windows::{list_version, without_console};
#[cfg(target_os = "macos")]
pub use macos::notch;
#[cfg(target_os = "macos")]
pub use macos_screen::pointed;
#[cfg(target_os = "windows")]
pub use windows_screen::pointed;

#[cfg(not(target_os = "macos"))]
pub fn notch(_wide: f32, _high: f32) -> f32 {
    0.0
}

#[cfg(not(target_os = "windows"))]
pub fn without_console(command: &mut std::process::Command) -> &mut std::process::Command {
    command
}

#[cfg(target_os = "android")]
use android::call as raw_call;

fn incoming() -> Result<std::path::PathBuf, String> {
    let folder = crate::paths::data_dir().join("incoming-photos");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

pub fn to_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |_| "This kind of picture can't be opened here. Save it as JPEG or PNG and attach that".to_string();
    let folder = incoming()?;
    let name = uuid::Uuid::new_v4().simple().to_string();
    let (from, to) = (folder.join(format!("{name}.heic")), folder.join(format!("{name}.jpg")));
    let made = std::fs::write(&from, bytes)
        .map_err(|e| e.to_string())
        .and_then(|()| call::<bool>("photoToJpeg", json!({ "from": from, "to": to })).map_err(failed))
        .and_then(|_| std::fs::read(&to).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&from);
    let _ = std::fs::remove_file(&to);
    made
}

fn call<T: DeserializeOwned>(method: &str, args: Value) -> Result<T, String> {
    #[derive(Deserialize)]
    struct Reply {
        ok: Option<Value>,
        err: Option<String>,
    }
    #[cfg(test)]
    if let Some(reply) = crate::regression::stage::reply(method, &args) {
        return serde_json::from_value(reply?).map_err(|e| format!("{method}: {e}"));
    }
    let reply = raw_call(method, &args.to_string())?;
    let reply: Reply = serde_json::from_str(&reply).map_err(|e| format!("{method}: {e}"))?;
    if let Some(err) = reply.err {
        return Err(err);
    }
    serde_json::from_value(reply.ok.unwrap_or(Value::Null)).map_err(|e| format!("{method}: {e}"))
}

pub mod permissions {
    use super::*;

    pub fn check(key: &str) -> bool {
        call("checkPermission", json!({ "key": key })).unwrap_or(false)
    }

    pub fn request(key: &str) -> bool {
        call("requestPermission", json!({ "key": key })).unwrap_or(false)
    }

    pub fn refused(key: &str) -> bool {
        call("permissionRefused", json!({ "key": key })).unwrap_or(false)
    }

    pub fn open_app_settings() -> bool {
        call("openAppSettings", json!({})).unwrap_or(false)
    }
}

pub mod microphone {
    #[cfg(target_os = "android")]
    pub fn keep(on: bool) -> bool {
        super::call("notesKeep", serde_json::json!({ "on": on })).unwrap_or(false)
    }

    #[cfg(not(target_os = "android"))]
    pub fn keep(_: bool) -> bool {
        true
    }
}

#[cfg(target_os = "android")]
pub mod replies {
    use super::*;

    pub fn start() {
        let _ = call::<bool>("replyStart", json!({}));
    }

    pub fn update(view: Value) {
        let _ = call::<bool>("replyUpdate", view);
    }

    pub fn wait(words: &str) {
        let _ = call::<bool>("replyWait", json!({ "words": words }));
    }

    pub fn stop(title: &str, note: &str, body: &str) {
        let _ = call::<bool>(
            "replyStop",
            json!({ "title": title, "note": note, "body": body }),
        );
    }
}

#[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
pub mod designs {
    use super::*;
    use crate::notify::Design;

    pub fn post(id: &str, design: &Design) -> bool {
        let mut args = json!(design);
        args["id"] = id.into();
        call("notifyDesign", args).unwrap_or(false)
    }
}

#[cfg(target_os = "android")]
pub mod assist {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
    pub struct Standing {
        pub chosen: bool,
        pub listening: bool,
        pub tile: bool,
    }

    pub fn seen() -> Option<(String, String, String)> {
        call::<Option<(String, String, String)>>("assistSeen", json!({})).ok().flatten()
    }

    pub fn show(look: Value) {
        let _ = call::<bool>("assistShow", look);
    }

    pub fn hide() {
        let _ = call::<bool>("assistHide", json!({}));
    }

    pub fn open_app(chat: &str, talk: bool) {
        let _ = call::<bool>("assistApp", json!({ "chat": chat, "talk": talk }));
    }

    pub fn standing() -> Standing {
        call("assistStanding", json!({})).unwrap_or_default()
    }

    pub fn choose() -> bool {
        call("assistChoose", json!({})).unwrap_or(false)
    }

    pub fn tile() -> bool {
        call("assistTile", json!({})).unwrap_or(false)
    }

    pub fn listen(on: bool) -> bool {
        call("assistListen", json!({ "on": on })).unwrap_or(false)
    }

    pub fn dictated(id: u64, kind: &str, text: &str) {
        let _ = call::<bool>("dictated", json!({ "id": id, "kind": kind, "text": text }));
    }
}

pub mod screens {
    use std::sync::Arc;

    use serde::Serialize;

    use super::*;
    use crate::screen::{App, Screen, show::Place};

    #[derive(Serialize)]
    #[serde(tag = "op", rename_all = "lowercase")]
    pub enum Act<'a> {
        Look,
        Touch { x: u16, y: u16, how: &'a str },
        Key { mods: Vec<&'a str>, key: &'a str },
        Write { text: &'a str },
        Go { to: &'a str },
        Scroll { x: u16, y: u16, way: &'a str },
        Swipe { x: u16, y: u16, way: &'a str },
        Drag {
            x: u16,
            y: u16,
            to_x: u16,
            to_y: u16,
            #[serde(skip_serializing_if = "Option::is_none")]
            into: Option<&'a App>,
        },
        Zoom { x: u16, y: u16, closer: bool },
    }

    pub fn act(id: &str, act: &Act) -> Result<Screen, String> {
        call("screenAct", json!({ "id": id, "act": act }))
    }

    pub fn peek(app: &App, back: &str) -> Result<Screen, String> {
        call("screenPeek", json!({ "id": app.id, "name": app.name, "back": back }))
    }

    pub fn aim(id: &str, place: [i32; 4]) -> Result<Place, String> {
        call("screenAim", json!({ "id": id, "place": place }))
    }

    pub fn watch(on: bool) {
        if cfg!(not(target_os = "android")) {
            let _ = call::<bool>("screenWatch", json!({ "on": on }));
        }
    }

    pub fn busy() -> bool {
        call("screenBusy", json!({})).unwrap_or(false)
    }

    fn passing<R>(act: impl FnOnce(&std::path::Path) -> Result<R, String>) -> Result<R, String> {
        let path = incoming()?.join(format!("{}.png", uuid::Uuid::new_v4().simple()));
        let done = act(&path);
        let _ = std::fs::remove_file(&path);
        done
    }

    pub fn taken(id: &str) -> Result<Vec<u8>, String> {
        passing(|path| {
            call::<bool>("screenPicture", json!({ "id": id, "path": path }))?;
            std::fs::read(path).map_err(|e| e.to_string())
        })
    }

    pub fn picture(id: &str) -> Result<Arc<[u8]>, String> {
        taken(id).and_then(|bytes| crate::photo::prepare(&bytes))
    }

    #[derive(Debug, Clone, Deserialize)]
    pub struct Kept {
        pub link: String,
        pub place: String,
    }

    pub fn keep(bytes: &[u8], name: &str) -> Result<Kept, String> {
        passing(|path| {
            std::fs::write(path, bytes).map_err(|e| e.to_string())?;
            call("screenKeep", json!({ "from": path, "name": name }))
        })
    }

    pub fn hand(app: &App, kept: &Kept) -> Result<Screen, String> {
        call("screenHand", json!({ "id": app.id, "name": app.name, "link": kept.link }))
    }

    pub fn find(app: &str) -> Result<App, String> {
        call("screenFind", json!({ "app": app }))
    }

    pub fn open(app: &App, link: &str) -> Result<Screen, String> {
        call("screenOpen", json!({ "id": app.id, "name": app.name, "link": link }))
    }

    pub fn look() -> Result<Screen, String> {
        call("screenLook", json!({}))
    }

    pub fn tap(id: &str, item: usize, label: &str, how: &str) -> Result<Screen, String> {
        call(
            "screenTap",
            json!({ "id": id, "item": item, "label": label, "how": how }),
        )
    }

    pub fn type_text(id: &str, item: usize, text: &str) -> Result<Screen, String> {
        call(
            "screenType",
            json!({ "id": id, "item": item, "text": text }),
        )
    }

    pub fn press(id: &str, key: &str) -> Result<Screen, String> {
        call("screenPress", json!({ "id": id, "key": key }))
    }
}

pub mod pages {
    use crate::agent::Wake;

    #[cfg(target_os = "android")]
    pub fn open(
        key: &str,
        title: &str,
        document: &str,
        policy: &str,
        online: bool,
        dark: bool,
        wake: Wake,
    ) -> bool {
        super::android::listen(key, wake);
        super::call(
            "openPage",
            super::json!({ "title": title, "html": document, "policy": policy, "online": online, "dark": dark }),
        )
        .unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn ask(number: u64, title: &str, text: &str, accept: &str, lasting: bool) -> bool {
        let args = super::json!({ "number": number, "title": title, "text": text, "accept": accept, "lasting": lasting });
        super::call("askPage", args).unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn close() -> bool {
        super::call("closePage", super::json!({})).unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn answers() -> Vec<(u64, u8)> {
        super::android::answered()
    }

    #[cfg(not(target_os = "android"))]
    pub fn ask(_: u64, _: &str, _: &str, _: &str, _: bool) -> bool {
        false
    }

    #[cfg(not(target_os = "android"))]
    pub fn close() -> bool {
        false
    }

    #[cfg(not(target_os = "android"))]
    pub fn answers() -> Vec<(u64, u8)> {
        Vec::new()
    }

    #[cfg(target_os = "android")]
    pub fn swap(title: &str, document: &str) {
        let _ = super::call::<bool>("swapPage", super::json!({ "title": title, "html": document }));
    }

    #[cfg(not(target_os = "android"))]
    pub fn swap(_: &str, _: &str) {}

    #[cfg(target_os = "android")]
    pub fn reply(script: &str) {
        let _ = super::call::<bool>("replyPage", super::json!({ "script": script }));
    }

    #[cfg(not(target_os = "android"))]
    pub fn reply(_: &str) {}

    #[cfg(target_os = "android")]
    pub fn events() -> Vec<(String, String)> {
        let mut events = super::android::heard();
        events.extend(super::android::said());
        events
    }

    #[cfg(target_os = "android")]
    pub fn preview(key: &str, document: &str, policy: &str, dark: bool, wake: Wake) -> bool {
        super::android::watch(wake);
        super::call(
            "previewPage",
            super::json!({ "key": key, "html": document, "policy": policy, "dark": dark }),
        )
        .unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn previews() -> Vec<(String, Vec<u8>)> {
        super::android::seen()
    }

    #[cfg(not(target_os = "android"))]
    pub fn preview(_: &str, _: &str, _: &str, _: bool, _: Wake) -> bool {
        false
    }

    #[cfg(not(target_os = "android"))]
    pub fn previews() -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }

    #[cfg(not(target_os = "android"))]
    pub fn open(_: &str, _: &str, _: &str, _: &str, _: bool, _: bool, _: Wake) -> bool {
        false
    }

    #[cfg(not(target_os = "android"))]
    pub fn events() -> Vec<(String, String)> {
        Vec::new()
    }
}

pub mod controls {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Set {
        Done,
        Allow,
        Unable,
    }

    pub fn state(name: &str) -> Option<String> {
        call("controlState", json!({ "name": name })).unwrap_or(None)
    }

    pub fn set(name: &str, value: &str) -> Result<Set, String> {
        call("controlSet", json!({ "name": name, "value": value }))
    }

    pub fn page(name: &str) -> bool {
        call("controlPage", json!({ "name": name })).unwrap_or(false)
    }
}

pub mod intents {
    use super::*;

    pub fn open_url(url: &str) -> Result<bool, String> {
        call("openUrl", json!({ "url": url }))
    }

    pub fn share_text(text: &str, subject: Option<&str>) -> Result<(), String> {
        call::<bool>("shareText", json!({ "text": text, "subject": subject })).map(|_| ())
    }

    pub fn media(action: &str) -> bool {
        call("media", json!({ "action": action })).unwrap_or(false)
    }

    pub fn volume(action: &str, level: u8) -> bool {
        call("volume", json!({ "action": action, "level": level })).unwrap_or(false)
    }

    pub fn insert(text: &str) -> bool {
        call("insert", json!({ "text": text })).unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn timer(seconds: u64, name: &str) -> bool {
        call("timer", json!({ "seconds": seconds, "name": name })).unwrap_or(false)
    }

    pub fn open_app(name: &str) -> bool {
        call("openApp", json!({ "name": name })).unwrap_or(false)
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub fn open_outside(url: &str) -> bool {
        call("openOutside", json!({ "url": url })).unwrap_or(false)
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub fn open_file(path: &str) -> bool {
        call("openFile", json!({ "path": path })).unwrap_or(false)
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub fn open_folder(path: &str) -> bool {
        call("openFolder", json!({ "path": path })).unwrap_or(false)
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub fn share_file(path: &str) -> bool {
        call("shareFile", json!({ "path": path })).unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn open_system(screen: &str) -> bool {
        call("openSystem", json!({ "screen": screen })).unwrap_or(false)
    }

    #[cfg(target_os = "android")]
    pub fn text_size(size: f32, narrowest: f32) {
        let _ = call::<bool>("textSize", json!({ "size": size, "narrowest": narrowest }));
    }

    #[cfg(target_os = "android")]
    pub fn system_bars(dark: bool) {
        let _ = call::<bool>("systemBars", json!({ "dark": dark }));
    }

    pub fn open_maps(query: &str) -> Result<bool, String> {
        call("openMaps", json!({ "query": query }))
    }
}

pub mod calendar {
    use super::*;

    #[derive(Debug, Clone, Deserialize)]
    pub struct Calendar {
        pub id: String,
        pub name: String,
        pub is_read_only: bool,
    }

    #[derive(Debug, Clone, Deserialize)]
    pub struct CalendarEvent {
        pub title: String,
        pub description: String,
        pub location: String,
        pub start_ms: i64,
        pub end_ms: i64,
        pub all_day: bool,
    }

    pub fn calendars() -> Result<Vec<Calendar>, String> {
        call("calendars", json!({}))
    }

    pub fn events(start_ms: i64, end_ms: i64) -> Result<Vec<CalendarEvent>, String> {
        call("events", json!({ "start_ms": start_ms, "end_ms": end_ms }))
    }

    pub fn create_event(calendar_id: &str, event: &CalendarEvent) -> Result<(), String> {
        let args = json!({
            "calendar_id": calendar_id,
            "title": event.title,
            "description": event.description,
            "location": event.location,
            "start_ms": event.start_ms,
            "end_ms": event.end_ms,
        });
        call::<bool>("createEvent", args).map(|_| ())
    }
}

pub mod contacts {
    use super::*;

    #[derive(Debug, Clone, Deserialize)]
    pub struct PhoneNumber {
        pub number: String,
        pub label: String,
    }

    #[derive(Debug, Clone, Deserialize)]
    pub struct Contact {
        pub display_name: String,
        pub phones: Vec<PhoneNumber>,
        pub emails: Vec<String>,
    }

    pub fn search(query: &str) -> Result<Vec<Contact>, String> {
        call("contacts", json!({ "query": query }))
    }
}

pub mod location {
    use super::*;

    #[derive(Debug, Clone, Deserialize)]
    pub struct Position {
        pub latitude: f64,
        pub longitude: f64,
        pub altitude: f64,
        pub accuracy: f64,
    }

    pub fn services_enabled() -> bool {
        call("locationEnabled", json!({})).unwrap_or(false)
    }

    pub fn current_position() -> Result<Position, String> {
        call("location", json!({}))
    }
}

pub mod status {
    use super::*;

    #[derive(Debug, Clone, Deserialize)]
    pub struct Battery {
        pub level: i32,
        pub state: String,
        pub saver: bool,
    }

    pub fn battery() -> Option<Battery> {
        call("battery", json!({})).ok()
    }

    pub fn heat() -> u8 {
        call("heat", json!({})).unwrap_or(0)
    }

    pub fn connectivity() -> String {
        call("connectivity", json!({})).unwrap_or_else(|_| "Unknown".into())
    }

    #[derive(Debug, Clone, Deserialize)]
    pub struct DeviceInfo {
        pub manufacturer: String,
        pub model: String,
    }

    pub fn device_info() -> Option<DeviceInfo> {
        call("deviceInfo", json!({})).ok()
    }

    pub fn files_dir() -> Option<String> {
        call("filesDir", json!({})).ok()
    }

    pub fn clipboard_text() -> Result<Option<String>, String> {
        call("clipboardText", json!({}))
    }

    pub fn report(method: &str) -> Result<String, String> {
        call(method, json!({}))
    }

    pub fn photos(limit: i32) -> Result<String, String> {
        call("listPhotos", json!({ "limit": limit }))
    }
}

#[cfg(target_os = "android")]
pub fn web(method: &str, args: Value) -> Result<String, String> {
    call(method, args)
}

pub mod keystore {
    use super::*;

    pub fn wrap(key_hex: &str) -> Result<String, String> {
        call("keystoreWrap", json!({ "value": key_hex }))
    }

    pub fn unwrap(wrapped_hex: &str) -> Result<String, String> {
        call("keystoreUnwrap", json!({ "value": wrapped_hex }))
    }
}

#[cfg(target_os = "android")]
pub mod notices {
    use super::*;

    pub fn post(args: Value) {
        let _ = call::<bool>("notify", args);
    }

    pub fn cancel(id: &str) {
        let _ = call::<bool>("notifyCancel", json!({ "id": id }));
    }
}

#[cfg(target_os = "android")]
pub mod updates {
    use super::*;

    pub fn offered() -> bool {
        call("updateOffered", json!({})).unwrap_or(false)
    }

    pub fn allowed(alone: bool) -> bool {
        call("updateAllowed", json!({ "alone": alone })).unwrap_or(false)
    }

    pub fn install(path: &str) -> Result<(), String> {
        call::<bool>("updateInstall", json!({ "path": path })).map(|_| ())
    }

    pub fn later(path: &str) -> bool {
        call("updateLater", json!({ "path": path })).unwrap_or(false)
    }

    pub fn free() -> bool {
        call("updateFree", json!({})).unwrap_or(false)
    }

    pub fn watch(on: bool, alone: bool) {
        let _ = call::<bool>("updateWatch", json!({ "on": on, "alone": alone }));
    }

    pub fn show(args: Value) {
        let _ = call::<bool>("updateShow", args);
    }

    pub fn hide() {
        let _ = call::<bool>("updateHide", json!({}));
    }
}

#[cfg(target_os = "android")]
pub mod dates {
    use super::*;

    pub fn watch(on: bool) {
        let _ = call::<bool>("datesWatch", json!({ "on": on }));
    }
}

#[cfg(target_os = "android")]
pub fn wake_for_routines(at: i64) -> Result<(), String> {
    call::<bool>("routinesWake", json!({ "at": at })).map(drop)
}

#[cfg(not(target_os = "android"))]
pub mod updates {
    pub fn offered() -> bool {
        false
    }
}

#[cfg(target_os = "macos")]
pub use macos::to_front;

#[cfg(target_os = "windows")]
pub use windows::remove_notice;

#[cfg(not(any(target_os = "android", target_os = "macos")))]
pub use rune_notify::bring_to_front as to_front;
