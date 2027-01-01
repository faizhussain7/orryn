use std::time::Duration;

use serde_json::{Value, json};

use super::marks::{self, Mark};
use super::{Busy, Request, SETTLE, ask, hand, look, recall, settle, short};
use crate::screen::{Item, Screen};

const CHOICES: usize = 8;
const AGAIN: Duration = Duration::from_millis(160);
const NO: &[&str] = &["off", "no", "false", "0", "untick", "unticked", "unchecked", "none"];

fn choose(mark: &Mark, text: &str) -> Result<(), Vec<String>> {
    let mut offers = Vec::new();
    for _ in 0..CHOICES {
        std::thread::sleep(AGAIN);
        let Ok(reply) = ask(mark.part, &json!({ "op": "choose", "text": text })) else {
            continue;
        };
        if reply["found"] == true {
            return Ok(());
        }
        offers = reply["offers"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    }
    Err(offers)
}

fn put(item: &Item, mark: &Mark, text: &str) -> Result<(), String> {
    let off = NO.contains(&text.trim().to_lowercase().as_str());
    match item.kind.as_str() {
        "password" => Err("the user has to fill this in".into()),
        "checkbox" | "radio" => ask(mark.part, &json!({ "op": "check", "item": mark.id, "on": !off })).map(|_| ()),
        _ if item.edit => {
            if !hand::write(mark, text)? || text.is_empty() {
                return Ok(());
            }
            match choose(mark, text) {
                Err(offers) if !offers.is_empty() => Err(format!("it offers only {}", offers.join(", "))),
                _ => Ok(()),
            }
        }
        _ if item.tap => {
            hand::press(mark)?;
            choose(mark, text).map_err(|offers| match offers.is_empty() {
                true => "it has no list to choose from".to_string(),
                false => format!("it offers only {}", offers.join(", ")),
            })
        }
        _ => Err("it cannot be filled in".into()),
    }
}

fn refused(mark: &Mark, text: &str) -> Option<String> {
    let now = ask(mark.part, &json!({ "op": "got", "item": mark.id })).ok()?;
    match now["problem"].as_str().unwrap_or_default() {
        "" if !text.is_empty() && now["value"] == "" => Some("it stayed empty".into()),
        "" => None,
        problem => Some(problem.to_string()),
    }
}

fn called(item: &Item) -> String {
    let name = item.label.split(" (").next().unwrap_or_default();
    if name.is_empty() { format!("field {}", item.no) } else { short(name, 60) }
}

pub fn run(request: &Request) -> Result<(Screen, String), String> {
    if request.fields.is_empty() {
        return Err("Give fields, each with its number or name and the value, such as “Full name = Sara Khan”".into());
    }
    let button = (request.item > 0).then(|| marks::find(request.item)).transpose()?;
    let _busy = Busy::new("Filling in the form");
    let mut wrong = Vec::new();
    let mut done = Vec::new();
    for (on, text) in request.fields {
        if request.stop.now() {
            return Err("Stopped while filling in the form".into());
        }
        let number = on.parse().map_err(|_| format!("There is no field called “{on}” on this page"))?;
        let Some(item) = recall(number) else {
            wrong.push(format!("{on}: it is not on the page any more"));
            continue;
        };
        let mark = marks::find(number)?;
        match put(&item, &mark, text) {
            Ok(()) => done.push((item, mark, text)),
            Err(problem) => wrong.push(format!("{}: {problem}", called(&item))),
        }
    }
    settle(false, SETTLE);
    wrong.extend(done.iter().filter(|(item, ..)| item.edit).filter_map(|(item, mark, text)| Some(format!("{}: {}", called(item), refused(mark, text)?))));
    if !wrong.is_empty() {
        let pressed = if button.is_some() { " The button was not pressed." } else { "" };
        return Ok((look()?, format!("Not everything was accepted.{pressed} Put these right: {}.", wrong.join("; "))));
    }
    let count = done.len();
    let Some(button) = button else {
        return Ok((look()?, format!("All {count} are filled in and accepted. Nothing is sent yet.")));
    };
    hand::press(&button)?;
    settle(false, SETTLE);
    Ok((look()?, format!("All {count} were filled in and accepted, then the button was pressed.")))
}
