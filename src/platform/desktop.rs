#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};

#[cfg(target_os = "macos")]
use super::macos as system;
#[cfg(target_os = "macos")]
use super::macos_controls as controls;
#[cfg(target_os = "macos")]
use super::macos_screen as screen;
#[cfg(target_os = "windows")]
use super::windows as system;
#[cfg(target_os = "windows")]
use super::windows_controls as controls;
#[cfg(target_os = "windows")]
use super::windows_screen as screen;

const ANSWER: Duration = Duration::from_secs(120);
const FIRST: Duration = Duration::from_millis(60);
const PAUSE: Duration = Duration::from_millis(130);
const PATIENCE: Duration = Duration::from_millis(900);
const SETTLING: Duration = Duration::from_secs(3);
const REST: Duration = Duration::from_millis(900);
const SLACK: Duration = Duration::from_millis(120);
const TWICE: Duration = Duration::from_secs(1);
const GLANCE: Duration = Duration::from_millis(30);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unasked,
    Allowed,
    Refused,
}

fn asked_files() -> std::path::PathBuf {
    crate::paths::data_dir().join("files-asked")
}

fn files() -> Status {
    if cfg!(any(target_os = "windows", test)) {
        Status::Allowed
    } else if !asked_files().exists() {
        Status::Unasked
    } else if crate::files::blocked().is_empty() {
        Status::Allowed
    } else {
        Status::Refused
    }
}

fn notices(ask: bool) -> Status {
    let (tell, answer) = channel();
    let done = move |now: rune_notify::Permission| {
        let _ = tell.send(now);
    };
    let wait = if ask {
        rune_notify::request_permission(done);
        ANSWER
    } else {
        rune_notify::permission(done);
        Duration::from_secs(3)
    };
    match answer.recv_timeout(wait) {
        Ok(now) if now.is_allowed() => Status::Allowed,
        Ok(rune_notify::Permission::Denied) => Status::Refused,
        _ => Status::Unasked,
    }
}

pub fn status(key: &str) -> Status {
    match key {
        "files" => files(),
        "notifications" => notices(false),
        #[cfg(target_os = "windows")]
        "microphone" => Status::Allowed,
        _ => system::status(key),
    }
}

pub fn ask(key: &str) -> bool {
    match key {
        "files" => {
            let _ = std::fs::write(asked_files(), b"1");
            files() == Status::Allowed
        }
        "notifications" => notices(true) == Status::Allowed,
        _ => system::ask(key),
    }
}

fn keep(from: &str, name: &str) -> Result<Value, String> {
    let pictures = dirs::picture_dir().ok_or("There is no pictures folder")?;
    let folder = pictures.join("Screenshots");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(name);
    std::fs::copy(from, &path).map_err(|e| e.to_string())?;
    let home = dirs::home_dir();
    let place = home.as_deref().and_then(|home| path.strip_prefix(home).ok()).unwrap_or(&path);
    Ok(json!({ "link": path, "place": place }))
}

#[cfg(target_os = "macos")]
pub fn capture(program: &str, args: &[&str]) -> Result<String, String> {
    Command::new(program)
        .args(args)
        .env("LC_CTYPE", "UTF-8")
        .stdin(Stdio::null())
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
fn photos(limit: usize) -> String {
    let mut found = Vec::new();
    let mut folders: Vec<_> = dirs::picture_dir().into_iter().collect();
    let started = std::time::Instant::now();
    while let Some(folder) = folders.pop() {
        if started.elapsed() > Duration::from_secs(5) {
            break;
        }
        for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (Ok(kind), Ok(meta)) = (item.file_type(), item.metadata()) else {
                continue;
            };
            let name = item.file_name().to_string_lossy().into_owned();
            let picture = name.rsplit_once('.').is_some_and(|(_, end)| {
                ["jpg", "jpeg", "png", "heic", "webp", "gif", "bmp"]
                    .contains(&end.to_lowercase().as_str())
            });
            if kind.is_dir() {
                folders.push(item.path());
            } else if picture {
                let changed = meta
                    .modified()
                    .ok()
                    .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |at| at.as_secs());
                found.push((changed, name, meta.len()));
            }
        }
    }
    found.sort_unstable_by(|a, b| b.cmp(a));
    let mut out = format!("TOTAL|{}", found.len());
    for (changed, name, size) in found.into_iter().take(limit) {
        out.push_str(&format!("\n{}|{size}|{changed}|", name.replace('|', " ")));
    }
    out
}

static MARK: AtomicU64 = AtomicU64::new(0);
static WATCHED: AtomicUsize = AtomicUsize::new(0);
static MOVED: Mutex<Option<Instant>> = Mutex::new(None);
static ESCAPED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn moved(escape: bool) {
    let now = Some(Instant::now());
    *MOVED.lock() = now;
    if escape {
        *ESCAPED.lock() = now;
    }
}

fn busy() -> bool {
    let idle = screen::idle();
    idle < REST && MOVED.lock().is_none_or(|own| idle + SLACK < own.elapsed())
}

fn watch(on: bool) {
    if !on {
        WATCHED.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    if WATCHED.fetch_add(1, Ordering::SeqCst) > 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("orryn-watch".into()).spawn(|| {
        let (mut held, mut last) = (true, None::<Instant>);
        while WATCHED.load(Ordering::SeqCst) > 0 {
            let down = screen::escape_down();
            let own = ESCAPED.lock().is_some_and(|at| at.elapsed() < SLACK);
            if down && !held && !own {
                if last.is_some_and(|at| at.elapsed() < TWICE) {
                    crate::background::stop_all();
                    crate::screen::show::stop();
                }
                last = Some(Instant::now());
            }
            held = down;
            std::thread::sleep(GLANCE);
        }
    });
}

pub fn marked(screen: Value) -> Value {
    let mut hash = DefaultHasher::new();
    screen.to_string().hash(&mut hash);
    MARK.store(hash.finish(), Ordering::Relaxed);
    screen
}

pub fn settled(read: impl Fn() -> Result<Value, String>) -> Result<Value, String> {
    changed_from(MARK.load(Ordering::Relaxed), read)
}

pub fn arrived(read: impl Fn(bool) -> Result<Value, String>) -> Result<Value, String> {
    let before = MARK.load(Ordering::Relaxed);
    read(true)?;
    changed_from(before, || read(false))
}

fn changed_from(before: u64, read: impl Fn() -> Result<Value, String>) -> Result<Value, String> {
    let began = Instant::now();
    let mut last = None;
    let mut pause = FIRST;
    loop {
        std::thread::sleep(pause);
        let screen = read()?;
        let mark = MARK.load(Ordering::Relaxed);
        pause = if mark == before { FIRST } else { PAUSE };
        let quiet = last == Some(mark) && (mark != before || began.elapsed() > PATIENCE);
        if quiet || began.elapsed() > SETTLING {
            return Ok(screen);
        }
        last = Some(mark);
    }
}

pub fn until(most: Duration, mut ready: impl FnMut() -> bool) -> bool {
    let began = Instant::now();
    loop {
        if ready() {
            return true;
        }
        if began.elapsed() >= most {
            return false;
        }
        std::thread::sleep(GLANCE);
    }
}

fn connected() -> bool {
    std::net::UdpSocket::bind("0.0.0.0:0").is_ok_and(|s| s.connect("1.1.1.1:53").is_ok())
}

pub fn call(method: &str, args: &str) -> Result<String, String> {
    let args: Value = serde_json::from_str(args).map_err(|e| e.to_string())?;
    let text = |key: &str| args[key].as_str().unwrap_or_default();
    let number = |key: &str| args[key].as_u64().unwrap_or_default() as usize;
    let limit = args["limit"].as_u64().unwrap_or(8) as usize;
    let value = match method {
        "checkPermission" => json!(status(text("key")) == Status::Allowed),
        "requestPermission" => {
            json!(status(text("key")) == Status::Allowed || ask(text("key")))
        }
        "permissionRefused" => json!(status(text("key")) == Status::Refused),
        "locationEnabled" => json!(system::location_enabled()),
        "location" => system::location()?,
        "bluetoothInfo" => json!(system::bluetooth()?),
        "battery" => system::battery().ok_or("This computer has no battery")?,
        "heat" => json!(system::heat()),
        "connectivity" => json!(if connected() { "Connected" } else { "Offline" }),
        "clipboardText" => json!(system::clipboard()?),
        "notifyDesign" => {
            let design: crate::notify::Design =
                serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
            json!(rune_notify::available() && system::notify(text("id"), &design))
        }
        "screenFind" => screen::find(text("app"))?,
        "screenOpen" => screen::open(text("id"), text("name"), text("link"))?,
        "screenLook" => screen::look()?,
        "screenPeek" => screen::peek(text("id"), text("name"), text("back"))?,
        "screenTap" => screen::tap(text("id"), number("item"), text("label"), text("how"))?,
        "screenType" => screen::type_text(text("id"), number("item"), text("text"))?,
        "screenPress" => screen::press(text("id"), text("key"))?,
        "screenAct" => screen::act(text("id"), &args["act"])?,
        "screenPicture" => {
            screen::picture(text("id"), text("path"))?;
            json!(true)
        }
        "screenKeep" => keep(text("from"), text("name"))?,
        "screenHand" => {
            system::copy_picture(text("link"))?;
            screen::open(text("id"), text("name"), "")?
        }
        "screenAim" => {
            let part = |at: usize| args["place"][at].as_f64().unwrap_or_default();
            screen::aim(text("id"), [part(0), part(1), part(2), part(3)])?
        }
        "screenWatch" => {
            watch(args["on"] == true);
            json!(true)
        }
        "screenBusy" => json!(busy()),
        "insert" => json!(screen::insert(text("text"))),
        "openApp" => json!(system::open_app(text("name"))),
        "media" => json!(system::media(text("action"))),
        "volume" => json!(system::volume(text("action"), number("level"))),
        "controlState" => json!(controls::state(text("name"))),
        "controlSet" => json!(controls::set(text("name"), text("value"))?),
        "controlPage" => json!(controls::page(text("name"))),
        #[cfg(target_os = "macos")]
        "listPhotos" => json!(system::photos(limit)),
        #[cfg(target_os = "windows")]
        "listPhotos" => json!(photos(limit)),
        #[cfg(target_os = "macos")]
        "photoToJpeg" => {
            system::photo_to_jpeg(text("from"), text("to"))?;
            json!(true)
        }
        #[cfg(target_os = "macos")]
        "contacts" => system::contacts(text("query"))?,
        #[cfg(target_os = "macos")]
        "calendars" => system::calendars(),
        #[cfg(target_os = "macos")]
        "events" => system::events(
            args["start_ms"].as_i64().unwrap_or_default(),
            args["end_ms"].as_i64().unwrap_or_default(),
        ),
        #[cfg(target_os = "macos")]
        "createEvent" => {
            system::create_event(&args)?;
            json!(true)
        }
        _ => return Err("That is not available on this computer".into()),
    };
    Ok(json!({ "ok": value }).to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_new_screen_is_read_as_soon_as_it_stops_changing() {
        let shows = |frames: &'static [&'static str]| {
            let at = Cell::new(0);
            marked(json!(frames[0]));
            let began = Instant::now();
            let last = settled(|| {
                at.set((at.get() + 1).min(frames.len() - 1));
                Ok(marked(json!(frames[at.get()])))
            });
            (last.unwrap(), began.elapsed())
        };
        let (screen, took) = shows(&["list", "note"]);
        assert_eq!(screen, "note");
        assert!(took < PATIENCE / 2, "{took:?}");
        let (screen, _) = shows(&["list", "loading", "half", "note"]);
        assert_eq!(screen, "note");
        let (screen, took) = shows(&["list", "list"]);
        assert_eq!(screen, "list");
        assert!(took >= PATIENCE, "{took:?}");
        let opened = arrived(|patient| Ok(marked(json!(if patient { "opened" } else { "ready" }))));
        assert_eq!(opened.unwrap(), "ready");
    }
}
