use serde::{Deserialize, Serialize};

use super::{ChatSession, Key, Kind, OrrynState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reach {
    Memories,
    Web,
    Files,
}

impl Reach {
    pub const ALL: [Self; 3] = [Self::Memories, Self::Web, Self::Files];

    pub fn title(self) -> &'static str {
        match self {
            Self::Memories => "My memories",
            Self::Web => "The web",
            Self::Files => "My files",
        }
    }
}

impl OrrynState {
    pub fn shut(&self, chat: &str, reach: Reach) -> bool {
        self.sessions.iter().any(|session| session.id == chat && session.off.contains(&reach))
    }

    pub fn let_reach(&mut self, chat: &str, reach: Reach, may: bool) {
        self.change_session(chat, |session| {
            if may { session.off.remove(&reach) } else { session.off.insert(reach) };
        });
    }

    pub fn take_session(&mut self, id: &str) -> Option<ChatSession> {
        let session = self.sessions.iter().find(|session| session.id == id).cloned()?;
        self.lose(&Key::new(Kind::Chat, id));
        self.save_sessions();
        Some(session)
    }

    pub fn return_session(&mut self, session: ChatSession) {
        self.unbury(Kind::Chat, &session.id);
        let at = self.sessions.iter().position(|one| one.updated_at <= session.updated_at).unwrap_or(self.sessions.len());
        self.sessions.insert(at, session);
        self.save_sessions();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> OrrynState {
        let mut state = OrrynState::ephemeral();
        state.sessions = [("new", 30), ("middle", 20), ("old", 10)].map(|(id, updated_at)| ChatSession { id: id.into(), updated_at, ..ChatSession::default() }).to_vec();
        state
    }

    #[test]
    fn a_chat_keeps_what_it_may_not_use() {
        let mut state = state();
        state.let_reach("middle", Reach::Web, false);
        assert!(state.shut("middle", Reach::Web) && !state.shut("middle", Reach::Files) && !state.shut("old", Reach::Web));
        let text = serde_json::to_string(&state.sessions[1]).unwrap();
        assert!(serde_json::from_str::<ChatSession>(&text).unwrap().off.contains(&Reach::Web));
        state.upsert_session(ChatSession { id: "middle".into(), ..ChatSession::default() });
        assert!(state.shut("middle", Reach::Web));
        state.let_reach("middle", Reach::Web, true);
        assert!(!state.shut("middle", Reach::Web));
    }

    #[test]
    fn a_deleted_chat_comes_back_where_it_was() {
        let mut state = state();
        let taken = state.take_session("middle").unwrap();
        assert_eq!(state.sessions.len(), 2);
        state.return_session(taken);
        assert_eq!(state.sessions.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["new", "middle", "old"]);
        assert!(state.take_session("gone").is_none());
    }
}
