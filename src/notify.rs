use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::background::View;

#[cfg(not(target_os = "android"))]
use rune_notify::Notification;

const DOWNLOAD_ID: &str = "orryn-download";
const MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));

#[cfg(target_os = "android")]
fn send(id: &str, title: String, body: String, progress: Option<i32>) {
    let mut args = serde_json::json!({ "id": id, "title": title, "body": body });
    if let Some(percent) = progress {
        args["progress"] = percent.into();
    }
    crate::platform::notices::post(args);
}

#[cfg(not(target_os = "android"))]
fn send(id: &str, title: String, body: String, _progress: Option<i32>) {
    rune_notify::post(&Notification::new(id, title).body(body));
}

fn post(id: &str, title: impl Into<String>, body: impl Into<String>) {
    send(id, title.into(), body.into(), None);
}

fn alert_id() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("orryn-alert-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub fn register() {
    let _ = rune_notify::register(&rune_notify::Identity::new("com.mfhapps.orryn", "Orryn"));
    #[cfg(not(target_os = "android"))]
    rune_notify::on_click(|click| match (click.action(), click.get("token")) {
        (Some("allow"), Some(token)) => crate::background::answer(token, true),
        (Some("skip"), Some(token)) => crate::background::answer(token, false),
        (Some(action), _) if action.starts_with("link") => {
            if let Some(link) = click.get(action) {
                let _ = crate::tools::open_url(link);
            }
        }
        _ => crate::platform::to_front(),
    });
}

#[cfg(target_os = "android")]
pub fn live(now: &View, _last: &View) {
    let ask = now.ask.as_ref();
    crate::platform::replies::update(serde_json::json!({
        "title": now.title,
        "text": now.text,
        "steps": now.steps,
        "done": now.done,
        "chip": now.chip,
        "started": now.started,
        "token": ask.map_or("", |ask| &ask.token),
        "asks": ask.map_or("", |ask| ask.title),
        "question": ask.map_or("", |ask| &ask.text),
        "accept": ask.map_or("", |ask| ask.accept),
        "short": ask.is_some_and(|ask| ask.whole),
    }));
}

#[cfg(not(target_os = "android"))]
const REPLY_ID: &str = "orryn-reply";
#[cfg(not(target_os = "android"))]
const ASK_ID: &str = "orryn-ask";

#[cfg(not(target_os = "android"))]
pub fn live(now: &View, last: &View) {
    static SHOWN: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    const CALM: Duration = Duration::from_secs(8);
    if MOBILE {
        return;
    }
    static ASKED: Mutex<String> = Mutex::new(String::new());
    let mut asked = ASKED.lock();
    let Some(ask) = &now.ask else {
        if last.ask.is_some() {
            rune_notify::remove(&[ASK_ID]);
            asked.clear();
        }
        let age = chrono::Utc::now().timestamp_millis() - now.started;
        let mut shown = SHOWN.lock();
        let due = shown
            .as_ref()
            .is_none_or(|(at, title)| at.elapsed() >= CALM && *title != now.title);
        if due && age > 4_000 && !rune_notify::app_focused() {
            *shown = Some((Instant::now(), now.title.clone()));
            let body = if now.text.is_empty() {
                &now.steps
            } else {
                &now.text
            };
            rune_notify::post(
                &Notification::new(REPLY_ID, now.title.clone())
                    .body(body.clone())
                    .sound(false),
            );
        }
        return;
    };
    if *asked == ask.token || rune_notify::app_focused() {
        return;
    }
    asked.clone_from(&ask.token);
    let mut notice = Notification::new(ASK_ID, ask.title)
        .body(ask.text.clone())
        .info("token", ask.token.clone());
    if ask.whole {
        notice = notice.action("allow", ask.accept).action("skip", "Skip");
    }
    rune_notify::post(&notice);
}

#[cfg(target_os = "android")]
pub fn finished(title: String, body: String) {
    crate::platform::replies::stop(&title, &body);
}

#[cfg(not(target_os = "android"))]
pub fn finished(title: String, body: String) {
    if MOBILE {
        return;
    }
    rune_notify::remove(&[ASK_ID]);
    if title.is_empty() || rune_notify::app_focused() {
        rune_notify::remove(&[REPLY_ID]);
    } else {
        send(REPLY_ID, title, body, None);
    }
}

pub fn download_progress(model_name: &str, pct: u32, indeterminate: bool, detail: &str) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if !MOBILE {
        return;
    }
    {
        let mut last = LAST.lock();
        if last.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            return;
        }
        *last = Some(Instant::now());
    }
    let percent = if indeterminate {
        -1
    } else {
        pct.min(100) as i32
    };
    send(
        DOWNLOAD_ID,
        format!("Downloading {model_name}"),
        detail.to_string(),
        Some(percent),
    );
}

pub fn clear_progress() {
    #[cfg(target_os = "android")]
    {
        crate::platform::notices::cancel(DOWNLOAD_ID);
    }
    #[cfg(not(target_os = "android"))]
    rune_notify::remove(&[DOWNLOAD_ID]);
}

fn outcome(title: String, body: String) {
    clear_progress();
    if MOBILE || !rune_notify::app_focused() {
        post(&alert_id(), title, body);
    }
}

pub fn model_ready(model_name: &str, detail: &str) {
    outcome(format!("{model_name} ready"), detail.to_string());
}

pub fn download_failed(model_name: &str, reason: &str) {
    outcome(
        format!("Download failed · {model_name}"),
        reason.to_string(),
    );
}

pub fn download_cancelled(model_name: &str) {
    outcome(
        "Download stopped".into(),
        format!("Cancelled {model_name} and cleaned partial files."),
    );
}

pub fn test_ping() {
    post(
        &alert_id(),
        "Orryn alerts active",
        "Model downloads and local readiness updates will appear here.",
    );
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub label: String,
    pub link: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub title: String,
    pub body: String,
    pub subtitle: String,
    pub image: String,
    pub icon: String,
    pub lines: Vec<String>,
    pub percent: Option<u8>,
    pub color: String,
    pub timer: u64,
    pub silent: bool,
    pub urgent: bool,
    pub pinned: bool,
    pub buttons: Vec<Link>,
    pub tag: String,
}

impl Design {
    pub fn unseen(&self) -> Vec<&'static str> {
        let mut left = Vec::new();
        if cfg!(not(target_os = "android")) {
            if !self.color.is_empty() {
                left.push("colour");
            }
            if self.pinned {
                left.push("pinning");
            }
        }
        if cfg!(target_os = "macos") && self.urgent {
            left.push("urgency");
        }
        if cfg!(target_os = "macos") && !self.icon.is_empty() && !self.image.is_empty() {
            left.push("the small icon beside a large picture");
        }
        left
    }

    #[cfg(not(target_os = "android"))]
    pub fn whole_body(&self) -> String {
        let mut parts = Vec::new();
        if !self.body.is_empty() {
            parts.push(self.body.clone());
        }
        parts.extend(self.lines.iter().map(|line| format!("• {line}")));
        if let Some(percent) = self.percent.filter(|_| !cfg!(target_os = "windows")) {
            let full = usize::from(percent.min(100)) / 10;
            parts.push(format!(
                "{}{} {percent}%",
                "▰".repeat(full),
                "▱".repeat(10 - full)
            ));
        }
        if self.timer > 0 {
            let end = chrono::Local::now() + chrono::Duration::seconds(self.timer as i64);
            parts.push(format!("Ends at {}", end.format("%H:%M:%S")));
        }
        parts.join("\n")
    }
}

pub fn designed(design: &Design) -> bool {
    let id = if design.tag.is_empty() {
        alert_id()
    } else {
        format!("orryn-made-{}", design.tag)
    };
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
    {
        crate::platform::designs::post(&id, design)
    }
    #[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
    {
        post(&id, design.title.clone(), design.body.clone());
        true
    }
}
