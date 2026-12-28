use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::{KEPT_CHATS, OrrynState, pictures, storage, write_vault};
use crate::link::things::{Entry, Grave, Index, Key, Kind, Thing, Tie, print};

const GRAVES: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brought {
    Full,
    Whole,
    Mixed,
}

impl OrrynState {
    pub fn in_step(&self) -> bool {
        self.devices.iter().any(|device| device.sync) || self.clouds.iter().any(|account| account.sync)
    }

    pub fn sealed(&self) -> bool {
        self.memories_locked || self.sessions_locked || self.projects_locked
    }

    pub fn thing(&self, key: &Key) -> Option<Thing> {
        match key.kind {
            Kind::Chat => self.sessions.iter().find(|one| one.id == key.id).cloned().map(Thing::Chat),
            Kind::Memory => self.memories.iter().find(|one| one.id == key.id).cloned().map(Thing::Memory),
            Kind::Project => self.projects.iter().find(|one| one.id == key.id).cloned().map(Thing::Project),
        }
    }

    pub fn entry(&self, key: &Key) -> Option<Entry> {
        let entry = |print, at, loose, busy| Entry { key: key.clone(), print, at, loose, busy };
        match key.kind {
            Kind::Chat => self.sessions.iter().find(|one| one.id == key.id).map(|one| {
                let busy = one.messages.iter().any(|message| message.unfinished.is_some());
                entry(print(one), one.updated_at, !one.kept(), busy || crate::background::find(&one.id).is_some())
            }),
            Kind::Memory => {
                self.memories.iter().find(|one| one.id == key.id).map(|one| entry(print(one), one.created_at, false, false))
            }
            Kind::Project => {
                self.projects.iter().find(|one| one.id == key.id).map(|one| entry(print(one), one.updated_at, false, false))
            }
        }
    }

    pub fn keys(&self) -> Vec<Key> {
        let chats = self.sessions.iter().map(|one| Key::new(Kind::Chat, &one.id));
        let memories = self.memories.iter().map(|one| Key::new(Kind::Memory, &one.id));
        let projects = self.projects.iter().map(|one| Key::new(Kind::Project, &one.id));
        chats.chain(memories).chain(projects).collect()
    }

    pub fn index(state: &super::SharedState) -> Index {
        let keys = state.read().keys();
        let entries: Vec<Entry> = keys.iter().filter_map(|key| state.read().entry(key)).collect();
        let state = state.read();
        let here: BTreeSet<Key> = state.keys().into_iter().collect();
        let gone = state.graves.iter().map(|grave| &grave.key).filter(|key| !here.contains(key)).cloned().collect();
        Index { entries, gone, room: state.room() }
    }

    pub fn room(&self) -> usize {
        KEPT_CHATS.saturating_sub(self.sessions.iter().filter(|session| !session.kept()).count())
    }

    pub fn has_picture(&self, id: &str) -> bool {
        self.sessions.iter().flat_map(pictures).any(|picture| picture.id == id && !picture.bytes.is_empty())
            || !self.ephemeral && storage::picture_path(&crate::paths::data_dir(), id).exists()
    }

    pub fn bring(&mut self, thing: Thing) -> Brought {
        let id = thing.key().id;
        match thing {
            Thing::Chat(one) => {
                let full = !one.kept() && self.room() == 0;
                match self.sessions.iter_mut().find(|known| known.id == id) {
                    Some(known) => *known = one,
                    None if full => return Brought::Full,
                    None => self.sessions.push(one),
                }
                self.sessions.sort_by_key(|one| Reverse(one.updated_at));
                self.brought.push(id);
            }
            Thing::Memory(one) => {
                let twin = self.memories.iter().find(|known| known.id != id && known.text == one.text);
                if let Some(twin) = twin.map(|twin| twin.id.clone()) {
                    self.lose(&Key::new(Kind::Memory, &twin));
                }
                self.memories.retain(|known| known.id != id);
                self.memories.push(one);
                self.memories.sort_by_key(|one| Reverse(one.created_at));
            }
            Thing::Project(mut one) => {
                let same = |name: &str| name.to_lowercase() == one.name.to_lowercase();
                let twin = self.projects.iter().find(|known| known.id != id && same(&known.name)).cloned();
                let known = self.projects.iter().position(|known| known.id == id);
                let before = known.map(|at| self.projects.remove(at).name);
                for old in before.iter().chain(twin.as_ref().map(|twin| &twin.name)).filter(|old| **old != one.name) {
                    for session in self.sessions.iter_mut().filter(|session| session.folder.as_ref() == Some(old)) {
                        session.folder = Some(one.name.clone());
                    }
                }
                let mixed = twin.is_some_and(|twin| {
                    self.lose(&Key::new(Kind::Project, &twin.id));
                    let whole = one.clone();
                    one.absorb(twin);
                    one != whole
                });
                self.projects.push(one);
                if mixed {
                    return Brought::Mixed;
                }
            }
        }
        Brought::Whole
    }

    pub fn lose(&mut self, key: &Key) {
        match key.kind {
            Kind::Chat => {
                self.sessions.retain(|one| one.id != key.id);
                self.brought.push(key.id.clone());
            }
            Kind::Memory => self.memories.retain(|one| one.id != key.id),
            Kind::Project => self.projects.retain(|one| one.id != key.id),
        }
        self.bury(key.kind, &key.id);
    }

    pub fn settle(&mut self, kinds: &BTreeSet<Kind>) {
        if kinds.contains(&Kind::Memory) {
            let _ = self.save_memories();
        }
        if kinds.contains(&Kind::Project) {
            self.write_projects();
        }
        if kinds.contains(&Kind::Chat) || kinds.contains(&Kind::Project) {
            self.save_sessions();
        }
    }

    pub(super) fn bury(&mut self, kind: Kind, id: &str) {
        if !self.in_step() {
            return;
        }
        let key = Key::new(kind, id);
        self.graves.retain(|grave| grave.key != key);
        self.graves.push(Grave { key, at: chrono::Utc::now().timestamp() });
        let over = self.graves.len().saturating_sub(GRAVES);
        self.graves.drain(..over);
        self.write_graves();
    }

    pub fn ties_with(&self, with: &str) -> Vec<Tie> {
        self.ties.iter().filter(|tie| tie.with == with).cloned().collect()
    }

    pub fn tie(&mut self, with: &str, found: impl IntoIterator<Item = (Key, Option<(String, String)>)>) {
        for (key, prints) in found {
            self.ties.retain(|tie| tie.with != with || tie.key != key);
            self.ties.extend(prints.map(|(mine, theirs)| Tie { with: with.to_string(), key, mine, theirs }));
        }
        self.write_ties();
    }

    pub(super) fn out_of_step(&mut self) {
        let before = (self.ties.len(), self.graves.len());
        let with: Vec<String> = self.clouds.iter().filter(|account| account.sync).map(|account| account.id.clone()).collect();
        self.ties.retain(|tie| with.contains(&tie.with));
        if !self.in_step() {
            self.graves.clear();
        }
        if before.0 != self.ties.len() {
            self.write_ties();
        }
        if before.1 != self.graves.len() {
            self.write_graves();
        }
    }

    fn write_ties(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::TIES_ENC, &self.ties);
            self.note_save(&result);
        }
    }

    fn write_graves(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::GRAVES_ENC, &self.graves);
            self.note_save(&result);
        }
    }
}
