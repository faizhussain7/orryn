use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Tool, wire};
use crate::state::SharedState;

pub const EXTENSION: &str = "io.modelcontextprotocol/ui";
pub const REFUSED: i64 = -32000;
pub const UNKNOWN: i64 = -32601;

const MIME: &str = "text/html;profile=mcp-app";
const VERSION: &str = "2026-01-26";
const FRAME: &str = include_str!("view.html");
const INSIDE: &str = include_str!("view.js");
const LARGEST: usize = 6 * 1024 * 1024;
const LARGEST_RESULT: usize = 128 * 1024;
const LARGEST_SAID: usize = 512 * 1024;
const KEPT: usize = 8;
const PLACES: usize = 24;
const NOTE: usize = 4_000;
const WORDS: usize = 2_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    pub server: String,
    pub service: String,
    pub tool: String,
    pub title: String,
    pub uri: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub result: Value,
}

impl Shown {
    pub fn new(server: &str, service: &str, tool: &Tool, uri: &str, input: &Value, result: &Value) -> Self {
        let result = if result.to_string().len() <= LARGEST_RESULT {
            result.clone()
        } else {
            let text = "The result was too large to keep for this page";
            json!({ "content": [{ "type": "text", "text": text }], "isError": true })
        };
        Self {
            server: server.into(),
            service: service.into(),
            tool: tool.name.clone(),
            title: tool.shown(),
            uri: uri.into(),
            input: input.clone(),
            result,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reach {
    pub connect: Vec<String>,
    pub load: Vec<String>,
    pub frames: Vec<String>,
    pub base: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct View {
    html: String,
    pub reach: Reach,
}

#[derive(Clone)]
pub enum Got {
    Busy,
    Here(Arc<View>),
    Problem(String),
}

type Views = Vec<((String, String), Got)>;

static VIEWS: LazyLock<Mutex<Views>> = LazyLock::new(Mutex::default);

pub fn declared() -> Value {
    json!({ "extensions": { EXTENSION: { "mimeTypes": [MIME] } } })
}

pub fn link(tool: &Value) -> Option<String> {
    let given = tool["_meta"]["ui"]["resourceUri"].as_str().or_else(|| tool["_meta"]["ui/resourceUri"].as_str())?;
    (given.starts_with("ui://") && given.len() <= 1024 && !given.chars().any(char::is_control)).then(|| given.to_string())
}

pub fn seen_by(tool: &Value, who: &str) -> bool {
    tool["_meta"]["ui"]["visibility"].as_array().is_none_or(|all| all.iter().any(|one| one == who))
}

fn place(given: &str) -> Option<String> {
    let (scheme, rest) = given.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let host = rest.split('/').next()?.to_ascii_lowercase();
    let (name, port) = host.split_once(':').unwrap_or((&host, ""));
    let bare = name.strip_prefix("*.").unwrap_or(name);
    let good = ["https", "wss"].contains(&scheme.as_str())
        && bare.contains('.')
        && bare.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && port.bytes().all(|b| b.is_ascii_digit());
    good.then(|| format!("{scheme}://{host}"))
}

impl Reach {
    fn of(meta: &Value) -> Self {
        let places = |key: &str| {
            let mut all: Vec<String> =
                meta["csp"][key].as_array().into_iter().flatten().filter_map(|one| place(one.as_str()?)).take(PLACES).collect();
            all.dedup();
            all
        };
        Self {
            connect: places("connectDomains"),
            load: places("resourceDomains"),
            frames: places("frameDomains"),
            base: places("baseUriDomains"),
        }
    }

    pub fn policy(&self) -> String {
        let more = |all: &[String]| all.iter().map(|one| format!(" {one}")).collect::<String>();
        let only = |all: &[String]| if all.is_empty() { " 'none'".to_string() } else { more(all) };
        let load = more(&self.load);
        format!(
            "default-src 'none'; script-src 'unsafe-inline'{load}; style-src 'unsafe-inline'{load}; img-src data: blob:{load}; \
             font-src data:{load}; media-src data: blob:{load}; connect-src{}; frame-src{}; object-src 'none'; form-action 'none'; base-uri{}",
            only(&self.connect),
            only(&self.frames),
            only(&self.base),
        )
    }

    pub fn hosts(&self) -> Vec<&str> {
        let all = [&self.connect, &self.load, &self.frames];
        let mut hosts: Vec<&str> = all.into_iter().flatten().filter_map(|one| Some(one.split_once("://")?.1)).collect();
        hosts.sort_unstable();
        hosts.dedup();
        hosts
    }

    fn declared(&self) -> Value {
        json!({
            "connectDomains": self.connect,
            "resourceDomains": self.load,
            "frameDomains": self.frames,
            "baseUriDomains": self.base,
        })
    }

    pub fn frames_from(&self, url: &str) -> bool {
        let Some(from) = place(url) else {
            return false;
        };
        self.frames.iter().any(|one| match one.split_once("*.") {
            Some((scheme, end)) => from.strip_prefix(scheme).is_some_and(|host| host.ends_with(&format!(".{end}"))),
            None => *one == from,
        })
    }
}

impl View {
    pub fn of(answer: &Value, uri: &str) -> Result<Self, String> {
        let parts = answer["contents"].as_array().ok_or("The service sent no page")?;
        let kind = |part: &&Value| {
            let kind = part["mimeType"].as_str().unwrap_or_default().replace(' ', "").to_ascii_lowercase();
            kind == MIME && part["uri"].as_str().is_none_or(|given| given == uri)
        };
        let part = parts.iter().find(kind).ok_or("The service sent something that is not a page")?;
        let html = match (part["text"].as_str(), part["blob"].as_str()) {
            (Some(text), _) => text.to_string(),
            (None, Some(blob)) if blob.len() <= LARGEST * 2 => STANDARD
                .decode(blob)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .ok_or("The page of the service could not be read")?,
            _ => return Err("The service sent an empty page".into()),
        };
        if html.trim().is_empty() || html.len() > LARGEST {
            return Err("The page of the service is empty or too large".into());
        }
        Ok(Self { html, reach: Reach::of(&part["_meta"]["ui"]) })
    }

    pub fn document(&self, title: &str, dark: bool, bar: bool) -> String {
        let quoted = |text: &str| text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
        let script = format!("<script>{INSIDE}</script>");
        let start = self.html.trim_start();
        let at = match start.get(..9).filter(|lead| lead.eq_ignore_ascii_case("<!doctype")) {
            Some(_) => start.find('>').map_or(0, |end| end + 1),
            None => 0,
        };
        let inside = format!("{}{script}{}", &start[..at], &start[at..]);
        FRAME
            .replace("__SCHEME__", if dark { "dark" } else { "light" })
            .replace("__PAPER__", if dark { "#161617" } else { "#ffffff" })
            .replace("__INK__", if dark { "#f2f2f0" } else { "#141415" })
            .replace("__BAR__", if bar { "" } else { "hidden" })
            .replace("__TITLE__", &quoted(title))
            .replace("__INSIDE__", &quoted(&inside))
    }
}

pub fn now(server: &str, uri: &str) -> Option<Got> {
    VIEWS.lock().iter().find(|((from, at), _)| from == server && at == uri).map(|(_, got)| got.clone())
}

pub fn ready(server: &str, uri: &str) -> Option<Arc<View>> {
    match now(server, uri) {
        Some(Got::Here(view)) => Some(view),
        _ => None,
    }
}

fn keep(server: &str, uri: &str, got: Got) {
    let key = (server.to_string(), uri.to_string());
    let mut views = VIEWS.lock();
    views.retain(|(known, _)| *known != key);
    if views.len() >= KEPT {
        views.remove(0);
    }
    views.push((key, got));
}

pub fn forget(server: &str) {
    VIEWS.lock().retain(|((from, _), _)| from != server);
}

pub fn fetch(server: &str, uri: &str, state: &SharedState) {
    if matches!(now(server, uri), Some(Got::Busy | Got::Here(_))) {
        return;
    }
    keep(server, uri, Got::Busy);
    let (server, uri, state) = (server.to_string(), uri.to_string(), state.clone());
    let _ = std::thread::Builder::new().name("orryn-view".into()).spawn(move || {
        let got = match read(&server, &uri, &state).and_then(|answer| View::of(&answer, &uri)) {
            Ok(view) => Got::Here(Arc::new(view)),
            Err(problem) => Got::Problem(problem),
        };
        keep(&server, &uri, got);
        super::told();
    });
}

pub fn read(server: &str, uri: &str, state: &SharedState) -> Result<Value, String> {
    super::ask(server, "resources/read", json!({ "uri": uri }), state)
}

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Hello(Value),
    Begin,
    Height(f32),
    Tool { id: Value, name: String, input: Value },
    Read { id: Value, uri: String },
    Visit { id: Value, url: String },
    Say { id: Value, text: String },
    Note { id: Value, text: String },
    Mode { id: Value, full: bool },
    Answer(Value),
    Nothing,
}

fn words(content: &Value) -> String {
    let one = |part: &Value| part["text"].as_str().map(str::to_string);
    let text = match content {
        Value::Array(parts) => parts.iter().filter_map(one).collect::<Vec<_>>().join("\n"),
        part => one(part).unwrap_or_default(),
    };
    text.trim().to_string()
}

pub fn hear(message: &str) -> Said {
    if message.len() > LARGEST_SAID {
        return Said::Nothing;
    }
    let Ok(message) = serde_json::from_str::<Value>(message) else {
        return Said::Nothing;
    };
    let (Some(method), params) = (message["method"].as_str(), &message["params"]) else {
        return Said::Nothing;
    };
    let id = &message["id"];
    if id.is_null() {
        return match method {
            "ui/notifications/initialized" => Said::Begin,
            "ui/notifications/size-changed" => {
                params["height"].as_f64().filter(|height| height.is_finite()).map_or(Said::Nothing, |height| Said::Height(height as f32))
            }
            _ => Said::Nothing,
        };
    }
    if !id.is_string() && !id.is_number() {
        return Said::Nothing;
    }
    let (id, no) = (id.clone(), |why: &str| Said::Answer(refuse(id, REFUSED, why)));
    match method {
        "ping" => Said::Answer(reply(&id, json!({}))),
        "ui/initialize" => Said::Hello(id),
        "tools/call" => match params["name"].as_str() {
            Some(name) => {
                let input = Some(params["arguments"].clone()).filter(Value::is_object).unwrap_or_else(|| json!({}));
                Said::Tool { id, name: name.to_string(), input }
            }
            None => no("The tool has no name"),
        },
        "resources/read" => match params["uri"].as_str() {
            Some(uri) => Said::Read { id, uri: uri.to_string() },
            None => no("The resource has no address"),
        },
        "ui/open-link" => match params["url"].as_str().filter(|url| url.starts_with("https://") || url.starts_with("http://")) {
            Some(url) if url.len() <= 2048 && !url.chars().any(|c| c.is_control() || c.is_whitespace()) => {
                Said::Visit { id, url: url.to_string() }
            }
            _ => no("Invalid URL"),
        },
        "ui/message" => match wire::plain(&words(&params["content"]), WORDS).trim_start_matches(['/', ' ']) {
            "" => no("Invalid message format"),
            text => Said::Say { id, text: text.to_string() },
        },
        "ui/update-model-context" => {
            let mut text = words(&params["content"]);
            if text.is_empty() && !params["structuredContent"].is_null() {
                text = params["structuredContent"].to_string();
            }
            Said::Note { id, text: wire::plain(&text, NOTE) }
        }
        "ui/request-display-mode" => Said::Mode { id, full: params["mode"] == "fullscreen" },
        _ => Said::Answer(refuse(&id, UNKNOWN, "Orryn does not offer this")),
    }
}

pub fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

pub fn refuse(id: &Value, code: i64, why: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

pub fn script(message: &Value) -> String {
    let message = message.to_string().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    format!("window.__orrynApp && window.__orrynApp({message})")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub full: bool,
    pub width: f32,
    pub tallest: f32,
    pub phone: bool,
}

fn styles() -> Value {
    let both = |light: &str, dark: &str| Value::from(format!("light-dark({light}, {dark})"));
    let mut all: HashMap<String, Value> = HashMap::new();
    for (name, light, dark) in [
        ("background-primary", "#ffffff", "#161617"),
        ("background-secondary", "#f6f6f5", "#202022"),
        ("background-tertiary", "#ededeb", "#2a2a2d"),
        ("background-inverse", "#141415", "#f2f2f0"),
        ("background-ghost", "#ffffff00", "#16161700"),
        ("background-info", "#e8f0fa", "#1b2836"),
        ("background-danger", "#fbeae8", "#371f1d"),
        ("background-success", "#e6f4ec", "#19301f"),
        ("background-warning", "#fbf0dc", "#35280f"),
        ("background-disabled", "#f1f1f0", "#232325"),
        ("text-primary", "#141415", "#f2f2f0"),
        ("text-secondary", "#4b4b4e", "#b9b9b6"),
        ("text-tertiary", "#6c6c70", "#8f8f8c"),
        ("text-inverse", "#ffffff", "#141415"),
        ("text-ghost", "#6c6c70", "#8f8f8c"),
        ("text-info", "#1c5a9c", "#8fbdf0"),
        ("text-danger", "#b3261e", "#f2a29b"),
        ("text-success", "#1b7446", "#7fd1a0"),
        ("text-warning", "#8f5a0a", "#e5a446"),
        ("text-disabled", "#a2a2a5", "#626265"),
        ("border-primary", "#d4d4d2", "#3c3c3f"),
        ("border-secondary", "#e4e4e2", "#2e2e31"),
        ("border-tertiary", "#eeeeec", "#262628"),
        ("border-inverse", "#141415", "#f2f2f0"),
        ("border-ghost", "#ffffff00", "#16161700"),
        ("border-info", "#a9c7e8", "#2f4a68"),
        ("border-danger", "#ecb5b0", "#6b3530"),
        ("border-success", "#a5d6bb", "#2c5c3d"),
        ("border-warning", "#e8c88f", "#6a4f1f"),
        ("border-disabled", "#e4e4e2", "#2e2e31"),
        ("ring-primary", "#8f5a0a", "#e5a446"),
        ("ring-secondary", "#c9c9c7", "#4a4a4d"),
        ("ring-inverse", "#ffffff", "#141415"),
        ("ring-info", "#1c5a9c", "#8fbdf0"),
        ("ring-danger", "#b3261e", "#f2a29b"),
        ("ring-success", "#1b7446", "#7fd1a0"),
        ("ring-warning", "#8f5a0a", "#e5a446"),
    ] {
        all.insert(format!("--color-{name}"), both(light, dark));
    }
    for (name, value) in [
        ("--font-sans", "Inter, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"),
        ("--font-mono", "ui-monospace, 'SF Mono', Menlo, Consolas, monospace"),
        ("--font-weight-normal", "400"),
        ("--font-weight-medium", "500"),
        ("--font-weight-semibold", "600"),
        ("--font-weight-bold", "700"),
        ("--font-text-xs-size", "12px"),
        ("--font-text-sm-size", "13px"),
        ("--font-text-md-size", "15px"),
        ("--font-text-lg-size", "17px"),
        ("--border-radius-xs", "4px"),
        ("--border-radius-sm", "8px"),
        ("--border-radius-md", "12px"),
        ("--border-radius-lg", "16px"),
        ("--border-radius-xl", "20px"),
        ("--border-radius-full", "9999px"),
        ("--border-width-regular", "1px"),
    ] {
        all.insert(name.into(), value.into());
    }
    json!(all)
}

impl Look {
    pub fn changing(&self) -> Value {
        json!({
            "theme": if self.dark { "dark" } else { "light" },
            "displayMode": if self.full { "fullscreen" } else { "inline" },
            "containerDimensions": if self.width <= 0.0 {
                json!({})
            } else if self.full {
                json!({ "width": self.width, "height": self.tallest })
            } else {
                json!({ "width": self.width, "maxHeight": self.tallest })
            },
        })
    }

    pub fn changed(&self) -> Value {
        wire::notice("ui/notifications/host-context-changed", self.changing())
    }

    pub fn welcome(&self, id: &Value, tool: Option<&Tool>, reach: &Reach) -> Value {
        let mut context = self.changing();
        context["styles"] = json!({ "variables": styles() });
        context["availableDisplayModes"] = if self.phone { json!(["fullscreen"]) } else { json!(["inline", "fullscreen"]) };
        context["platform"] = if self.phone { "mobile" } else { "desktop" }.into();
        context["deviceCapabilities"] = json!({ "touch": self.phone, "hover": !self.phone });
        context["userAgent"] = "Orryn".into();
        if let Some(tool) = tool {
            context["toolInfo"] = json!({ "tool": { "name": tool.name, "title": tool.shown(), "inputSchema": tool.input } });
        }
        let host = json!({
            "openLinks": {},
            "serverTools": {},
            "serverResources": {},
            "logging": {},
            "sandbox": { "csp": reach.declared() },
        });
        reply(id, json!({ "protocolVersion": VERSION, "hostInfo": wire::client(), "hostCapabilities": host, "hostContext": context }))
    }
}

pub fn story(shown: &Shown) -> [Value; 2] {
    [
        wire::notice("ui/notifications/tool-input", json!({ "arguments": shown.input })),
        wire::notice("ui/notifications/tool-result", shown.result.clone()),
    ]
}

pub fn goodbye() -> Value {
    json!({ "jsonrpc": "2.0", "id": "orryn-goodbye", "method": "ui/resource-teardown", "params": { "reason": "The page was closed" } })
}
