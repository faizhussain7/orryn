use std::time::Duration;

use serde_json::json;

use crate::platform::web;

pub fn go(url: &str) -> Result<(), String> {
    web(
        "webGo",
        json!({ "url": url, "guard": include_str!("guard.js") }),
    )
    .map(|_| ())
}

pub fn run(script: &str, most: Duration) -> Result<String, String> {
    web(
        "webRun",
        json!({ "script": script, "wait": most.as_millis() as u64 }),
    )
}

pub fn back() {
    let _ = web("webBack", json!({}));
}

pub fn reload() {
    let _ = web("webReload", json!({}));
}

pub fn close() {
    let _ = web("webClose", json!({}));
}

pub fn place(rect: Option<[f32; 4]>) {
    let [x, y, width, height] = rect.unwrap_or_default();
    let _ = web(
        "webPlace",
        json!({ "shown": rect.is_some(), "x": x, "y": y, "width": width, "height": height }),
    );
}
