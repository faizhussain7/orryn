use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use crate::llm::{ChatMsg, Photo};

const LONGEST_ID: usize = 40;
const PHOTO: usize = 4_500;
const GO_ON: &str = "Your last reply was cut off. Go on from exactly where it stops, and do not repeat any of it.";
const LOST: &str = "The result of this was not kept.";

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub arguments: Value,
    pub known: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Turn {
    User { text: String, photos: Vec<Photo> },
    Model { text: String, calls: Vec<Call> },
    Results(Vec<(String, String)>),
}

impl Turn {
    pub fn weight(&self) -> usize {
        match self {
            Self::User { text, photos } => text.len() + photos.len() * PHOTO,
            Self::Model { text, calls } => {
                text.len() + calls.iter().map(|call| call.name.len() + call.arguments.to_string().len() + 40).sum::<usize>()
            }
            Self::Results(all) => all.iter().map(|(_, text)| text.len() + 40).sum(),
        }
    }
}

fn fits(id: &str) -> bool {
    (1..=LONGEST_ID).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn add_user(turns: &mut Vec<Turn>, words: &str, more: &[Photo]) {
    if let Some(Turn::User { text, photos }) = turns.last_mut() {
        text.push_str("\n\n");
        text.push_str(words);
        photos.extend_from_slice(more);
    } else {
        turns.push(Turn::User { text: words.to_string(), photos: more.to_vec() });
    }
}

pub fn turns(messages: &[ChatMsg]) -> Vec<Turn> {
    let mut all: Vec<Turn> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut messages = messages.iter().peekable();
    while let Some(message) = messages.next() {
        match message {
            ChatMsg::User { text, photos } => add_user(&mut all, text, photos),
            ChatMsg::Tool { name, content, .. } => add_user(&mut all, &format!("Result of {name}:\n{content}"), &[]),
            ChatMsg::Assistant { content, tool_calls, .. } => {
                let mut results = Vec::new();
                while let Some(ChatMsg::Tool { call_id, content, .. }) =
                    messages.next_if(|next| !tool_calls.is_empty() && matches!(next, ChatMsg::Tool { .. }))
                {
                    results.push(Some((call_id, content)));
                }
                let text = content.trim().to_string();
                if tool_calls.is_empty() && text.is_empty() {
                    continue;
                }
                let (mut calls, mut answers) = (Vec::new(), Vec::new());
                for call in tool_calls {
                    let known = fits(&call.id) && !used.contains(&call.id);
                    let id = if known {
                        call.id.clone()
                    } else {
                        (used.len()..).map(|at| format!("step_{at}")).find(|id| !used.contains(id)).unwrap_or_default()
                    };
                    used.insert(id.clone());
                    let result = results
                        .iter_mut()
                        .find(|slot| slot.as_ref().is_some_and(|(wanted, _)| **wanted == call.id))
                        .and_then(Option::take);
                    answers.push((id.clone(), result.map_or(LOST, |(_, content)| content).to_string()));
                    calls.push(Call {
                        id,
                        name: call.name.clone(),
                        arguments: call.arguments.clone(),
                        known: known.then(|| call.id.clone()),
                    });
                }
                all.push(Turn::Model { text, calls });
                if !answers.is_empty() {
                    all.push(Turn::Results(answers));
                }
            }
        }
    }
    let begins = all.iter().position(|turn| matches!(turn, Turn::User { .. })).unwrap_or(all.len());
    all.drain(..begins);
    if matches!(all.last(), None | Some(Turn::Model { .. })) {
        add_user(&mut all, GO_ON, &[]);
    }
    all
}

pub fn fit(turns: &mut Vec<Turn>, room: usize) {
    let mut held: usize = turns.iter().map(Turn::weight).sum();
    while held > room {
        let next = turns.iter().skip(1).position(|turn| matches!(turn, Turn::User { .. })).map(|at| at + 1);
        let Some(next) = next else {
            break;
        };
        held -= turns.drain(..next).map(|turn| turn.weight()).sum::<usize>();
    }
    if held <= room {
        return;
    }
    let over = held - room;
    if let Some(Turn::User { text, .. }) = turns.first_mut().filter(|turn| turn.weight() > over + 2_000) {
        let keep = text.len() - over;
        let edge = |at: usize| (at..text.len()).find(|at| text.is_char_boundary(*at)).unwrap_or(text.len());
        let (start, end) = (edge(keep / 2), edge(text.len() - keep / 2));
        *text = format!("{}\n[…]\n{}", &text[..start], &text[end..]);
    }
}

pub fn kind(bytes: &[u8]) -> &'static str {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "image/png",
        Ok(image::ImageFormat::WebP) => "image/webp",
        Ok(image::ImageFormat::Gif) => "image/gif",
        _ => "image/jpeg",
    }
}

pub fn coded(photo: &Photo) -> String {
    STANDARD.encode(&photo.bytes)
}

pub fn inline(photo: &Photo) -> String {
    format!("data:{};base64,{}", kind(&photo.bytes), coded(photo))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::llm::ToolCallRecord;

    fn step(id: &str, result: Option<&str>) -> Vec<ChatMsg> {
        let call = ToolCallRecord { id: id.into(), name: "browse".into(), arguments: json!({ "target": id }) };
        let mut all = vec![ChatMsg::Assistant { thought: String::new(), content: String::new(), tool_calls: vec![call] }];
        all.extend(result.map(|text| ChatMsg::Tool { call_id: id.into(), name: "browse".into(), content: text.into() }));
        all
    }

    fn said(text: &str) -> ChatMsg {
        ChatMsg::Assistant { thought: String::new(), content: text.into(), tool_calls: Vec::new() }
    }

    #[test]
    fn every_call_has_its_own_id_and_its_own_result() {
        let mut messages = vec![said("A greeting before anything"), ChatMsg::user("Go")];
        messages.extend(step("call_0", Some("one")));
        messages.extend(step("call_0", Some("two")));
        messages.extend(step("bad id!", None));
        messages.push(ChatMsg::user("Look at this"));
        let all = turns(&messages);
        assert!(matches!(&all[0], Turn::User { text, .. } if text == "Go"));
        let mut seen = HashSet::new();
        let mut results = Vec::new();
        for pair in all[1..7].chunks(2) {
            let (Turn::Model { calls, .. }, Turn::Results(given)) = (&pair[0], &pair[1]) else { panic!("{pair:?}") };
            assert!(fits(&calls[0].id) && seen.insert(calls[0].id.clone()));
            assert_eq!(calls[0].id, given[0].0);
            results.push(given[0].1.clone());
        }
        assert_eq!(results, ["one", "two", LOST]);
        assert!(matches!(&all[7], Turn::User { text, .. } if text == "Look at this"));
    }

    #[test]
    fn a_reply_that_was_cut_off_is_asked_to_go_on() {
        let all = turns(&[ChatMsg::user("Tell a story"), said("Once upon")]);
        assert!(matches!(all.last(), Some(Turn::User { text, .. }) if text == GO_ON));
        assert_eq!(turns(&[]).len(), 1);
    }

    #[test]
    fn a_long_chat_loses_its_oldest_messages_first_and_the_question_never() {
        let mut messages = Vec::new();
        for at in 0..20 {
            messages.push(ChatMsg::user(format!("Question {at} {}", "x".repeat(500))));
            messages.push(said(&"y".repeat(500)));
        }
        messages.push(ChatMsg::user("The last question"));
        let mut all = turns(&messages);
        fit(&mut all, 3_000);
        assert!(all.iter().map(Turn::weight).sum::<usize>() <= 3_000 && all.len() > 1);
        assert!(matches!(&all[0], Turn::User { .. }));
        assert!(matches!(all.last(), Some(Turn::User { text, .. }) if text == "The last question"));
        let mut one = turns(&[ChatMsg::user(format!("Start {} end é", "é".repeat(9_000)))]);
        fit(&mut one, 6_000);
        assert!(matches!(&one[0], Turn::User { text, .. } if text.starts_with("Start") && text.ends_with("end é") && text.len() < 6_100));
    }
}
