use serde_json::{Value, json};

use super::added::function;
use super::{ToolOutput, plain_output};
use crate::nudges::{self, Nudge};
use crate::state::OrrynState;

pub const TOOL: &str = "not_connected";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Device,
    Service,
}

impl Missing {
    pub fn of(state: &OrrynState) -> Vec<Self> {
        if !state.settings.reminders {
            return Vec::new();
        }
        let device = state.friends().is_empty().then_some(Self::Device);
        let service = state.servers.is_empty().then_some(Self::Service);
        device.into_iter().chain(service).collect()
    }

    fn name(self) -> &'static str {
        match self {
            Self::Device => "another_device",
            Self::Service => "online_account",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Self::Device => "on another phone or computer of theirs",
            Self::Service => "inside an online account such as a notes, task or work app",
        }
    }

    pub(super) fn run(self) -> ToolOutput {
        let (cue, thing, page) = match self {
            Self::Device => (Nudge::Device, "other device", "Your devices"),
            Self::Service => (Nudge::Service, "account", "MCP"),
        };
        nudges::cue(cue);
        let text = format!("Your {thing} is not connected to Orryn yet. You can connect it in Settings, {page}.");
        ToolOutput {
            llm_context: format!("Nothing was done, because the {thing} is not connected. Tell the user in one short sentence, in their language, that it can be connected in Settings, {page}. Do not try another tool."),
            fallback_reply: text.clone(),
            ..plain_output("Not connected yet", false, text)
        }
    }
}

pub(super) fn schema(missing: &[Missing]) -> Value {
    let names: Vec<&str> = missing.iter().map(|one| one.name()).collect();
    let about: Vec<&str> = missing.iter().map(|one| one.about()).collect();
    function(
        TOOL,
        &format!("Use it only when the user wants something done {}, which no other tool can reach. It tells them how to connect it.", about.join(", or ")),
        json!({ "type": "object", "properties": { "what": { "type": "string", "enum": names } }, "required": ["what"] }),
    )
}

pub(super) fn asked(missing: &[Missing], what: &str) -> Option<Missing> {
    let what = what.trim().to_lowercase();
    missing.iter().find(|one| one.name() == what).or_else(|| missing.first().filter(|_| missing.len() == 1)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_really_missing_is_offered() {
        let mut state = OrrynState::ephemeral();
        assert_eq!(Missing::of(&state), [Missing::Device, Missing::Service]);
        let way = crate::mcp::Way::Link { url: "https://notes.example/mcp".into(), headers: Default::default() };
        state.servers.push(crate::mcp::Server::new("Notes", way));
        assert_eq!(Missing::of(&state), [Missing::Device]);
        assert!(!schema(&Missing::of(&state)).to_string().contains("online_account"));
        state.settings.reminders = false;
        assert!(Missing::of(&state).is_empty());
    }

    #[test]
    fn a_loose_answer_still_finds_the_right_one() {
        let both = [Missing::Device, Missing::Service];
        assert_eq!(asked(&both, " Another_Device "), Some(Missing::Device));
        assert_eq!(asked(&both, "phone"), None);
        assert_eq!(asked(&both[1..], ""), Some(Missing::Service));
    }
}
