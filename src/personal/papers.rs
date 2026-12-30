use std::sync::Arc;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::about::{Person, SHORT, tidy};

pub const TOOL: &str = "saved_document";
pub const KEPT: &str = "My documents/";
pub const LARGEST: u64 = 20 * 1024 * 1024;
pub const PAGES: usize = 8;

const SCANS: [&str; 8] = ["pdf", "jpg", "jpeg", "png", "heic", "heif", "webp", "tiff"];

pub fn kept(path: &str) -> bool {
    path.starts_with(KEPT)
}

pub fn scan(path: &str) -> bool {
    let kind = path.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    !kept(path) && kind.is_some_and(|kind| SCANS.contains(&kind.as_str()))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Sort {
    ResidentId,
    NationalId,
    Passport,
    Licence,
    Visa,
    Insurance,
    Vehicle,
    Certificate,
    #[default]
    Other,
}

impl Sort {
    pub const ALL: [Self; 9] = [
        Self::ResidentId,
        Self::NationalId,
        Self::Passport,
        Self::Licence,
        Self::Visa,
        Self::Insurance,
        Self::Vehicle,
        Self::Certificate,
        Self::Other,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::ResidentId => "Resident ID",
            Self::NationalId => "National ID",
            Self::Passport => "Passport",
            Self::Licence => "Driving licence",
            Self::Visa => "Visa",
            Self::Insurance => "Insurance card",
            Self::Vehicle => "Vehicle registration",
            Self::Certificate => "Certificate",
            Self::Other => "Other",
        }
    }
}

impl<'de> Deserialize<'de> for Sort {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        Ok(Self::ALL.into_iter().find(|sort| format!("{sort:?}") == name).unwrap_or_default())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Copy {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    pub bytes: Arc<[u8]>,
}

impl Copy {
    pub fn new(name: &str, bytes: Arc<[u8]>) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), name: name.to_string(), size: bytes.len() as u64, bytes }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Owner {
    pub id: String,
    pub name: String,
}

impl From<&Person> for Owner {
    fn from(person: &Person) -> Self {
        Self { id: person.id.clone(), name: person.name.clone() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub id: String,
    pub sort: Sort,
    pub named: String,
    pub owner: Option<Owner>,
    pub name: String,
    pub number: String,
    pub expires: Option<NaiveDate>,
    pub copies: Vec<Copy>,
    pub changed_at: i64,
}

impl Document {
    pub fn title(&self) -> String {
        if self.named.is_empty() { self.sort.title().to_string() } else { self.named.clone() }
    }

    pub fn tidied(self) -> Self {
        Self {
            named: tidy(&self.named, SHORT),
            name: tidy(&self.name, 2 * SHORT),
            number: tidy(&self.number, SHORT),
            ..self
        }
    }

    pub fn left(&self, today: NaiveDate) -> Option<i64> {
        self.expires.map(|expires| (expires - today).num_days())
    }

    pub fn standing(&self, today: NaiveDate) -> Option<String> {
        let date = self.expires?.format("%-d %B %Y");
        Some(match self.left(today)? {
            left if left < 0 => format!("Expired on {date}"),
            0 => "Expires today".into(),
            1 => "Expires tomorrow".into(),
            left if left <= 60 => format!("Expires in {left} days, on {date}"),
            _ => format!("Expires on {date}"),
        })
    }

    pub fn facts(&self, owner: &str) -> String {
        let mut lines = vec![format!("Document: {}", self.title()), format!("Belongs to: {owner}")];
        for (what, text) in [("Name on it", &self.name), ("Number", &self.number)] {
            if !text.is_empty() {
                lines.push(format!("{what}: {text}"));
            }
        }
        lines.push(match self.expires {
            Some(date) => format!("Expires: {}", date.format("%-d %B %Y")),
            None => "Expires: not saved".into(),
        });
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_from_a_newer_orryn_is_kept_as_other() {
        let text = r#"[{"id":"1","sort":"Passport"},{"id":"2","sort":"SpacePass","named":"Space pass","later":1}]"#;
        let all: Vec<Document> = serde_json::from_str(text).unwrap();
        assert_eq!((all[0].sort, all[1].sort, all[1].title().as_str()), (Sort::Passport, Sort::Other, "Space pass"));
        for sort in Sort::ALL {
            let text = serde_json::to_string(&sort).unwrap();
            assert_eq!(serde_json::from_str::<Sort>(&text).unwrap(), sort);
        }
    }

    #[test]
    fn what_is_left_is_said_in_plain_words() {
        let day = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();
        let paper = Document { expires: Some(day(3, 31)), ..Document::default() };
        for (today, words) in [
            (day(1, 1), "Expires on 31 March 2027"),
            (day(3, 1), "Expires in 30 days, on 31 March 2027"),
            (day(3, 30), "Expires tomorrow"),
            (day(3, 31), "Expires today"),
            (day(4, 2), "Expired on 31 March 2027"),
        ] {
            assert_eq!(paper.standing(today).as_deref(), Some(words));
        }
        assert_eq!(Document::default().standing(day(1, 1)), None);
    }

    #[test]
    fn the_copy_itself_is_never_written_into_the_list() {
        let paper = Document { copies: vec![Copy::new("id.jpg", vec![7; 40].into())], ..Document::default() };
        let text = serde_json::to_string(&paper).unwrap();
        assert!(text.len() < 300, "{text}");
        assert!(serde_json::from_str::<Document>(&text).unwrap().copies[0].bytes.is_empty());
    }
}
