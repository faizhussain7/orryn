use std::sync::atomic::{AtomicU32, Ordering};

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
}

pub fn download_progress(model_name: &str, pct: u32, indeterminate: bool, detail: &str) {
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let step = if indeterminate { 0 } else { pct.min(100) / 5 };
    if !MOBILE || LAST.swap(step, Ordering::Relaxed) == step {
        return;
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

#[cfg(not(target_os = "android"))]
pub fn reply_ready() {
    if !MOBILE && !rune_notify::app_focused() {
        post(&alert_id(), "Reply ready", "Open Orryn to read it.");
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

pub fn reminder(title: &str, body: &str) {
    post(&alert_id(), title, body);
}
