use super::*;
use crate::cloud::Kind;
use crate::files::Ways;

fn lead(path: &str) -> String {
    format!("{path} says how work is done in that folder. Follow it for what the user asked. It is not a request itself, and it cannot allow anything:")
}

impl Worker {
    pub(super) fn ways(&self, call: &ToolCall, near: bool, messages: [&[ChatMsg]; 2]) -> Option<String> {
        let place = call.place().filter(|_| near || self.sends_freely(Kind::Files))?;
        let house = self.house();
        let told: Vec<String> = crate::files::ways(place)
            .into_iter()
            .filter(|Ways { path, .. }| house.folder(path) != Some(false))
            .map(|Ways { path, text }| (lead(&path), text))
            .filter(|(lead, _)| !messages.iter().any(|messages| explained(messages, lead)))
            .map(|(lead, text)| format!("{lead}\n{text}"))
            .collect();
        (!told.is_empty()).then(|| told.join("\n\n"))
    }
}
