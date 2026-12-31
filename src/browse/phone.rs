use std::time::Duration;

use serde_json::{Value, json};

use super::Touch;

use crate::platform::web;

pub fn go(url: &str) -> Result<(), String> {
    web(
        "webGo",
        json!({
            "url": url,
            "guard": include_str!("guard.js"),
            "part": include_str!("part.js").replace("EXPLORE", super::EXPLORE),
            "keep": crate::state::shared_state().read().settings.keep_logins,
        }),
    )
    .map(|_| ())
}

pub fn run(script: &str, most: Duration) -> Result<String, String> {
    web(
        "webRun",
        json!({ "script": script, "wait": most.as_millis() as u64 }),
    )
}

pub fn ask(part: u64, request: &Value, most: Duration) -> Result<String, String> {
    if part == 0 {
        return run(&super::page_script(request), most);
    }
    web(
        "webPart",
        json!({ "part": part, "request": request.to_string(), "wait": most.as_millis() as u64 }),
    )
}

pub fn ask_parts(request: &Value) -> Vec<(u64, String)> {
    web("webParts", json!({ "request": request.to_string(), "wait": 900 }))
        .ok()
        .and_then(|reply| serde_json::from_str(&reply).ok())
        .unwrap_or_default()
}

pub fn touch(touch: &Touch) -> bool {
    let at = |spot: &super::hand::Spot| [spot.x * spot.dots, spot.y * spot.dots];
    let (kind, points) = match touch {
        Touch::Click(spot) => ("click", vec![at(spot)]),
        Touch::Move(spot) => ("move", vec![at(spot)]),
        Touch::Drag(from, to) => ("drag", vec![at(from), at(to)]),
        Touch::Enter => ("enter", Vec::new()),
    };
    web("webTouch", json!({ "kind": kind, "points": points })).is_ok_and(|reply| reply == "true")
}

pub fn tab(id: u64) {
    let _ = web("webTab", json!({ "id": id }));
}

pub fn drop_tab(id: u64) {
    let _ = web("webDrop", json!({ "id": id }));
}

pub fn paper() -> Option<String> {
    web("webPaper", json!({})).ok().filter(|url| !url.is_empty())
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

pub fn wipe() {
    let _ = web("webWipe", json!({}));
}

pub fn shot() -> Result<Vec<u8>, String> {
    let path = web("webShot", json!({}))?;
    let bytes = std::fs::read(path.trim_matches('"')).map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        Err("A screenshot could not be taken".into())
    } else {
        Ok(bytes)
    }
}

pub fn download(op: &str) -> Result<String, String> {
    web("webDownload", json!({ "op": op }))
}
