use std::time::Duration;

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use super::marks::Mark;
use super::parts::{self, Part};
use super::{Touch, ask, asked, host};

const CHECKS: usize = 8;
const GLANCE: Duration = Duration::from_millis(45);

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub dots: f64,
    #[serde(default)]
    clear: bool,
    #[serde(default)]
    drags: bool,
}

static FIELD: Mutex<Option<Mark>> = Mutex::new(None);

pub fn forget() {
    *FIELD.lock() = None;
}

fn spot(value: Value) -> Option<Spot> {
    serde_json::from_value(value).ok().filter(|spot: &Spot| spot.clear)
}

fn on_page(mut at: Spot, part: u64) -> Option<Spot> {
    if part == 0 {
        return Some(at);
    }
    let all = parts::all();
    let path = all.iter().find(|one| one.id == part)?.path.clone();
    for deep in (0..path.len()).rev() {
        let outer = match deep {
            0 => 0,
            _ => all.iter().find(|one: &&Part| one.path == path[..deep])?.id,
        };
        at = spot(ask(outer, &json!({ "op": "edge", "frame": path[deep], "x": at.x, "y": at.y })).ok()?)?;
    }
    Some(at)
}

fn aim(mark: &Mark, more: &Value) -> Result<Option<Spot>, String> {
    let mut request = json!({ "op": "aim", "item": mark.id });
    if let (Some(request), Some(more)) = (request.as_object_mut(), more.as_object()) {
        request.extend(more.clone());
    }
    let found = spot(ask(mark.part, &request)?);
    let drags = found.is_some_and(|spot| spot.drags);
    Ok(found.and_then(|spot| on_page(spot, mark.part)).map(|spot| Spot { drags, ..spot }))
}

fn landed(part: u64, doc: &str) -> bool {
    for _ in 0..CHECKS {
        std::thread::sleep(GLANCE);
        match ask(part, &json!({ "op": "landed" })) {
            Ok(value) if value["hit"] == true || value["doc"] != doc => return true,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
    let _ = ask(part, &json!({ "op": "unlisten" }));
    false
}

fn clicked(mark: &Mark) -> Result<bool, String> {
    let at = aim(mark, &Value::Null)?;
    Ok(at.is_some_and(|at| host::touch(&Touch::Click(at)) && landed(mark.part, &mark.doc)))
}

pub fn press(mark: &Mark) -> Result<(), String> {
    asked::pressed(mark);
    if clicked(mark)? {
        return Ok(());
    }
    ask(mark.part, &json!({ "op": "tap", "item": mark.id })).map(|_| ())
}

pub fn press_at(x: u16, y: u16) -> Result<(), String> {
    let request = |op: &str| json!({ "op": op, "x": x, "y": y });
    if spot(ask(0, &request("point"))?).is_some_and(|at| host::touch(&Touch::Click(at))) {
        std::thread::sleep(GLANCE);
        return Ok(());
    }
    ask(0, &request("poke")).map(|_| ())
}

pub fn write(mark: &Mark, text: &str) -> Result<bool, String> {
    if mark.part > 0 {
        clicked(mark)?;
    }
    let day = crate::personal::dates::coming(text, chrono::Local::now().date_naive()).map(|day| day.to_string());
    let words: Vec<&str> = text.split_whitespace().collect();
    let clock = words.iter().filter(|word| word.contains(':') || words.len() == 1).find_map(|word| crate::routines::minutes(word));
    let clock = clock.map(|at| format!("{:02}:{:02}", at / 60, at % 60));
    let typed = ask(mark.part, &json!({ "op": "type", "item": mark.id, "text": text, "day": day, "clock": clock }))?;
    *FIELD.lock() = Some(mark.clone());
    Ok(typed["offers"] == true)
}

pub fn enter() -> Result<(), String> {
    let part = FIELD.lock().as_ref().map_or(0, |mark| mark.part);
    let ready = ask(part, &json!({ "op": "keyed" })).or_else(|problem| {
        forget();
        if part > 0 { ask(0, &json!({ "op": "keyed" })) } else { Err(problem) }
    })?;
    let doc = ready["doc"].as_str().unwrap_or_default();
    if ready["clear"] == true && host::touch(&Touch::Enter) && landed(part, doc) {
        return Ok(());
    }
    ask(part, &json!({ "op": "enter" })).map(|_| ())
}

pub fn hover(mark: &Mark) -> Result<(), String> {
    let at = aim(mark, &json!({ "moves": true }))?;
    if at.is_some_and(|at| host::touch(&Touch::Move(at)) && landed(mark.part, &mark.doc)) {
        return Ok(());
    }
    ask(mark.part, &json!({ "op": "hover", "item": mark.id })).map(|_| ())
}

pub fn drag(from: &Mark, to: &Mark) -> Result<(), String> {
    let still = json!({ "still": true });
    aim(from, &Value::Null)?;
    if let (Some(end), Some(start)) = (aim(to, &still)?, aim(from, &still)?)
        && !start.drags
        && host::touch(&Touch::Drag(start, end))
        && landed(from.part, &from.doc)
    {
        return Ok(());
    }
    if from.part != to.part {
        return Err("Dragging between two separate parts of a page does not work here".into());
    }
    ask(from.part, &json!({ "op": "drag", "item": from.id, "to": to.id })).map(|_| ())
}

pub fn answer(words: &str) -> Result<(), String> {
    let (part, ready, mark) = asked::reply(words)?;
    ask(part, &ready)?;
    press(&mark)
}
