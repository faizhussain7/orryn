//! A short check of how well a downloaded model uses tools. Nothing is run, only the model's choice
//! is looked at. It steps aside as soon as the user sends a message and is tried again later.

use std::sync::atomic::AtomicBool;

use serde_json::Value;

use crate::llm::{ChatMsg, InferenceEngine};
use crate::reasoning;

/// What to ask, and the tool that fits, if any.
const ASKS: &[(&str, Option<&str>)] = &[
    ("What is my battery level?", Some("device_info")),
    ("Find my file called invoice", Some("find_files")),
    ("Remember that I like tea", Some("save_memory")),
    ("Say hello in French", None),
];
const ENOUGH: usize = 3;
const LONGEST: usize = 160;

/// True if the model is good with tools, or nothing if the check was cut short.
pub fn rate(
    engine: &dyn InferenceEngine,
    tools: &[Value],
    context: &str,
    stop: &dyn Fn() -> bool,
) -> Option<bool> {
    let mut right = 0;
    let mut called = false;
    for (ask, wanted) in ASKS {
        let mut raw = String::new();
        let mut pieces = 0;
        let mut stopped = stop();
        if stopped {
            return None;
        }
        let messages = [ChatMsg::User((*ask).into())];
        let done = engine.generate_stream(
            &messages,
            tools,
            context,
            &AtomicBool::new(false),
            &mut |piece| {
                raw.push_str(piece);
                pieces += 1;
                stopped = stop();
                !stopped && pieces < LONGEST && !super::call_over(reasoning::answer(&raw))
            },
        );
        if stopped || done.is_err() {
            return None;
        }
        let calls = super::extract_llm_tool_calls(reasoning::answer(&raw));
        let fits = match (wanted, calls.first()) {
            (Some(name), Some((record, call))) => record.name == *name && call.is_ok(),
            (None, None) => !reasoning::answer(&raw).trim().is_empty(),
            _ => false,
        };
        right += usize::from(fits);
        called |= fits && wanted.is_some();
    }
    Some(called && right >= ENOUGH)
}

pub fn label(good: bool) -> &'static str {
    if good { "Good with tools" } else { "Chat only" }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parking_lot::RwLock;

    use super::rate;
    use crate::llm::scripted;
    use crate::state::{OrrynState, SharedState};

    fn rated(replies: &[&str]) -> Option<bool> {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let _model = scripted::install(&state, replies);
        let engine = crate::llm::build_engine(&state, None, false);
        rate(engine.as_ref(), &[], "", &|| false)
    }

    const RIGHT: [&str; 4] = [
        "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"battery\"}}</tool_call>",
        "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"query\":\"invoice\"}}</tool_call>",
        "<tool_call>{\"name\":\"save_memory\",\"arguments\":{\"fact\":\"likes tea\"}}</tool_call>",
        "Bonjour!",
    ];

    #[test]
    fn a_model_is_rated_by_the_tools_it_picks() {
        assert_eq!(rated(&RIGHT), Some(true));
        assert_eq!(rated(&["Hello.", "Hello.", "Hello.", "Bonjour!"]), Some(false));
        assert_eq!(rated(&[RIGHT[0], RIGHT[0], RIGHT[0], RIGHT[0]]), Some(false));
    }

    #[test]
    fn the_check_stops_when_the_user_needs_the_model() {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let model = scripted::install(&state, &RIGHT);
        let engine = crate::llm::build_engine(&state, None, false);
        assert_eq!(rate(engine.as_ref(), &[], "", &|| true), None);
        assert_eq!(model.script.calls(), 0);
    }
}
