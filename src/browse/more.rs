use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::PathBuf;

use super::{PHONE, SCRIPT, SETTLE, VIEW, act, hand, host, look, marks, script, settle, state, tabs};
use crate::screen::Screen;

const MOST_WAIT: u64 = 20;
const MOST_FILE: u64 = 1_000_000;
const MOST_TEXT: usize = if PHONE { 3_000 } else { 8_000 };

pub const ACTIONS: &[&str] = &[
    "wait",
    "extract",
    "select",
    "check",
    "hover",
    "drag",
    "tab_open",
    "tab_switch",
    "tab_close",
    "tab_list",
    "run_script",
    "console",
    "network",
    "upload",
    "wait_idle",
    "wait_url",
    "storage",
    "screenshot",
    "download",
    "answer",
];

pub struct Request<'a> {
    pub action: &'a str,
    pub item: usize,
    pub to: usize,
    pub text: &'a str,
    pub selector: &'a str,
    pub seconds: u64,
}

pub fn reads_only(action: &str) -> bool {
    matches!(
        action,
        "wait"
            | "extract"
            | "console"
            | "network"
            | "tab_list"
            | "wait_idle"
            | "wait_url"
            | "storage"
            | "screenshot"
    )
}

pub fn asks_first(action: &str) -> bool {
    matches!(action, "run_script" | "upload" | "download" | "answer")
}

struct Download {
    until: Option<Instant>,
    done: Vec<(String, bool)>,
}

static DOWNLOAD: Mutex<Download> = Mutex::new(Download {
    until: None,
    done: Vec::new(),
});
static SHOT: Mutex<Option<crate::genui::Picture>> = Mutex::new(None);

pub fn take_shot() -> Option<crate::genui::Picture> {
    SHOT.lock().take()
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn folder() -> Option<PathBuf> {
    dirs::download_dir().map(|dir| dir.join("Orryn"))
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn downloading(url: &str, path: &mut PathBuf) -> bool {
    {
        let mut state = DOWNLOAD.lock();
        if state.until.is_none_or(|until| Instant::now() > until) {
            if path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("pdf")) {
                *host::PAPER.lock() = Some(url.to_string());
            }
            return false;
        }
        state.until = None;
    }
    let Some(folder) = folder() else {
        return false;
    };
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.replace(['/', '\\', ':'], "_"))
        .filter(|name| !name.trim_matches('.').is_empty())
        .unwrap_or_else(|| "download".into());
    if std::fs::create_dir_all(&folder).is_err() {
        return false;
    }
    let mut target = folder.join(&name);
    let mut number = 1;
    while target.exists() && number < 100 {
        let (stem, end) = name.rsplit_once('.').unwrap_or((&name, ""));
        let dot = if end.is_empty() { "" } else { "." };
        target = folder.join(format!("{stem} ({number}){dot}{end}"));
        number += 1;
    }
    *path = target;
    true
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn downloaded(path: Option<PathBuf>, ok: bool) {
    DOWNLOAD.lock().done.push((
        path.map(|path| path.display().to_string())
            .unwrap_or_default(),
        ok,
    ));
    super::wake();
}

fn said(value: &Value) -> String {
    value["text"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(MOST_TEXT)
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let block = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(TABLE[(block >> (18 - 6 * at) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn mime(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

fn wait(request: &Request) -> Result<(Screen, String), String> {
    if request.text.trim().is_empty() && request.selector.trim().is_empty() {
        return Err("Say which text or selector to wait for".into());
    }
    let most = Duration::from_secs(request.seconds.clamp(1, MOST_WAIT));
    let started = Instant::now();
    loop {
        let value = script(&json!({
            "op": "exists",
            "text": request.text,
            "selector": request.selector,
        }))?;
        if value["found"].as_bool() == Some(true) {
            return Ok((look()?, "It is on the page now.".into()));
        }
        if started.elapsed() >= most {
            return Err(format!(
                "It did not appear within {} seconds",
                most.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn run_script(request: &Request) -> Result<(Screen, String), String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    let code = request.text.trim();
    if code.is_empty() || code.len() > 4_000 {
        return Err("Give a short piece of JavaScript".into());
    }
    let wrapped = format!(
        "(function(){{try{{var r=(function(){{{code}\n}})();return JSON.stringify({{text:r===undefined?'undefined':typeof r==='string'?r:JSON.stringify(r)}})}}catch(e){{return JSON.stringify({{error:String(e&&e.message||e)}})}}}})()"
    );
    let reply = host::run(&wrapped, SCRIPT)?;
    let mut value: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
    if let Some(inner) = value.as_str() {
        value = serde_json::from_str(inner).unwrap_or(Value::Null);
    }
    if let Some(error) = value["error"].as_str() {
        return Err(format!("The script failed: {error}"));
    }
    settle(false, SETTLE);
    Ok((look()?, format!("Script result:\n{}", said(&value))))
}

fn upload(request: &Request) -> Result<(Screen, String), String> {
    let path = std::path::Path::new(request.text.trim());
    let meta = std::fs::metadata(path).map_err(|_| "That file could not be read".to_string())?;
    if !meta.is_file() || meta.len() > MOST_FILE {
        return Err("Only a file up to 1 MB can be uploaded".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "That file could not be read".to_string())?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file")
        .to_string();
    let mark = marks::find(request.item)?;
    let file = json!({
        "op": "upload",
        "item": mark.id,
        "name": name,
        "mime": mime(&name),
        "data": base64(&bytes),
    });
    let screen = act("Attaching a file", SETTLE, || super::ask(mark.part, &file).map(|_| ()))?;
    Ok((
        screen,
        format!("Attached {name}. It is not sent until the form is."),
    ))
}

fn wait_idle(request: &Request) -> Result<(Screen, String), String> {
    let most = Duration::from_secs(request.seconds.clamp(1, MOST_WAIT));
    let started = Instant::now();
    loop {
        let value = script(&json!({ "op": "idle" }))?;
        if value["idle"].as_bool() == Some(true) {
            return Ok((look()?, "The page has stopped loading.".into()));
        }
        if started.elapsed() >= most {
            return Ok((
                look()?,
                format!(
                    "The page was still loading after {} seconds.",
                    most.as_secs()
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn wait_url(request: &Request) -> Result<(Screen, String), String> {
    let want = request.text.trim();
    if want.is_empty() {
        return Err("Say which part of the address to wait for".into());
    }
    let most = Duration::from_secs(request.seconds.clamp(1, MOST_WAIT));
    let started = Instant::now();
    loop {
        if state()?.url.contains(want) {
            return Ok((look()?, "The address matches now.".into()));
        }
        if started.elapsed() >= most {
            return Err(format!(
                "The address did not change to include that within {} seconds",
                most.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn screenshot() -> Result<(Screen, String), String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    let bytes = host::shot()?;
    let view = VIEW.lock().clone();
    *SHOT.lock() = Some(crate::genui::Picture {
        id: uuid::Uuid::new_v4().to_string(),
        title: if view.title.is_empty() {
            "Screenshot".into()
        } else {
            view.title
        },
        page_url: view.url,
        bytes: bytes.into(),
    });
    Ok((
        look()?,
        String::new(),
    ))
}

fn download(request: &Request) -> Result<(Screen, String), String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    if PHONE {
        host::download("arm")?;
    } else {
        let mut state = DOWNLOAD.lock();
        state.done.clear();
        state.until = Some(Instant::now() + Duration::from_secs(60));
    }
    let mark = marks::find(request.item)?;
    let screen = act("Downloading", SETTLE, || hand::press(&mark))?;
    let started = Instant::now();
    let result = loop {
        if PHONE {
            let reply = host::download("poll")?;
            let value: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
            match value["state"].as_str() {
                Some("done") => {
                    break Ok(value["path"].as_str().unwrap_or_default().to_string());
                }
                Some("failed") => break Err("The download failed".to_string()),
                _ => {}
            }
        } else if let Some((path, ok)) = DOWNLOAD.lock().done.pop() {
            break if ok {
                Ok(path)
            } else {
                Err("The download failed".to_string())
            };
        }
        if started.elapsed() > Duration::from_secs(45) {
            break Err("No download started. That item may not be a file".to_string());
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    DOWNLOAD.lock().until = None;
    let path = result?;
    Ok((
        screen,
        format!("Saved the file to {path}. It is not opened or run."),
    ))
}

fn used(request: &Request) -> Result<Screen, String> {
    let mark = marks::find(request.item)?;
    match request.action {
        "select" => act("Choosing", SETTLE, || hand::write(&mark, request.text)),
        "check" => {
            let on = !request.text.eq_ignore_ascii_case("off");
            let tick = json!({ "op": "check", "item": mark.id, "on": on });
            act("Ticking", SETTLE, || super::ask(mark.part, &tick).map(|_| ()))
        }
        "hover" => act("Hovering", SETTLE, || hand::hover(&mark)),
        _ => super::drag(request.item, request.to),
    }
}

pub fn run(request: &Request) -> Result<(Screen, String), String> {
    match request.action {
        "wait_idle" => wait_idle(request),
        "wait_url" => wait_url(request),
        "screenshot" => screenshot(),
        "download" => download(request),
        "storage" => {
            let value = script(&json!({ "op": "storage" }))?;
            Ok((look()?, said(&value)))
        }
        "wait" => wait(request),
        "extract" => {
            let value = script(&json!({
                "op": "extract",
                "kind": request.text,
                "selector": request.selector,
                "chars": MOST_TEXT,
            }))?;
            let text = said(&value);
            if text.is_empty() {
                return Err("Nothing on the page matches that".into());
            }
            Ok((look()?, text))
        }
        "console" | "network" => {
            let value = script(&json!({ "op": request.action }))?;
            let text = said(&value);
            let text = if text.is_empty() {
                "Nothing was recorded since the page was read".into()
            } else {
                text
            };
            Ok((look()?, text))
        }
        "select" | "check" | "hover" | "drag" => used(request).map(|screen| (screen, String::new())),
        "answer" => act("Answering the page", SETTLE, || hand::answer(request.text)).map(|screen| (screen, String::new())),
        "tab_open" | "tab_switch" | "tab_close" | "tab_list" => tabs::run(request),
        "run_script" => run_script(request),
        "upload" => upload(request),
        other => Err(format!("Unknown action {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{base64, mime, reads_only};

    #[test]
    fn files_are_encoded_for_the_page() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(mime("a.PNG"), "image/png");
        assert!(reads_only("extract") && !reads_only("run_script"));
    }
}
