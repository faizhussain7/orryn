use super::*;

impl Chat {
    pub fn branch(&mut self, id: u64, state: &SharedState) -> Option<String> {
        let at = self.messages.iter().position(|message| message.id == id)?;
        if self.pending() {
            return None;
        }
        self.persist(state);
        let (project, saved) = {
            let state = state.read();
            let saved = state.sessions.iter().find(|session| session.id == self.session_id).map(|session| session.title.clone());
            (self.place(&state), saved)
        };
        let from = self.session_id.clone();
        let first = match (saved, self.parted.take()) {
            (None, Some(first)) => first,
            (title, _) => Parted { chat: from.clone(), title: title.unwrap_or_default(), at: 0 },
        };
        let mut messages = std::mem::take(&mut self.messages);
        let asked = messages[at].user;
        let rest = messages.split_off(if asked { at } else { at + 1 });
        self.clear();
        self.project = project;
        self.parted = messages.last().map(|last| Parted { at: last.id, ..first });
        self.next_id = messages.last().map_or(0, |last| last.id) + 1;
        self.messages = messages;
        self.end_trials();
        crate::bench::branch(&from, &self.session_id);
        let words = rest.into_iter().next().filter(|_| asked)?;
        self.photos = photo::shown(&words.blocks).cloned().collect();
        Some(words.body)
    }

    pub fn parting(&self) -> Option<(u64, &Parted)> {
        let first = self.parted.as_ref()?;
        let last = self.messages.iter().rev().find(|message| message.id <= first.at)?;
        Some((last.id, first))
    }

    pub(super) fn first_words(&self, state: &SharedState) -> Option<&str> {
        let asked = |since: u64| {
            let mut asked = self.messages.iter().filter(|message| message.user && message.id > since);
            asked.find_map(|message| Some(message.body.trim()).filter(|words| !words.is_empty()))
        };
        let Some(first) = &self.parted else {
            return asked(0);
        };
        let known = || state.read().sessions.iter().any(|session| session.id == self.session_id);
        asked(first.at).or_else(|| asked(0).filter(|_| known()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::OrrynState;

    fn chat(state: &SharedState) -> Chat {
        let mut chat = Chat::default();
        chat.clear();
        for words in ["Plan a trip", "To Rome", "Three days", "Day one is the Forum"] {
            let id = chat.next_id;
            chat.messages.push(Message { id, user: id % 2 == 1, body: words.into(), ..Message::default() });
            chat.next_id += 1;
        }
        chat.persist(state);
        chat
    }

    fn state() -> SharedState {
        Arc::new(parking_lot::RwLock::new(OrrynState::ephemeral()))
    }

    fn titles(state: &SharedState) -> Vec<String> {
        state.read().sessions.iter().map(|session| session.title.clone()).collect()
    }

    fn say(chat: &mut Chat, words: &str, state: &SharedState) {
        chat.messages.push(Message { id: chat.next_id, user: true, body: words.into(), ..Message::default() });
        chat.next_id += 1;
        chat.persist(state);
    }

    #[test]
    fn a_new_direction_starts_at_a_reply_and_leaves_the_first_chat_as_it_was() {
        let state = state();
        let mut chat = chat(&state);
        let first = chat.session_id.clone();
        state.write().file_session(&first, Some("Travel"));
        assert_eq!(chat.branch(2, &state), None);
        assert_ne!(chat.session_id, first);
        assert_eq!(chat.messages.iter().map(|message| message.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(titles(&state), ["Plan a trip"]);
        say(&mut chat, "Make it five days", &state);
        assert_eq!(titles(&state), ["Make it five days", "Plan a trip"]);
        {
            let state = state.read();
            let (new, old) = (&state.sessions[0], &state.sessions[1]);
            assert_eq!((new.messages.len(), old.messages.len()), (3, 4));
            assert_eq!(new.folder.as_deref(), Some("Travel"));
            assert_eq!(new.parted, Some(Parted { chat: first.clone(), title: "Plan a trip".into(), at: 2 }));
        }
        let new = chat.session_id.clone();
        chat.open_session(&first, &state);
        assert!(chat.parting().is_none() && chat.messages.len() == 4);
        chat.open_session(&new, &state);
        assert_eq!(chat.parting().map(|(id, first)| (id, first.title.as_str())), Some((2, "Plan a trip")));
    }

    #[test]
    fn from_your_own_message_its_words_come_back_to_be_changed() {
        let state = state();
        let mut one = chat(&state);
        assert_eq!(one.branch(3, &state).as_deref(), Some("Three days"));
        assert_eq!((one.messages.len(), one.next_id), (2, 3));
        let mut two = chat(&state);
        assert_eq!(two.branch(1, &state).as_deref(), Some("Plan a trip"));
        assert!(two.messages.is_empty() && two.parted.is_none());
    }

    #[test]
    fn a_direction_from_an_unused_direction_keeps_the_real_first_chat() {
        let state = state();
        let mut chat = chat(&state);
        let first = chat.session_id.clone();
        chat.branch(4, &state);
        chat.branch(2, &state);
        assert_eq!(chat.parted, Some(Parted { chat: first, title: "Plan a trip".into(), at: 2 }));
        assert_eq!(state.read().sessions.len(), 1);
    }

    #[test]
    fn the_workbench_goes_along_and_later_changes_stay_apart() {
        let state = state();
        let mut chat = chat(&state);
        let first = chat.session_id.clone();
        let write = |chat: &str, name: &str, words: &str| {
            let _here = crate::bench::of(Some(chat), false);
            crate::files::write(&format!("@bench/{name}"), words).unwrap();
        };
        let read = |chat: &str, name: &str| {
            let _here = crate::bench::of(Some(chat), false);
            crate::files::read_whole(&format!("@bench/{name}")).map(|text| text.body).ok()
        };
        write(&first, "draft.txt", "one");
        write(&first, "copies/site/a.txt", "try");
        chat.messages[1].blocks.push(UiBlock::Trial { name: "site".into(), from: "Documents/site".into(), files: Vec::new(), over: false });
        chat.branch(2, &state);
        write(&chat.session_id, "draft.txt", "two");
        assert_eq!((read(&first, "draft.txt").as_deref(), read(&chat.session_id, "draft.txt").as_deref()), (Some("one"), Some("two")));
        assert_eq!((read(&first, "copies/site/a.txt").as_deref(), read(&chat.session_id, "copies/site/a.txt")), (Some("try"), None));
        assert!(matches!(chat.messages[1].blocks[0], UiBlock::Trial { over: true, .. }));
        crate::bench::clear(&first);
        crate::bench::clear(&chat.session_id);
    }
}
