use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{LARGEST_PAGE, Origin, PAGE, Skill, name_of, page};
use crate::mcp::{self, Server};
use crate::state::SharedState;

pub const EXTENSION: &str = "io.modelcontextprotocol/skills";

const FILES: usize = 512;
const LARGEST: u64 = 16 * 1024 * 1024;
const LARGEST_TOP: usize = 16 * 1024;
const ROOM: usize = 8 * 1024 * 1024;
const CHANGED: &str = "The service changed this skill. Look at it in Settings, then Skills, and turn it on again to use it";
const WRONG: &str = "The service sent something else than it listed for this skill, so Orryn did not use it";

type Kept = Vec<(String, Arc<str>)>;

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Part {
    path: String,
    uri: String,
    digest: String,
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Served {
    pub uri: String,
    pub name: String,
    pub about: String,
    top: Map<String, Value>,
    parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub server: String,
    pub service: String,
    pub skill: Served,
}

fn plain(text: &str) -> Option<String> {
    let text = percent_encoding::percent_decode_str(text).decode_utf8().ok()?.into_owned();
    let good = |part: &str| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', '?', '#']) && !part.chars().any(char::is_control);
    text.split('/').all(good).then_some(text)
}

fn part(given: &Value, root: &str) -> Option<Part> {
    let uri = given["uri"].as_str()?;
    let digest = given["digest"].as_str()?;
    let sum = digest.strip_prefix("sha256:")?;
    let good = sum.len() == 64 && sum.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    good.then_some(Part { path: plain(uri.strip_prefix(root)?)?, uri: uri.into(), digest: digest.into(), size: given["size"].as_u64()? })
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().fold("sha256:".to_string(), |text, byte| format!("{text}{byte:02x}"))
}

impl Served {
    pub fn of(entry: &Value) -> Option<Self> {
        let uri = entry["uri"].as_str()?;
        let root = uri.strip_suffix(PAGE).filter(|root| root.ends_with('/'))?;
        let top = entry["frontmatter"].as_object().filter(|top| Value::Object((*top).clone()).to_string().len() <= LARGEST_TOP)?;
        let given = top.get("name")?.as_str()?;
        let folder = plain(root.trim_end_matches('/').rsplit('/').next()?)?;
        let (name, about) = (name_of(given), page::about(top.get("description")?.as_str()?));
        let parts: Vec<Part> = entry["resources"].as_array()?.iter().map(|one| part(one, root)).collect::<Option<_>>()?;
        let mut paths = HashSet::new();
        let whole = folder == given
            && !name.is_empty()
            && !about.is_empty()
            && parts.len() <= FILES
            && parts.iter().try_fold(0u64, |sum, part| sum.checked_add(part.size)).is_some_and(|sum| sum <= LARGEST)
            && parts.iter().all(|part| paths.insert(part.path.as_str()))
            && paths.contains(PAGE);
        whole.then(|| Self { uri: uri.into(), name, about, top: top.clone(), parts: parts.clone() })
    }

    pub fn mark(&self) -> String {
        let mut lines: Vec<String> = self.parts.iter().map(|part| format!("{} {}", part.digest, part.uri)).collect();
        lines.sort_unstable();
        digest(lines.join("\n").as_bytes())
    }

    pub fn files(&self) -> Vec<String> {
        self.parts.iter().filter(|part| part.path != PAGE).map(|part| part.path.clone()).collect()
    }
}

fn bytes_of(told: &Value, uri: &str) -> Option<Vec<u8>> {
    let one = told["contents"].as_array()?.iter().find(|one| one["uri"] == uri)?;
    match (one["text"].as_str(), one["blob"].as_str()) {
        (Some(text), _) => Some(text.as_bytes().to_vec()),
        (None, Some(blob)) => STANDARD.decode(blob).ok(),
        _ => None,
    }
}

fn keep(digest: &str, text: &Arc<str>) {
    let mut kept = KEPT.lock();
    kept.push((digest.to_string(), text.clone()));
    while kept.len() > 1 && kept.iter().map(|(_, text)| text.len()).sum::<usize>() > ROOM {
        kept.remove(0);
    }
}

impl Source {
    pub fn page(&self, state: &SharedState) -> Result<String, String> {
        let text = self.file(PAGE, state)?;
        if !page::same_top(&text, &self.skill.top) {
            return Err(self.renewed(state));
        }
        Ok(text.chars().filter(|c| !crate::tools::hidden(*c)).collect())
    }

    pub fn file(&self, path: &str, state: &SharedState) -> Result<Arc<str>, String> {
        let part = self.skill.parts.iter().find(|part| part.path == path).ok_or("The skill has no such file")?;
        if part.size > LARGEST_PAGE {
            return Err("This file is too big to read".into());
        }
        if let Some((_, text)) = KEPT.lock().iter().find(|(digest, _)| *digest == part.digest) {
            return Ok(text.clone());
        }
        let told = mcp::ask(&self.server, "resources/read", json!({ "uri": part.uri }), state)?;
        let bytes = bytes_of(&told, &part.uri).filter(|bytes| bytes.len() as u64 == part.size && digest(bytes) == part.digest);
        let Some(bytes) = bytes else {
            return Err(self.renewed(state));
        };
        let text: Arc<str> = String::from_utf8(bytes).map_err(|_| "This file is not text")?.into();
        keep(&part.digest, &text);
        Ok(text)
    }

    fn renewed(&self, state: &SharedState) -> String {
        let told = mcp::ask(&self.server, "skills/get", json!({ "uri": self.skill.uri }), state);
        match told.ok().and_then(|told| Served::of(&told["skill"])) {
            Some(fresh) if fresh.uri == self.skill.uri && fresh != self.skill => {
                state.write().change_server(&self.server, |server| {
                    if let Some(old) = server.skills.iter_mut().find(|old| old.uri == fresh.uri) {
                        *old = fresh;
                    }
                });
                CHANGED.into()
            }
            _ => WRONG.into(),
        }
    }
}

pub fn join(found: &mut Vec<Skill>, servers: &[Server]) {
    found.retain(|skill| skill.from.is_none());
    let mut taken: HashSet<String> = found.iter().map(|skill| skill.name.clone()).collect();
    for server in servers.iter().filter(|server| server.on) {
        for served in &server.skills {
            let whole = format!("{}-{}", name_of(&server.name), served.name);
            let mut name = served.name.clone();
            let mut turn = 1;
            while !taken.insert(name.clone()) {
                name = if turn == 1 { whole.clone() } else { format!("{whole}-{turn}") };
                turn += 1;
            }
            found.push(Skill {
                name,
                about: served.about.clone(),
                origin: Origin::Service,
                source: server.name.clone(),
                from: Some(Arc::new(Source { server: server.id.clone(), service: server.name.clone(), skill: served.clone() })),
                ..Skill::default()
            });
        }
    }
}
