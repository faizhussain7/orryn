use std::hash::{DefaultHasher, Hash, Hasher};

use super::*;

const SOON: Duration = Duration::from_secs(8);
const DONE: &str = "You already did this and have its result above. Use that result, or take a different step.";
const TOO_SOON: &str = "You did this a moment ago and have its result above. If you are waiting for something to change, wait first: give command_output a wait for a command that is running, or run the command sleep 20. Then look again.";
pub(super) const UNCHANGED: &str = "Nothing has changed since you last did this. Its result is above.";
const WAITED: Duration = Duration::from_secs(4);

struct Once {
    at: Instant,
    gave: Option<u64>,
}

#[derive(Default)]
pub(super) struct Seen(HashMap<String, Once>);

fn mark(text: &str) -> u64 {
    let mut state = DefaultHasher::new();
    text.hash(&mut state);
    state.finish()
}

fn may_differ(call: &ToolCall) -> bool {
    match call {
        ToolCall::RunCommand { command, .. } => tools::may_differ(command),
        ToolCall::Service(one) => one.reads,
        ToolCall::CommandOutput(_) => true,
        _ => call.only_looks() && !matches!(call, ToolCall::ListMemories | ToolCall::SearchChats { .. }),
    }
}

fn holds(messages: &[ChatMsg], gave: u64) -> bool {
    messages.iter().any(|message| matches!(message, ChatMsg::Tool { content, .. } if mark(content) == gave))
}

pub(super) fn waited(call: &ToolCall, took: Duration) -> bool {
    took >= WAITED && matches!(call, ToolCall::RunCommand { .. } | ToolCall::CommandOutput(_))
}

impl Seen {
    pub fn refuses(&mut self, key: &str, call: &ToolCall, messages: &[ChatMsg]) -> Option<&'static str> {
        let now = Instant::now();
        let Some(once) = self.0.get_mut(key) else {
            self.0.insert(key.to_string(), Once { at: now, gave: None });
            return None;
        };
        let differs = may_differ(call);
        let gone = once.gave.is_some_and(|gave| !holds(messages, gave));
        if differs && (gone || once.at.elapsed() >= SOON) {
            once.at = now;
            return None;
        }
        Some(if differs { TOO_SOON } else { DONE })
    }

    pub fn gave(&mut self, key: &str, content: &str, messages: &[ChatMsg]) -> bool {
        let gave = mark(content);
        let Some(once) = self.0.get_mut(key) else {
            return false;
        };
        let same = once.gave.replace(gave) == Some(gave);
        same && holds(messages, gave)
    }

    pub fn only(&mut self, key: &str) {
        self.0.retain(|known, _| known == key);
        self.0.entry(key.to_string()).or_insert_with(|| Once { at: Instant::now(), gave: None });
    }

    pub fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }

    pub fn keep(&mut self, stays: impl Fn(&str) -> bool) {
        self.0.retain(|known, _| stays(known));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(seen: &mut Seen, key: &str) {
        if let Some(once) = seen.0.get_mut(key) {
            once.at = Instant::now().checked_sub(SOON).unwrap_or(once.at);
        }
    }

    fn result(content: &str) -> Vec<ChatMsg> {
        vec![ChatMsg::Tool { call_id: "one".into(), name: "read_file".into(), content: content.into() }]
    }

    #[test]
    fn a_thing_that_can_change_may_be_looked_at_again_after_a_while() {
        let call = ToolCall::ReadFile { path: "log.txt".into(), part: 0 };
        let mut seen = Seen::default();
        assert!(seen.refuses("read", &call, &[]).is_none());
        assert!(!seen.gave("read", "one line", &[]));
        let messages = result("one line");
        assert_eq!(seen.refuses("read", &call, &messages), Some(TOO_SOON));
        past(&mut seen, "read");
        assert!(seen.refuses("read", &call, &messages).is_none());
        assert!(seen.gave("read", "one line", &messages));
        past(&mut seen, "read");
        assert!(seen.refuses("read", &call, &messages).is_none());
        assert!(!seen.gave("read", "two lines", &messages));
    }

    #[test]
    fn a_result_that_is_no_longer_in_view_can_be_fetched_at_once() {
        let call = ToolCall::ListFolder { path: "Documents".into() };
        let mut seen = Seen::default();
        seen.refuses("list", &call, &[]);
        seen.gave("list", "a.txt", &[]);
        assert!(seen.refuses("list", &call, &result("something else")).is_none());
    }

    #[test]
    fn an_action_is_not_repeated_by_waiting() {
        let calls = [
            ToolCall::WriteFile { path: "a.txt".into(), text: "a".into() },
            ToolCall::RunCommand { command: "git push".into(), folder: String::new(), background: false },
            ToolCall::RunCommand { command: "python3 send.py".into(), folder: String::new(), background: false },
        ];
        for call in calls {
            let mut seen = Seen::default();
            assert!(seen.refuses("act", &call, &[]).is_none());
            seen.gave("act", "Done", &[]);
            past(&mut seen, "act");
            assert_eq!(seen.refuses("act", &call, &[]), Some(DONE), "{call:?}");
        }
        let safe = ToolCall::RunCommand { command: "sleep 20".into(), folder: String::new(), background: false };
        let mut seen = Seen::default();
        seen.refuses("wait", &safe, &[]);
        past(&mut seen, "wait");
        assert!(seen.refuses("wait", &safe, &[]).is_none());
        assert!(waited(&safe, Duration::from_secs(20)) && !waited(&safe, Duration::from_secs(1)));
    }
}
