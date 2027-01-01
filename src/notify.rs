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
pub fn live(now: &View) -> bool {
    let ask = now.ask.as_ref();
    crate::platform::replies::update(serde_json::json!({
        "title": now.title,
        "status": now.status,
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
    true
}

#[cfg(target_os = "android")]
pub fn settled() {}

#[cfg(not(target_os = "android"))]
const REPLY_ID: &str = "orryn-reply";
#[cfg(not(target_os = "android"))]
const ASK_ID: &str = "orryn-ask";
#[cfg(not(target_os = "android"))]
const WORK_ID: &str = "orryn-working";

#[cfg(not(target_os = "android"))]
pub fn settled() {
    #[cfg(target_os = "windows")]
    crate::platform::remove_notice(WORK_ID);
    #[cfg(not(target_os = "windows"))]
    rune_notify::remove(&[WORK_ID]);
}

#[cfg(not(target_os = "android"))]
pub fn live(now: &View) -> bool {
    static SHOWN: Mutex<Option<(Instant, i64)>> = Mutex::new(None);
    static ASKED: Mutex<String> = Mutex::new(String::new());
    const FIRST: i64 = 4_000;
    const CALM: Duration = Duration::from_secs(3);
    if MOBILE {
        return true;
    }
    let mut asked = ASKED.lock();
    if now.ask.is_none() && !asked.is_empty() {
        rune_notify::remove(&[ASK_ID]);
        asked.clear();
    }
    let mut shown = SHOWN.lock();
    let mine = shown
        .filter(|(_, started)| *started == now.started)
        .map(|(at, _)| at);
    if rune_notify::app_focused() {
        if mine.is_some() {
            settled();
            *shown = None;
        }
        return false;
    }
    if let Some(ask) = &now.ask {
        if *asked == ask.token {
            return true;
        }
        settled();
        *shown = None;
        asked.clone_from(&ask.token);
        let mut notice = Notification::new(ASK_ID, ask.title)
            .body(ask.text.clone())
            .info("token", ask.token.clone());
        if ask.whole {
            notice = notice.action("allow", ask.accept).action("skip", "Not now");
        }
        return rune_notify::post(&notice);
    }
    let age = chrono::Utc::now().timestamp_millis() - now.started;
    if age < FIRST || mine.is_some_and(|at| at.elapsed() < CALM) {
        return false;
    }
    *shown = Some((Instant::now(), now.started));
    let steps: Vec<String> = now.steps.iter().map(|step| format!("✓ {step}")).collect();
    let design = Design {
        title: now.title.clone(),
        subtitle: if cfg!(target_os = "windows") {
            String::new()
        } else {
            now.status.clone()
        },
        body: steps.join("\n"),
        working: now.status.clone(),
        silent: true,
        quiet: mine.is_some(),
        ..Design::default()
    };
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::platform::designs::post(WORK_ID, &design);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    rune_notify::post(
        &Notification::new(WORK_ID, design.title)
            .body(design.working)
            .sound(false),
    );
    true
}

#[cfg(target_os = "android")]
pub fn finished(title: &str, note: &str, body: &str) {
    crate::platform::replies::stop(title, note, body);
}

#[cfg(not(target_os = "android"))]
pub fn finished(title: &str, note: &str, body: &str) {
    if MOBILE {
        return;
    }
    rune_notify::remove(&[ASK_ID]);
    settled();
    if title.is_empty() || rune_notify::app_focused() {
        rune_notify::remove(&[REPLY_ID]);
    } else if cfg!(target_os = "macos") {
        designed_as(
            REPLY_ID,
            &Design {
                title: title.into(),
                subtitle: note.into(),
                body: body.into(),
                ..Design::default()
            },
        );
    } else {
        post(REPLY_ID, title, format!("{note}\n{body}"));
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

#[cfg(target_os = "android")]
const UPDATE_ID: &str = "orryn-update";

#[cfg(target_os = "android")]
pub fn ask_once() {
    use crate::tools::{DevicePerm, check_permission, request_permission};
    let asked = crate::paths::data_dir().join("notices-asked");
    if check_permission(DevicePerm::Notifications) || asked.exists() {
        return;
    }
    let _ = std::fs::write(asked, b"");
    request_permission(DevicePerm::Notifications);
}

#[cfg(not(target_os = "android"))]
pub fn ask_once() {}

#[cfg(target_os = "android")]
pub fn update_available(version: &str) {
    use crate::tools::{DevicePerm, check_permission};
    let told = crate::paths::data_dir().join("update-told");
    if std::fs::read_to_string(&told).is_ok_and(|last| last == version)
        || !check_permission(DevicePerm::Notifications)
    {
        return;
    }
    let _ = std::fs::write(told, version);
    crate::platform::notices::post(serde_json::json!({
        "id": UPDATE_ID,
        "title": format!("Orryn {version} is available"),
        "body": concat!("You have ", env!("CARGO_PKG_VERSION"), ". Tap to update."),
        "update": true,
    }));
}

#[cfg(not(target_os = "android"))]
pub fn update_available(_version: &str) {}

#[cfg(target_os = "android")]
pub fn updating(phase: &crate::update::Phase) {
    use crate::platform::{notices, updates};
    use crate::update::Phase;
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let show = |title: String, body: String, percent: i32| {
        updates::show(serde_json::json!({
            "title": title,
            "body": body,
            "progress": percent,
            "chip": "Update",
        }));
    };
    match phase {
        Phase::Downloading(version, percent) => {
            let mut last = LAST.lock();
            if *percent == 0 {
                notices::cancel(UPDATE_ID);
            } else if last.is_some_and(|at| at.elapsed() < Duration::from_millis(700)) {
                return;
            }
            *last = Some(Instant::now());
            show(
                format!("Updating Orryn to {version}"),
                format!("Downloading, {percent}%"),
                i32::from(*percent),
            );
        }
        Phase::Installing(version) => show(
            format!("Updating Orryn to {version}"),
            "Installing".into(),
            -1,
        ),
        Phase::Failed(reason) => {
            updates::hide();
            post(UPDATE_ID, "Orryn was not updated", reason.clone());
        }
        _ => {
            updates::hide();
            notices::cancel(UPDATE_ID);
        }
    }
}

#[cfg(not(target_os = "android"))]
pub fn updating(_phase: &crate::update::Phase) {}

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

pub fn command_ended(title: &str, command: &str, last: &str) {
    if MOBILE || !rune_notify::app_focused() {
        post(&alert_id(), title, format!("{command}\n{last}").trim());
    }
}

pub fn alert(title: &str, body: &str) {
    post(&alert_id(), title, body);
}

#[cfg(target_os = "android")]
pub fn allowed() -> bool {
    crate::tools::check_permission(crate::tools::DevicePerm::Notifications)
}

#[cfg(not(target_os = "android"))]
pub fn allowed() -> bool {
    true
}

pub fn expiring(paper: &str, title: String, body: String) {
    post(&format!("orryn-expiry-{paper}"), title, body);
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
    pub working: String,
    pub quiet: bool,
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
    let tidy = |text: &str| crate::background::readable(text);
    designed_as(
        &id,
        &Design {
            title: tidy(&design.title).replace('\n', " "),
            subtitle: tidy(&design.subtitle).replace('\n', " "),
            body: tidy(&design.body),
            lines: design
                .lines
                .iter()
                .map(|line| tidy(line).trim_start_matches("• ").replace('\n', " "))
                .collect(),
            ..design.clone()
        },
    )
}

fn designed_as(id: &str, design: &Design) -> bool {
    #[cfg(any(target_os = "android", target_os = "macos", target_os = "windows"))]
    {
        crate::platform::designs::post(id, design)
    }
    #[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
    {
        post(id, design.title.clone(), design.body.clone());
        true
    }
}
