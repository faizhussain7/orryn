use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use super::marks::Mark;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asked {
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub answered: bool,
}

#[derive(Default)]
struct Talk {
    fresh: Vec<Asked>,
    open: Option<(u64, Asked)>,
    pressed: Option<Mark>,
}

static TALK: Mutex<Talk> = Mutex::new(Talk { fresh: Vec::new(), open: None, pressed: None });

pub fn heard(part: u64, asked: Vec<Asked>) {
    let mut talk = TALK.lock();
    for one in asked {
        if one.answered {
            talk.open = None;
        } else if one.kind != "alert" && one.kind != "file" {
            talk.open = Some((part, one.clone()));
        }
        talk.fresh.push(one);
    }
}

pub fn pressed(mark: &Mark) {
    let mut talk = TALK.lock();
    talk.pressed = Some(mark.clone());
    talk.open = None;
}

pub fn forget() {
    *TALK.lock() = Talk::default();
}

fn told(one: &Asked) -> String {
    let text = one.text.split_whitespace().collect::<Vec<_>>().join(" ");
    match one.kind.as_str() {
        "file" => "The page wants a file. Give it with the browser action upload, the same item and the file's path.".into(),
        "alert" => format!("The page showed a message: “{text}”"),
        _ if one.answered => format!("The page asked “{text}” and got your answer."),
        "prompt" => format!(
            "The page asked for words: “{text}” It got none, so nothing went ahead. To give them, use the browser action answer with them as text."
        ),
        _ => format!(
            "The page asked: “{text}” It got the answer no, so nothing went ahead. If the task needs a yes, use the browser action answer with text yes."
        ),
    }
}

pub fn take() -> Vec<String> {
    std::mem::take(&mut TALK.lock().fresh).iter().map(told).collect()
}

pub fn open() -> Option<String> {
    TALK.lock().open.as_ref().map(|(_, one)| one.text.clone())
}

pub fn reply(words: &str) -> Result<(u64, Value, Mark), String> {
    let mut talk = TALK.lock();
    let (part, one) = talk.open.clone().ok_or("The page has not asked anything")?;
    let mark = talk.pressed.clone().ok_or("Press the button that asked first")?;
    let words = words.trim();
    if words.is_empty() || one.kind == "confirm" && words.eq_ignore_ascii_case("no") {
        return Err("It already got the answer no".into());
    }
    let value = if one.kind == "confirm" { json!(true) } else { json!(words) };
    talk.open = None;
    Ok((part, json!({ "op": "ready", "kind": one.kind, "text": one.text, "value": value }), mark))
}

#[cfg(test)]
mod tests {
    use super::{Asked, told};

    fn asked(kind: &str, answered: bool) -> Asked {
        Asked { kind: kind.into(), text: "Delete  this file?".into(), answered }
    }

    #[test]
    fn a_question_of_the_page_reaches_the_model() {
        let open = told(&asked("confirm", false));
        assert!(open.contains("“Delete this file?”") && open.contains("answer with text yes"));
        assert!(told(&asked("confirm", true)).contains("got your answer"));
        assert!(told(&asked("prompt", false)).contains("asked for words"));
        assert!(!told(&asked("alert", false)).contains("answer"));
    }
}
