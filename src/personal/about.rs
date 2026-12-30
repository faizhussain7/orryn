use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use super::links::{self, Link};
use super::Personal;

pub const ME: &str = "me";
pub const SHORT: usize = 80;
pub const LONG: usize = 300;
const PEOPLE: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub written: String,
    pub city: String,
    pub work: String,
    pub answers: String,
    #[serde(with = "packed", skip_serializing_if = "packed::nothing")]
    pub photo: Arc<[u8]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    pub changed_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub written: String,
    pub relation: String,
    #[serde(with = "packed", skip_serializing_if = "packed::nothing")]
    pub photo: Arc<[u8]>,
    pub changed_at: i64,
}

mod packed {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn nothing(bytes: &Arc<[u8]>) -> bool {
        bytes.is_empty()
    }

    pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<[u8]>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map(Into::into).map_err(serde::de::Error::custom)
    }
}

pub fn tidy(text: &str, most: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|word| word.chars().find(|c| c.is_alphanumeric()));
    words.next().into_iter().chain(words.next_back()).flat_map(char::to_uppercase).collect()
}

impl Profile {
    fn words(&self) -> [&str; 5] {
        [&self.name, &self.written, &self.city, &self.work, &self.answers]
    }

    pub fn empty(&self) -> bool {
        self.photo.is_empty() && self.links.is_empty() && self.words().iter().all(|text| text.is_empty())
    }

    pub fn tidied(self) -> Self {
        Self {
            name: tidy(&self.name, SHORT),
            written: tidy(&self.written, 2 * SHORT),
            city: tidy(&self.city, SHORT),
            work: tidy(&self.work, 2 * SHORT),
            answers: tidy(&self.answers, LONG),
            links: links::tidied(self.links),
            ..self
        }
    }

    pub fn blend(self, other: Self) -> Self {
        let (mut kept, older) = if self.changed_at >= other.changed_at { (self, other) } else { (other, self) };
        let fill = |now: &mut String, before: String| {
            if now.is_empty() {
                *now = before;
            }
        };
        fill(&mut kept.name, older.name);
        fill(&mut kept.written, older.written);
        fill(&mut kept.city, older.city);
        fill(&mut kept.work, older.work);
        fill(&mut kept.answers, older.answers);
        if kept.photo.is_empty() {
            kept.photo = older.photo;
        }
        if kept.links.is_empty() {
            kept.links = older.links;
        }
        kept
    }
}

impl Person {
    pub fn tidied(self) -> Self {
        Self {
            name: tidy(&self.name, SHORT),
            written: tidy(&self.written, 2 * SHORT),
            relation: tidy(&self.relation, SHORT),
            ..self
        }
    }

    pub fn blend(self, other: Self) -> Self {
        let (mut kept, older) = if self.changed_at > other.changed_at { (self, other) } else { (other, self) };
        if kept.photo.is_empty() {
            kept.photo = older.photo;
        }
        kept
    }

    fn line(&self) -> String {
        let mut line = self.name.clone();
        if !self.relation.is_empty() {
            line.push_str(&format!(" ({})", self.relation));
        }
        if !self.written.is_empty() {
            line.push_str(&format!(", also written {}", self.written));
        }
        line
    }
}

pub fn lines(personal: &Personal) -> String {
    let Personal { profile, people, .. } = personal;
    let mut lines: Vec<String> = Vec::new();
    for (what, text) in [
        ("Name", &profile.name),
        ("Name on documents", &profile.written),
        ("City", &profile.city),
        ("Work", &profile.work),
        ("How they like answers", &profile.answers),
    ] {
        if !text.is_empty() {
            lines.push(format!("{what}: {text}"));
        }
    }
    if !profile.links.is_empty() {
        let links: Vec<String> = profile.links.iter().map(|link| format!("{} {}", link.site.title(), link.at)).collect();
        lines.push(format!("Their own links: {}", links.join(", ")));
    }
    if !people.is_empty() {
        let people: Vec<String> = people.iter().take(PEOPLE).map(Person::line).collect();
        lines.push(format!(
            "People close to them: {}. A file or document with one of these names belongs to that person, not to the user.",
            people.join("; ")
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::super::{Document, Owner, Sort};
    use super::*;

    fn sample() -> Personal {
        Personal {
            profile: Profile {
                name: "Sara Khan".into(),
                written: "سارة خان".into(),
                answers: "Short".into(),
                changed_at: 5,
                ..Profile::default()
            },
            people: vec![Person { id: "o".into(), name: "Omar Khan".into(), relation: "brother".into(), ..Person::default() }],
            papers: vec![
                Document { id: "1".into(), sort: Sort::Passport, number: "X1234567".into(), ..Document::default() },
                Document {
                    id: "2".into(),
                    sort: Sort::Passport,
                    owner: Some(Owner { id: "o".into(), name: "Omar".into() }),
                    number: "Y7654321".into(),
                    ..Document::default()
                },
            ],
            locked: false,
        }
    }

    #[test]
    fn the_model_gets_names_but_never_a_number() {
        let text = lines(&sample());
        for part in ["Name: Sara Khan", "سارة خان", "Omar Khan (brother)"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("X1234567") && !text.contains("Y7654321") && !text.contains("City"), "{text}");
        assert_eq!(lines(&Personal::default()), "");
    }

    #[test]
    fn two_changed_profiles_keep_the_newest_words_and_fill_the_gaps() {
        let here = Profile { name: "Sara".into(), city: "Rome".into(), changed_at: 1, ..Profile::default() };
        let there = Profile { name: "Sara Khan".into(), work: "Nurse".into(), changed_at: 2, ..Profile::default() };
        let one = here.clone().blend(there.clone());
        assert_eq!((one.name.as_str(), one.city.as_str(), one.work.as_str()), ("Sara Khan", "Rome", "Nurse"));
        assert_eq!(one, there.blend(here));
    }

    #[test]
    fn a_photo_survives_the_vault_and_old_files_open() {
        let whole = Profile { photo: vec![1, 2, 250].into(), ..Profile::default() };
        let text = serde_json::to_string(&whole).unwrap();
        assert_eq!(serde_json::from_str::<Profile>(&text).unwrap(), whole);
        assert_eq!(serde_json::from_str::<Profile>("{}").unwrap(), Profile::default());
        let omar = Person { name: "Omar".into(), photo: vec![7, 8].into(), ..Person::default() };
        let text = serde_json::to_string(&omar).unwrap();
        assert_eq!(serde_json::from_str::<Person>(&text).unwrap(), omar);
    }

    #[test]
    fn what_did_not_exist_before_leaves_older_entries_as_they_were() {
        let person = serde_json::to_string(&Person { name: "Omar".into(), ..Person::default() }).unwrap();
        let profile = serde_json::to_string(&Profile { name: "Sara".into(), ..Profile::default() }).unwrap();
        assert!(!person.contains("photo") && !profile.contains("links"), "{person} {profile}");
    }

    #[test]
    fn a_photo_added_on_one_side_is_kept_when_both_changed() {
        let old = Person { name: "Omar".into(), photo: vec![1].into(), changed_at: 1, ..Person::default() };
        let new = Person { name: "Omar Khan".into(), changed_at: 2, ..Person::default() };
        let one = old.clone().blend(new.clone());
        assert_eq!((one.name.as_str(), one.photo.len()), ("Omar Khan", 1));
        assert_eq!(one, new.blend(old));
    }

    #[test]
    fn models_get_the_links_and_never_a_photo() {
        let link = links::read("sarak", Some(links::Site::GitHub)).unwrap();
        let mut personal = sample();
        personal.profile.links = vec![link];
        personal.profile.photo = vec![9; 40].into();
        personal.people[0].photo = vec![9; 40].into();
        let text = lines(&personal);
        assert!(text.contains("Their own links: GitHub https://github.com/sarak"), "{text}");
        assert!(!text.contains(&STANDARD.encode([9; 40])), "{text}");
    }

    #[test]
    fn initials_work_in_any_writing() {
        assert_eq!(initials("Sara Khan"), "SK");
        assert_eq!(initials("سارة"), "س");
        assert_eq!(initials(" sara "), "S");
        assert_eq!(initials(""), "");
    }
}
