use std::sync::Arc;

use super::{OrrynState, storage, write_vault};
use crate::crypto::VaultKey;
use crate::link::things::{Key, Kind};
use crate::paths;
use crate::personal::about::ME;
use crate::personal::{Copy, Document, Person, Personal, Profile, copies, expiry};

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn put<T>(all: &mut Vec<T>, one: T, same: impl Fn(&T) -> bool) {
    match all.iter_mut().find(|known| same(known)) {
        Some(known) => *known = one,
        None => all.push(one),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Joined {
    pub about: bool,
    pub people: usize,
    pub papers: usize,
}

impl OrrynState {
    pub fn change_profile(&mut self, change: impl FnOnce(&mut Profile)) -> Result<(), String> {
        let before = self.personal.profile.clone();
        let mut profile = before.clone();
        change(&mut profile);
        let profile = profile.tidied();
        if profile == before {
            return Ok(());
        }
        self.personal.profile = Profile { changed_at: now(), ..profile };
        if self.personal.profile.empty() {
            self.bury(Kind::About, ME);
        }
        self.write_profile()
    }

    pub fn keep_person(&mut self, person: Person) -> Result<(), String> {
        let mut person = Person { changed_at: now(), ..person.tidied() };
        if person.name.is_empty() {
            return Err("Write the name first".into());
        }
        if person.id.is_empty() {
            person.id = uuid::Uuid::new_v4().to_string();
        }
        let id = person.id.clone();
        put(&mut self.personal.people, person, |known| known.id == id);
        self.write_people()
    }

    pub fn forget_person(&mut self, id: &str) -> Result<(), String> {
        self.lose(&Key::new(Kind::Person, id));
        self.write_people()
    }

    pub fn keep_paper(&mut self, paper: Document) -> Result<String, String> {
        let mut paper = Document { changed_at: now(), ..paper.tidied() };
        if paper.id.is_empty() {
            paper.id = uuid::Uuid::new_v4().to_string();
        }
        let (id, before) = (paper.id.clone(), self.personal.papers.clone());
        put(&mut self.personal.papers, paper, |known| known.id == id);
        if let Err(problem) = self.write_papers() {
            self.personal.papers = before;
            return Err(problem);
        }
        self.heed(chrono::Local::now().date_naive());
        Ok(id)
    }

    pub fn heed(&mut self, today: chrono::NaiveDate) {
        let papers = self.personal.papers.clone();
        self.change_nudges(|nudges| {
            nudges.told.retain(|id, _| papers.iter().any(|paper| paper.id == *id));
            papers.iter().for_each(|paper| expiry::mark(&mut nudges.told, paper, today));
        });
    }

    pub fn forget_paper(&mut self, id: &str) -> Result<(), String> {
        self.lose(&Key::new(Kind::Paper, id));
        self.write_papers()
    }

    pub fn add_personal(&mut self, found: Personal) -> Result<Joined, String> {
        let mut added = Joined::default();
        if !found.profile.empty() {
            let mine = std::mem::take(&mut self.personal.profile);
            let both = mine.clone().blend(found.profile);
            added.about = Profile { changed_at: 0, ..both.clone() } != Profile { changed_at: 0, ..mine };
            self.personal.profile = both;
        }
        for person in found.people {
            let known = self.personal.people.iter().find(|one| one.id == person.id);
            if known.is_none_or(|known| known.changed_at < person.changed_at) {
                let id = person.id.clone();
                put(&mut self.personal.people, person, |one| one.id == id);
                added.people += 1;
            }
        }
        for paper in found.papers {
            let known = self.personal.papers.iter().find(|one| one.id == paper.id);
            if known.is_none_or(|known| known.changed_at < paper.changed_at) {
                let id = paper.id.clone();
                put(&mut self.personal.papers, paper, |one| one.id == id);
                added.papers += 1;
            }
        }
        if added != Joined::default() {
            self.write_profile()?;
            self.write_people()?;
            self.write_papers()?;
        }
        Ok(added)
    }

    pub fn has_copy(&self, id: &str) -> bool {
        let mut held = self.personal.papers.iter().flat_map(|paper| &paper.copies);
        held.any(|copy| copy.id == id && !copy.bytes.is_empty()) || !self.ephemeral && copies::here(&paths::data_dir(), id)
    }

    pub fn copy_of(&self, copy: &Copy) -> Result<Arc<[u8]>, String> {
        if !copy.bytes.is_empty() {
            return Ok(copy.bytes.clone());
        }
        if self.ephemeral {
            return Err("The copy of this document is not on this device".into());
        }
        copies::read(&paths::data_dir(), &copy.id, &VaultKey::load_or_create()?)
    }

    fn checked(&mut self, result: Result<(), String>) -> Result<(), String> {
        self.note_save(&result);
        result
    }

    pub(super) fn write_profile(&mut self) -> Result<(), String> {
        if self.ephemeral {
            return Ok(());
        }
        let profile = Some(&self.personal.profile).filter(|profile| !profile.empty());
        let result = write_vault(self.personal.locked, storage::PROFILE_ENC, profile.as_slice());
        self.checked(result)
    }

    pub(super) fn write_people(&mut self) -> Result<(), String> {
        if self.ephemeral {
            return Ok(());
        }
        let result = write_vault(self.personal.locked, storage::PEOPLE_ENC, &self.personal.people);
        self.checked(result)
    }

    pub(super) fn write_papers(&mut self) -> Result<(), String> {
        if self.ephemeral {
            return Ok(());
        }
        let result = self.lock_papers();
        self.checked(result)
    }

    fn lock_papers(&mut self) -> Result<(), String> {
        if self.personal.locked {
            return Err("the vault is locked".into());
        }
        let dir = paths::data_dir();
        copies::save_new(&dir, &self.personal.papers, &VaultKey::load_or_create()?)?;
        write_vault(false, storage::PAPERS_ENC, &self.personal.papers)?;
        for copy in self.personal.papers.iter_mut().flat_map(|paper| &mut paper.copies) {
            copy.bytes = Arc::default();
        }
        copies::prune(&dir, &self.personal.papers);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::personal::Sort;

    fn person(name: &str) -> Person {
        Person { name: name.into(), ..Person::default() }
    }

    #[test]
    fn people_and_documents_are_added_changed_and_removed() {
        let mut state = OrrynState::ephemeral();
        assert!(state.keep_person(person("  ")).is_err());
        state.keep_person(person(" Omar   Khan ")).unwrap();
        let omar = state.personal.people[0].clone();
        assert_eq!(omar.name, "Omar Khan");
        state.keep_person(Person { relation: "brother".into(), ..omar.clone() }).unwrap();
        assert_eq!((state.personal.people.len(), state.personal.people[0].relation.as_str()), (1, "brother"));
        let paper = Document { sort: Sort::Passport, owner: Some((&omar).into()), ..Document::default() };
        let id = state.keep_paper(paper).unwrap();
        assert_eq!(state.personal.titles(), [(id.clone(), "Passport (Omar Khan)".to_string())]);
        state.forget_person(&omar.id).unwrap();
        assert!(state.personal.people.is_empty());
        assert_eq!(state.personal.titles()[0].1, "Passport (Omar Khan)", "whose it is must not be forgotten");
        state.forget_paper(&id).unwrap();
        assert!(state.personal.papers.is_empty());
    }

    #[test]
    fn the_newest_change_wins_when_a_backup_comes_back() {
        let mut state = OrrynState::ephemeral();
        state.keep_person(Person { id: "o".into(), ..person("Omar") }).unwrap();
        let old = Person { id: "o".into(), changed_at: 1, ..person("Old name") };
        let new = Person { id: "l".into(), changed_at: 1, ..person("Lina") };
        let found = Personal { people: vec![old, new], ..Personal::default() };
        assert_eq!(state.add_personal(found.clone()), Ok(Joined { people: 1, ..Joined::default() }));
        assert_eq!(state.add_personal(found), Ok(Joined::default()));
        let names: Vec<&str> = state.personal.people.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["Omar", "Lina"]);
    }
}
