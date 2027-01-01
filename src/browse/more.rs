use std::io::Read as _;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::path::PathBuf;

use super::{PHONE, SCRIPT, SETTLE, VIEW, act, hand, host, look, marks, script, settle, state, tabs};
use crate::agent::Stop;
use crate::screen::Screen;

const PIECE: u64 = 384 * 1024;
const STOPPED: &str = "Stopped while waiting";
const PART: usize = if PHONE { 3_000 } else { 8_000 };

pub const ACTIONS: &[&str] = &[
    "section",
    "fill",
    "search",
    "collect",
    "page_tool",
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
    pub fields: &'a [(String, String)],
    pub stop: &'a Stop,
}

impl Request<'_> {
    fn patience(&self) -> Duration {
        Duration::from_secs(self.seconds.max(1))
    }
}

pub fn reads_only(action: &str) -> bool {
    matches!(
        action,
        "wait"
            | "section"
            | "collect"
            | "extract"
            | "console"
            | "network"
            | "tab_list"
            | "wait_url"
            | "storage"
            | "screenshot"
    )
}

pub fn uses_item(action: &str) -> bool {
    matches!(action, "fill" | "select" | "check" | "hover" | "drag" | "upload" | "download")
}

pub fn asks_first(action: &str) -> bool {
    matches!(action, "run_script" | "upload" | "download" | "answer" | "page_tool")
}

struct Download {
    until: Option<Instant>,
    done: Vec<(String, bool)>,
}

static DOWNLOAD: Mutex<Download> = Mutex::new(Download {
    until: None,
    done: Vec::new(),
});
static CAME: Mutex<Option<String>> = Mutex::new(None);
static SHOT: Mutex<Option<crate::genui::Picture>> = Mutex::new(None);

pub fn file_came() -> bool {
    CAME.lock().is_some()
}

pub fn take_notes() -> Option<String> {
    CAME.lock().take()
}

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
            } else {
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("a file");
                *CAME.lock() = Some(format!("That gives a file, {}, so the page stays as it is. To save it, use the browser action download with the same item.", super::short(name, 80)));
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

pub fn said(value: &Value) -> String {
    let text = value["text"].as_str().unwrap_or_default();
    match text.char_indices().nth(PART) {
        Some((end, _)) => format!("{}\n[There is more. Ask for a smaller part to see the rest.]", &text[..end]),
        None => text.to_string(),
    }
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
    let most = request.patience();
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
        if request.stop.now() {
            return Err(STOPPED.into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn run_script(request: &Request) -> Result<(Screen, String), String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    let code = request.text.trim();
    if code.is_empty() {
        return Err("Give the JavaScript to run in text".into());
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
    if !meta.is_file() {
        return Err("That is a folder. Give one file".into());
    }
    let mut file = std::fs::File::open(path).map_err(|_| "That file could not be read".to_string())?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file")
        .to_string();
    let mark = marks::find(request.item)?;
    let attach = || {
        let mut first = true;
        loop {
            if request.stop.now() {
                return Err(STOPPED.to_string());
            }
            let mut piece = Vec::new();
            file.by_ref().take(PIECE).read_to_end(&mut piece).map_err(|_| "That file could not be read".to_string())?;
            if piece.is_empty() && !first {
                break;
            }
            super::ask(mark.part, &json!({ "op": "piece", "first": first, "data": base64(&piece) }))?;
            first = false;
        }
        super::ask(mark.part, &json!({ "op": "upload", "item": mark.id, "name": name, "mime": mime(&name) })).map(|_| ())
    };
    let screen = act("Attaching a file", SETTLE, attach)?;
    Ok((
        screen,
        format!("Attached {name}. It is not sent until the form is."),
    ))
}

fn wait_idle(request: &Request) -> Result<(Screen, String), String> {
    let most = request.patience();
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
        if request.stop.now() {
            return Err(STOPPED.into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn wait_url(request: &Request) -> Result<(Screen, String), String> {
    let want = request.text.trim();
    if want.is_empty() {
        return Err("Say which part of the address to wait for".into());
    }
    let most = request.patience();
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
        if request.stop.now() {
            return Err(STOPPED.into());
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
        let mut going = !PHONE && DOWNLOAD.lock().until.is_none();
        if PHONE {
            let reply = host::download("poll")?;
            let value: Value = serde_json::from_str(&reply).unwrap_or(Value::Null);
            match value["state"].as_str() {
                Some("running") => going = true,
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
        if request.stop.now() {
            break Err(STOPPED.to_string());
        }
        if !going && started.elapsed() > Duration::from_secs(45) {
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

fn section(request: &Request) -> Result<(Screen, String), String> {
    let (key, words) = request.text.split_once(' ').unwrap_or((request.text, ""));
    Ok((super::parts::read_section(key, words, request.item)?, String::new()))
}

fn search(request: &Request) -> Result<(Screen, String), String> {
    let words = request.text.trim();
    if words.is_empty() {
        return Err("Say what to search for in text".into());
    }
    let site = super::host_of(&VIEW.lock().url);
    let field = super::parts::told(0, &json!({ "op": "searchbox" }))?.into_iter().next().ok_or_else(|| {
        format!("No search field can be seen on this page. Press what opens it, or use browse with “{words} site:{site}”")
    })?;
    let mark = marks::find(field.no)?;
    let _busy = super::Busy::new(&format!("Searching {site} for {words}"));
    hand::write(&mark, words)?;
    hand::enter()?;
    settle(false, SETTLE);
    Ok((super::look_for(words)?, String::new()))
}

fn used(request: &Request) -> Result<Screen, String> {
    let mark = marks::find(request.item)?;
    match request.action {
        "select" => act("Choosing", SETTLE, || hand::write(&mark, request.text).map(|_| ())),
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
        "section" => section(request),
        "fill" => super::fill::run(request),
        "search" => search(request),
        "collect" => super::collect::run(request),
        "page_tool" => super::offered::run(request),
        "wait_url" => wait_url(request),
        "screenshot" => screenshot(),
        "download" => download(request),
        "storage" => {
            let value = script(&json!({ "op": "storage" }))?;
            Ok((look()?, said(&value)))
        }
        "wait" if request.text.trim().is_empty() && request.selector.trim().is_empty() => wait_idle(request),
        "wait" => wait(request),
        "extract" => {
            let value = script(&json!({
                "op": "extract",
                "kind": request.text,
                "selector": request.selector,
            }))?;
            let text = value["text"].as_str().unwrap_or_default();
            if text.is_empty() {
                return Err("Nothing on the page matches that".into());
            }
            let (text, part, parts) = crate::files::parts::chosen(text, request.item, PART)?;
            let place = match part {
                _ if parts == 1 => String::new(),
                last if last == parts => format!("Part {part} of {parts}, the last one.\n"),
                _ => format!("Part {part} of {parts}. For the next one, do the same extract with item {}.\n", part + 1),
            };
            Ok((look()?, format!("{place}{text}")))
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
        "tab_switch" | "tab_close" | "tab_list" => tabs::run(request),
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
