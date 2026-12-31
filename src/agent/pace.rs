use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::PHONE;
use crate::bench::kept_at;
use crate::llm::{ChatMsg, ToolCallRecord};
use crate::tools::added::SKILL;

const SAME: usize = 3;
const CIRCLES: usize = 3;
const WAITS: usize = 200;
const MISSES: usize = if PHONE { 6 } else { 8 };
const WHOLE: usize = 4;
const LINE: usize = 160;
const LINES: usize = if PHONE { 16 } else { 48 };

#[derive(Default)]
pub(super) struct Pace {
    seen: HashMap<u64, usize>,
    circles: usize,
    misses: usize,
    waits: usize,
    asked: Option<String>,
    done: Vec<String>,
    said: Vec<String>,
}

fn line(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let start: String = words.chars().take(LINE).collect();
    let cut = if start.len() < words.len() { "…" } else { "" };
    format!("{start}{cut}")
}

fn weight(message: &ChatMsg) -> usize {
    match message {
        ChatMsg::User { text, .. } => text.len(),
        ChatMsg::Assistant { thought, content, tool_calls } => {
            let calls: usize = tool_calls.iter().map(|call| call.name.len() + call.arguments.to_string().len()).sum();
            thought.len() + content.len() + calls
        }
        ChatMsg::Tool { name, .. } if name == SKILL => 0,
        ChatMsg::Tool { content, .. } => content.len(),
    }
}

fn starts(message: &ChatMsg) -> bool {
    matches!(message, ChatMsg::Assistant { tool_calls, .. } if !tool_calls.is_empty())
}

impl Pace {
    pub fn went(&mut self, calls: &[ToolCallRecord], results: &[ChatMsg], picture: Option<&[u8]>, well: bool) {
        let mut new = false;
        for (call, result) in calls.iter().zip(results) {
            let ChatMsg::Tool { content, .. } = result else {
                continue;
            };
            let mut state = DefaultHasher::new();
            (&call.name, call.arguments.to_string(), content, picture).hash(&mut state);
            let times = self.seen.entry(state.finish()).or_default();
            *times += 1;
            new |= *times < SAME;
        }
        self.circles = if new { 0 } else { self.circles + 1 };
        self.misses = if well { 0 } else { self.misses + 1 };
    }

    pub fn waited(&mut self) {
        self.waits += 1;
        if self.waits <= WAITS {
            self.circles = 0;
        }
    }

    pub fn heard(&mut self, words: &str) {
        (self.circles, self.misses) = (0, 0);
        self.seen.clear();
        self.said.push(words.to_string());
    }

    pub fn over(&self) -> bool {
        self.circles >= CIRCLES || self.misses >= MISSES
    }

    pub fn fold(&mut self, messages: &mut Vec<ChatMsg>, from: usize, most: usize) {
        let from = from.min(messages.len());
        let Some((last, before)) = messages[from..].split_last() else {
            return;
        };
        let rounds: Vec<usize> = (from..messages.len()).filter(|at| starts(&messages[*at])).collect();
        let held = before.iter().map(weight).sum::<usize>() + weight(last).min(LINE);
        if held <= most || rounds.len() <= WHOLE {
            return;
        }
        let Some(at) = from.checked_sub(1).filter(|at| matches!(messages[*at], ChatMsg::User { .. })) else {
            return;
        };
        let cut = rounds[rounds.len() - WHOLE.max(rounds.len() / 2)];
        let mut stay = Vec::new();
        let mut added = String::new();
        let old: Vec<ChatMsg> = messages.drain(from..cut).collect();
        let mut old = old.into_iter().peekable();
        while let Some(message) = old.next() {
            let ChatMsg::Assistant { tool_calls, .. } = &message else {
                if let ChatMsg::User { text, .. } = &message {
                    for said in self.said.iter().filter(|said| text.contains(said.as_str())) {
                        added.push_str("\n\n");
                        added.push_str(said);
                    }
                }
                continue;
            };
            let mut results = Vec::new();
            while let Some(result) = old.next_if(|next| matches!(next, ChatMsg::Tool { .. })) {
                results.push(result);
            }
            if tool_calls.iter().any(|call| call.name == SKILL) {
                stay.push(message);
                stay.append(&mut results);
                continue;
            }
            for (call, result) in tool_calls.iter().zip(&results) {
                if let ChatMsg::Tool { content, .. } = result {
                    let asked = line(&call.arguments.to_string());
                    let whole = kept_at(content).map_or_else(String::new, |path| format!(" [all of it: {path}]"));
                    self.done.push(format!("- {} {asked}: {}{whole}", call.name, line(content)));
                }
            }
        }
        messages.splice(from..from, stay);
        if let ChatMsg::User { text, .. } = &mut messages[at] {
            let asked = self.asked.get_or_insert_with(|| text.clone());
            asked.push_str(&added);
            let skipped = self.done.len().saturating_sub(LINES);
            let first = if skipped > 0 { format!("- {skipped} earlier steps\n") } else { String::new() };
            *text = format!(
                "{asked}\n\n[Orryn's own note: these steps were already done for this, the oldest first. Go on from there.\n{first}{}]",
                self.done[skipped..].join("\n")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn round(name: &str, arguments: serde_json::Value, content: &str) -> (Vec<ToolCallRecord>, Vec<ChatMsg>) {
        let call = ToolCallRecord { id: "one".into(), name: name.into(), arguments };
        let result = ChatMsg::Tool { call_id: "one".into(), name: name.into(), content: content.into() };
        (vec![call], vec![result])
    }

    #[test]
    fn a_task_that_keeps_moving_is_never_stopped() {
        let mut pace = Pace::default();
        for step in 0..500 {
            let (calls, results) = round("control", json!({ "steps": [format!("tap {step}")] }), "The screen changed");
            pace.went(&calls, &results, None, true);
            assert!(!pace.over(), "stopped at step {step}");
        }
    }

    #[test]
    fn two_steps_that_take_turns_without_a_new_result_are_a_circle() {
        let mut pace = Pace::default();
        let mut steps = 0;
        while !pace.over() {
            let what = if steps % 2 == 0 { "open the menu" } else { "close the menu" };
            let (calls, results) = round("control", json!({ "steps": [what] }), what);
            pace.went(&calls, &results, None, true);
            steps += 1;
            assert!(steps < 12, "the circle was not seen");
        }
        assert!(steps > 5);
    }

    #[test]
    fn what_the_user_adds_stays_when_older_steps_are_folded() {
        let mut pace = Pace::default();
        let mut messages = vec![ChatMsg::user("Tidy my notes")];
        for step in 0..40 {
            let (calls, results) = round("read_file", json!({ "path": format!("{step}.txt") }), &"words ".repeat(400));
            pace.went(&calls, &results, None, true);
            messages.push(ChatMsg::Assistant { thought: String::new(), content: String::new(), tool_calls: calls });
            messages.extend(results);
            if step == 3 {
                pace.heard("Leave the shopping list alone");
                messages.push(ChatMsg::user("Leave the shopping list alone"));
            }
        }
        let before = messages.len();
        pace.fold(&mut messages, 1, 6_000);
        assert!(messages.len() < before);
        let users: Vec<&str> = messages.iter().filter_map(|message| match message { ChatMsg::User { text, .. } => Some(text.as_str()), _ => None }).collect();
        assert!(users.iter().any(|text| text.contains("Tidy my notes")) && users.iter().any(|text| text.contains("shopping list")), "{users:?}");
    }

    #[test]
    fn a_picture_that_changes_counts_as_a_new_result() {
        let mut pace = Pace::default();
        for frame in 0..200u32 {
            let (calls, results) = round("control", json!({ "steps": ["press space"] }), "A game");
            pace.went(&calls, &results, Some(&frame.to_le_bytes()), true);
            assert!(!pace.over());
        }
    }

    #[test]
    fn steps_that_all_fail_end_even_when_each_one_is_different() {
        let mut pace = Pace::default();
        for step in 0..MISSES {
            assert!(!pace.over());
            let (calls, results) = round("run_command", json!({ "command": format!("try {step}") }), &format!("No {step}"));
            pace.went(&calls, &results, None, false);
        }
        assert!(pace.over());
    }

    #[test]
    fn a_long_task_folds_its_old_steps_into_lines_and_keeps_skills_and_the_newest_steps() {
        let mut messages = vec![ChatMsg::user("Do all of it")];
        let mut pace = Pace::default();
        let add = |messages: &mut Vec<ChatMsg>, name: &str, step: usize| {
            let id = format!("call_{step}");
            messages.push(ChatMsg::Assistant {
                thought: String::new(),
                content: String::new(),
                tool_calls: vec![ToolCallRecord { id: id.clone(), name: name.into(), arguments: json!({ "at": step }) }],
            });
            let content = format!("Result {step}. {}", "word ".repeat(60));
            messages.push(ChatMsg::Tool { call_id: id, name: name.into(), content });
        };
        add(&mut messages, SKILL, 0);
        for step in 1..200 {
            add(&mut messages, "device_info", step);
            pace.fold(&mut messages, 1, 6_000);
            assert!(messages.iter().skip(1).map(weight).sum::<usize>() < 8_000);
        }
        let ChatMsg::User { text, .. } = &messages[0] else { panic!("the request is gone") };
        assert!(text.starts_with("Do all of it\n\n[") && text.contains("earlier steps") && text.contains("Result 150."), "{text}");
        assert_eq!(text.matches("Orryn's own note").count(), 1);
        assert!(matches!(&messages[2], ChatMsg::Tool { name, .. } if name == SKILL));
        assert!(matches!(messages.last(), Some(ChatMsg::Tool { content, .. }) if content.starts_with("Result 199.")));
        for pair in messages[1..].chunks(2) {
            let (ChatMsg::Assistant { tool_calls, .. }, ChatMsg::Tool { call_id, .. }) = (&pair[0], &pair[1]) else {
                panic!("a call lost its result");
            };
            assert_eq!(&tool_calls[0].id, call_id);
        }
    }
}
