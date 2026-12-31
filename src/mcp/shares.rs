use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Fault, Link, plain, wire};
use crate::documents::Attached;
use crate::state::SharedState;

const MOST: usize = 300;
const MOST_FIELDS: usize = 12;
const LONGEST_KEY: usize = 2_048;
const LARGEST_WORDS: usize = 20_000;
const LARGEST_PAPER: usize = 1_000_000;
const NOT_FILES: [&str; 2] = ["ui://", "skill://"];
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');
const OPEN: &AsciiSet = &PLAIN
    .remove(b':')
    .remove(b'/')
    .remove(b'?')
    .remove(b'#')
    .remove(b'[')
    .remove(b']')
    .remove(b'@')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=');

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Prompt,
    File,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub needed: bool,
}

impl Field {
    pub fn shown(&self) -> String {
        shown(&self.name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Share {
    #[serde(default)]
    pub kind: Kind,
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub about: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Taken {
    pub words: String,
    pub papers: Vec<(String, String)>,
    pub pictures: Vec<(String, Arc<[u8]>)>,
}

pub type Values = BTreeMap<String, String>;

enum Part<'a> {
    Text(&'a str),
    Slot(Option<char>, Vec<&'a str>),
}

fn neat(text: &str, most: usize) -> String {
    plain(&text.split_whitespace().collect::<Vec<_>>().join(" "), most)
}

fn shown(name: &str) -> String {
    super::add::capital(&neat(&name.replace(['_', '-'], " "), 80))
}

fn parts(template: &str) -> Vec<Part<'_>> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((slot, left)) = after.split_once('}') else {
            break;
        };
        let sign = slot.chars().next().filter(|c| "+#./;?&".contains(*c));
        let names = slot.trim_start_matches(|c| Some(c) == sign).split(',');
        let names = names.map(|name| name.split([':', '*']).next().unwrap_or(name).trim()).filter(|name| !name.is_empty());
        found.push(Part::Text(before));
        found.push(Part::Slot(sign, names.collect()));
        rest = left;
    }
    found.push(Part::Text(rest));
    found
}

fn slots(template: &str) -> Vec<Field> {
    let mut fields: Vec<Field> = Vec::new();
    for part in parts(template) {
        let Part::Slot(sign, names) = part else { continue };
        for name in names {
            if fields.len() < MOST_FIELDS && !fields.iter().any(|known| known.name == name) {
                fields.push(Field { name: name.into(), about: String::new(), needed: !matches!(sign, Some('?' | '&')) });
            }
        }
    }
    fields
}

pub fn filled(template: &str, values: &Values) -> String {
    let mut whole = String::new();
    for part in parts(template) {
        let (sign, names) = match part {
            Part::Text(text) => {
                whole.push_str(text);
                continue;
            }
            Part::Slot(sign, names) => (sign, names),
        };
        let set = if matches!(sign, Some('+' | '#')) { OPEN } else { PLAIN };
        let given = names.into_iter().filter_map(|name| Some((name, values.get(name).filter(|value| !value.is_empty())?)));
        let given: Vec<String> = given
            .map(|(name, value)| {
                let value = utf8_percent_encode(value, set);
                if matches!(sign, Some('?' | '&' | ';')) { format!("{name}={value}") } else { value.to_string() }
            })
            .collect();
        if given.is_empty() {
            continue;
        }
        let (start, between) = match sign {
            None | Some('+') => ("", ","),
            Some('#') => ("#", ","),
            Some('.') => (".", "."),
            Some('/') => ("/", "/"),
            Some(';') => (";", ";"),
            Some('?') => ("?", "&"),
            Some(_) => ("&", "&"),
        };
        whole.push_str(start);
        whole.push_str(&given.join(between));
    }
    whole
}

fn text(value: &Value, most: usize) -> String {
    neat(value.as_str().unwrap_or_default(), most)
}

fn key(value: &Value) -> Option<String> {
    let key = value.as_str()?;
    (!key.is_empty() && key.len() <= LONGEST_KEY && !key.chars().any(crate::tools::hidden)).then(|| key.to_string())
}

fn last_part(uri: &str) -> String {
    let bare = uri.split(['?', '#']).next().unwrap_or(uri).trim_end_matches('/');
    let last = bare.rsplit('/').next().filter(|last| !last.is_empty()).unwrap_or(bare);
    neat(&percent_encoding::percent_decode_str(last).decode_utf8_lossy(), 80)
}

impl Share {
    fn prompt(given: &Value) -> Option<Self> {
        let key = key(&given["name"])?;
        let fields = given["arguments"].as_array().into_iter().flatten().filter_map(|field| {
            Some(Field { name: self::key(&field["name"])?, about: text(&field["description"], 160), needed: field["required"] == true })
        });
        let title = text(&given["title"], 80);
        Some(Self {
            kind: Kind::Prompt,
            title: if title.is_empty() { shown(&key) } else { title },
            about: text(&given["description"], 240),
            fields: fields.take(MOST_FIELDS).collect(),
            key,
        })
    }

    fn file(given: &Value, place: &str) -> Option<Self> {
        let key = key(&given[place])?;
        let page = given["mimeType"].as_str().is_some_and(|kind| kind.replace(' ', "").contains("profile=mcp-app"));
        if page || NOT_FILES.iter().any(|own| key.starts_with(own)) {
            return None;
        }
        let title = [&given["title"], &given["name"]].into_iter().map(|name| text(name, 80)).find(|name| !name.is_empty());
        Some(Self {
            kind: Kind::File,
            title: title.unwrap_or_else(|| last_part(&key)),
            about: text(&given["description"], 240),
            fields: if place == "uriTemplate" { slots(&key) } else { Vec::new() },
            key,
        })
    }

    pub fn missing(&self, values: &Values) -> Option<&Field> {
        self.fields.iter().find(|field| field.needed && values.get(&field.name).is_none_or(|value| value.trim().is_empty()))
    }

    pub fn place(&self, values: &Values) -> String {
        if self.fields.is_empty() { self.key.clone() } else { filled(&self.key, values) }
    }
}

pub(super) fn listed(link: &dyn Link, stop: &AtomicBool) -> Option<Vec<Share>> {
    let can = link.can();
    let mut found: Vec<Share> = Vec::new();
    let lists: [(bool, &str, &str, &dyn Fn(&Value) -> Option<Share>); 3] = [
        (can.prompts, "prompts/list", "prompts", &Share::prompt),
        (can.files, "resources/list", "resources", &|given| Share::file(given, "uri")),
        (can.files, "resources/templates/list", "resourceTemplates", &|given| Share::file(given, "uriTemplate")),
    ];
    for (offered, method, named, read) in lists {
        if !offered {
            continue;
        }
        let outcome = super::pages(link, method, stop, |page| {
            for share in page[named].as_array().into_iter().flatten().filter_map(read) {
                if found.len() < MOST && !found.iter().any(|known| known.kind == share.kind && known.key == share.key) {
                    found.push(share);
                }
            }
            found.len() < MOST
        });
        match outcome {
            Ok(()) | Err(Fault::Rpc { code: wire::NO_METHOD, .. }) => {}
            Err(_) => return None,
        }
    }
    Some(found)
}

fn ending(kind: &str) -> &'static str {
    match kind.split(';').next().unwrap_or_default().trim() {
        "application/pdf" => ".pdf",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/webp" => ".webp",
        "image/gif" => ".gif",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => ".docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => ".xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => ".pptx",
        _ => "",
    }
}

impl Taken {
    pub fn is_empty(&self) -> bool {
        self.words.trim().is_empty() && self.papers.is_empty() && self.pictures.is_empty()
    }

    fn say(&mut self, more: &str) {
        let more = plain(more, LARGEST_WORDS);
        if !more.is_empty() && self.words.len() + more.len() <= LARGEST_WORDS {
            if !self.words.is_empty() {
                self.words.push_str("\n\n");
            }
            self.words.push_str(&more);
        }
    }

    fn open(&mut self, part: &Value, named: &str) -> Result<(), String> {
        if let Some(words) = part["text"].as_str() {
            let words = plain(words, LARGEST_PAPER);
            if !words.is_empty() {
                self.papers.push((named.to_string(), words));
            }
            return Ok(());
        }
        let Some(blob) = part["blob"].as_str().or(part["data"].as_str()) else {
            return Ok(());
        };
        let bytes = STANDARD.decode(blob).map_err(|_| "The service sent a file that could not be read")?;
        let kind = ending(part["mimeType"].as_str().unwrap_or_default());
        let known = named.to_ascii_lowercase().ends_with(kind);
        let name = if known { named.to_string() } else { format!("{named}{kind}") };
        match crate::documents::receive(&name, Cursor::new(bytes))? {
            Attached::Text(words) => self.papers.push((name, plain(&words, LARGEST_PAPER))),
            Attached::Photo(bytes) => self.pictures.push((name, bytes)),
        }
        Ok(())
    }

    fn file(answer: &Value, named: &str) -> Result<Self, String> {
        wire::whole(answer)?;
        let mut taken = Self::default();
        let parts = answer["contents"].as_array().ok_or("The service sent no file")?;
        for part in parts {
            let own = part["uri"].as_str().map(last_part).filter(|name| parts.len() > 1 && !name.is_empty());
            taken.open(part, own.as_deref().unwrap_or(named))?;
        }
        Ok(taken)
    }

    fn prompt(answer: &Value) -> Result<Self, String> {
        wire::whole(answer)?;
        let mut taken = Self::default();
        for message in answer["messages"].as_array().into_iter().flatten() {
            let content = &message["content"];
            let several = content.as_array().map_or(std::slice::from_ref(content), Vec::as_slice);
            for part in several {
                match part["type"].as_str().unwrap_or_default() {
                    "text" if message["role"] == "assistant" => taken.say(&format!("Orryn: {}", part["text"].as_str().unwrap_or_default())),
                    "text" => taken.say(part["text"].as_str().unwrap_or_default()),
                    "image" => taken.open(part, "Picture")?,
                    "resource" => {
                        let inside = &part["resource"];
                        taken.open(inside, &last_part(inside["uri"].as_str().unwrap_or("File")))?;
                    }
                    "resource_link" => taken.say(&format!("{}: {}", text(&part["name"], 80), text(&part["uri"], LONGEST_KEY))),
                    _ => {}
                }
            }
        }
        taken.words = taken.words.trim_start_matches(['/', ' ']).to_string();
        Ok(taken)
    }

    pub fn lines(self) -> String {
        let papers = self.papers.into_iter().map(|(_, text)| text);
        let pictures = self.pictures.into_iter().map(|(name, bytes)| format!("{name}, {} bytes", bytes.len()));
        papers.chain(pictures).collect::<Vec<_>>().join("\n")
    }
}

pub fn read(server: &str, uri: &str, named: &str, state: &SharedState) -> Result<Taken, String> {
    let taken = Taken::file(&super::view::read(server, uri, state)?, named)?;
    if taken.is_empty() { Err(format!("{named} is empty")) } else { Ok(taken) }
}

pub fn take(server: &str, share: &Share, values: &Values, state: &SharedState) -> Result<Taken, String> {
    if let Some(field) = share.missing(values) {
        return Err(format!("Fill in {}", field.shown().to_lowercase()));
    }
    if share.kind == Kind::File {
        return read(server, &share.place(values), &share.title, state);
    }
    let given: Map<String, Value> =
        values.iter().filter(|(_, value)| !value.trim().is_empty()).map(|(name, value)| (name.clone(), value.trim().into())).collect();
    let taken = Taken::prompt(&super::ask(server, "prompts/get", json!({ "name": share.key, "arguments": given }), state)?)?;
    if taken.is_empty() { Err(format!("{} has no words in it", share.title)) } else { Ok(taken) }
}
