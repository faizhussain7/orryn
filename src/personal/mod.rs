pub mod about;
pub mod copies;
pub mod dates;
pub mod desk;
pub mod expiry;
pub mod intake;
pub mod links;
pub mod names;
pub mod papers;
pub mod scan;
mod zone;

use std::path::Path;
use std::sync::Arc;

use crate::crypto::VaultKey;
use crate::storage;

use about::ME;
pub use about::{Person, Profile};
pub use papers::{Copy, Document, Owner, Sort};

const PHOTO: &str = "Photo";

#[derive(Debug, Clone, Default)]
pub struct Personal {
    pub profile: Profile,
    pub people: Vec<Person>,
    pub papers: Vec<Document>,
    pub locked: bool,
}

impl Personal {
    pub fn load(dir: &Path, key: &Result<VaultKey, String>) -> (Self, Option<String>) {
        let profile = storage::load_vault::<Profile>(dir, storage::PROFILE_ENC, storage::PROFILE_PLAIN, key);
        let people = storage::load_vault::<Person>(dir, storage::PEOPLE_ENC, storage::PEOPLE_PLAIN, key);
        let papers = storage::load_vault::<Document>(dir, storage::PAPERS_ENC, storage::PAPERS_PLAIN, key);
        let personal = Self {
            locked: profile.locked || people.locked || papers.locked,
            profile: profile.items.into_iter().next().unwrap_or_default(),
            people: people.items,
            papers: papers.items,
        };
        (personal, profile.warning.or(people.warning).or(papers.warning))
    }

    pub fn kept(&self, title: &str) -> Option<&Document> {
        let found = self.titles().into_iter().find(|(_, known)| known == title)?;
        self.paper(&found.0)
    }

    pub fn empty(&self) -> bool {
        self.profile.empty() && self.people.is_empty() && self.papers.is_empty()
    }

    pub fn person(&self, id: &str) -> Option<&Person> {
        self.people.iter().find(|one| one.id == id)
    }

    pub fn paper(&self, id: &str) -> Option<&Document> {
        self.papers.iter().find(|one| one.id == id)
    }

    pub fn owner<'a>(&'a self, paper: &'a Document) -> Option<&'a str> {
        let owner = paper.owner.as_ref()?;
        Some(self.person(&owner.id).map_or(&owner.name, |person| &person.name))
    }

    pub fn whose(&self, name: &str) -> Option<Owner> {
        let seen = names::parts(name);
        let shared = |known: &[&String]| known.iter().map(|text| names::parts(text).intersection(&seen).count()).max().unwrap_or(0);
        let mine = shared(&[&self.profile.name, &self.profile.written]);
        let theirs = self.people.iter().map(|one| (shared(&[&one.name, &one.written]), one));
        let (best, person) = theirs.max_by_key(|(score, _)| *score)?;
        (best > mine).then(|| person.into())
    }

    pub fn names(&self) -> Vec<String> {
        let mine = [&self.profile.name, &self.profile.written];
        let theirs = self.people.iter().flat_map(|one| [&one.name, &one.written]);
        mine.into_iter().chain(theirs).filter(|name| !name.is_empty()).cloned().collect()
    }

    pub fn title(&self, paper: &Document) -> String {
        match self.owner(paper) {
            Some(name) => format!("{} ({name})", paper.title()),
            None => paper.title(),
        }
    }

    pub fn titles(&self) -> Vec<(String, String)> {
        apart(self.papers.iter().map(|paper| (&paper.id, self.title(paper))))
    }

    pub fn photos(&self) -> Vec<(String, String)> {
        let me = ME.to_string();
        let mine = (!self.profile.photo.is_empty()).then(|| (&me, PHOTO.to_string()));
        let theirs = self.people.iter().filter(|one| !one.photo.is_empty()).map(|one| (&one.id, format!("{PHOTO} ({})", one.name)));
        apart(mine.into_iter().chain(theirs))
    }

    pub fn photo(&self, id: &str) -> Option<(String, Arc<[u8]>)> {
        let (name, photo) = if id == ME {
            (&self.profile.name, &self.profile.photo)
        } else {
            self.person(id).map(|one| (&one.name, &one.photo))?
        };
        let name = if name.is_empty() { "You".into() } else { name.clone() };
        (!photo.is_empty()).then(|| (name, photo.clone()))
    }
}

fn apart<'a>(all: impl Iterator<Item = (&'a String, String)>) -> Vec<(String, String)> {
    let mut titles: Vec<(String, String)> = Vec::new();
    for (id, title) in all {
        let same = titles.iter().filter(|(_, known)| *known == title || known.starts_with(&format!("{title} #"))).count();
        let title = if same == 0 { title } else { format!("{title} #{}", same + 1) };
        titles.push((id.clone(), title));
    }
    titles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paper_goes_to_the_person_named_on_it() {
        let person = |id: &str, name: &str, written: &str| Person { id: id.into(), name: name.into(), written: written.into(), ..Person::default() };
        let personal = Personal {
            profile: Profile { name: "Sara Khan".into(), written: "سارة خان".into(), ..Profile::default() },
            people: vec![person("o", "Omar Khan", "عمر خان"), person("l", "Lina Haddad", "")],
            ..Personal::default()
        };
        for (name, whose) in [
            ("SARA KHAN", None),
            ("KHAN, OMAR", Some("o")),
            ("عمر خان", Some("o")),
            ("Lina M. Haddad", Some("l")),
            ("Khan", None),
            ("Someone Else", None),
            ("", None),
        ] {
            assert_eq!(personal.whose(name).map(|owner| owner.id).as_deref(), whose, "{name}");
        }
    }

    #[test]
    fn two_documents_of_one_kind_can_be_told_apart() {
        let visa = |id: &str| Document { id: id.into(), sort: Sort::Visa, ..Document::default() };
        let personal = Personal { papers: vec![visa("1"), visa("2")], ..Personal::default() };
        let titles: Vec<String> = personal.titles().into_iter().map(|(_, title)| title).collect();
        assert_eq!(titles, ["Visa", "Visa #2"]);
        assert_eq!(personal.kept("Visa #2").map(|paper| paper.id.as_str()), Some("2"));
    }

    #[test]
    fn only_people_with_a_photo_are_offered_one() {
        let person = |id: &str, name: &str, photo: &[u8]| Person { id: id.into(), name: name.into(), photo: photo.into(), ..Person::default() };
        let mut personal = Personal { people: vec![person("o", "Omar", &[1]), person("l", "Lina", &[])], ..Personal::default() };
        assert_eq!(personal.photos(), [("o".to_string(), "Photo (Omar)".to_string())]);
        personal.profile.photo = vec![2].into();
        assert_eq!(personal.photos()[0].1, "Photo");
        assert_eq!(personal.photo(ME).map(|(name, _)| name).as_deref(), Some("You"));
        assert!(personal.photo("l").is_none() && personal.photo("x").is_none());
    }
}
