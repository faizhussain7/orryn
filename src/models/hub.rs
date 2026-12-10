use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::Wake;

const API: &str = "https://huggingface.co/api";
const AVATARS: &str = "https://cdn-avatars.huggingface.co/";
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_AVATAR: u64 = 2 * 1024 * 1024;
const FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const WORKERS: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoFacts {
    pub maker: String,
    pub base_model: Option<String>,
    pub license: Option<String>,
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub downloads: u64,
    pub likes: u64,
    pub updated: Option<String>,
    pub languages: Vec<String>,
    pub task: Option<String>,
    #[serde(default)]
    pub tool_calling: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct RepoCard {
    pub facts: RepoFacts,
    pub avatar: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Shared {
    cards: Mutex<HashMap<String, Arc<RepoCard>>>,
    failed: Mutex<HashSet<String>>,
    changed: AtomicBool,
}

#[derive(Default)]
pub struct Hub {
    shared: Arc<Shared>,
    asked: HashSet<String>,
    queue: Option<Sender<String>>,
}

impl Hub {
    pub fn card(&self, repo: &str) -> Option<Arc<RepoCard>> {
        self.shared.cards.lock().get(repo).cloned()
    }

    pub fn preview(&mut self, repo: &str, facts: RepoFacts) {
        self.asked.insert(repo.to_string());
        self.shared.cards.lock().insert(
            repo.to_string(),
            Arc::new(RepoCard {
                facts,
                avatar: None,
            }),
        );
    }

    pub fn want(&mut self, repo: &str, wake: &Wake) {
        if !valid_repo(repo) || self.asked.contains(repo) {
            return;
        }
        self.asked.insert(repo.to_string());
        let queue = self
            .queue
            .get_or_insert_with(|| start(self.shared.clone(), wake.clone()));
        let _ = queue.send(repo.to_string());
    }

    pub fn retry(&mut self) {
        for repo in self.shared.failed.lock().drain() {
            self.asked.remove(&repo);
        }
    }

    pub fn changed(&self) -> bool {
        self.shared.changed.swap(false, Ordering::AcqRel)
    }
}

fn start(shared: Arc<Shared>, wake: Wake) -> Sender<String> {
    let (sender, receiver) = channel::<String>();
    let receiver = Arc::new(Mutex::new(receiver));
    for _ in 0..WORKERS {
        let (shared, receiver, wake) = (shared.clone(), receiver.clone(), wake.clone());
        let _ = std::thread::Builder::new()
            .name("orryn-hub".into())
            .spawn(move || work(&shared, &receiver, &wake));
    }
    sender
}

fn work(shared: &Shared, receiver: &Mutex<Receiver<String>>, wake: &Wake) {
    let agent = crate::net::builder(6, 12).build();
    let dir = crate::paths::app_root().join("hub");
    let _ = std::fs::create_dir_all(&dir);
    loop {
        let next = receiver.lock().recv();
        let Ok(repo) = next else {
            return;
        };
        match load(&agent, &dir, &repo) {
            Some(card) => {
                shared.cards.lock().insert(repo, Arc::new(card));
                shared.changed.store(true, Ordering::Release);
                wake();
            }
            None => {
                shared.failed.lock().insert(repo);
            }
        }
    }
}

fn load(agent: &ureq::Agent, dir: &Path, repo: &str) -> Option<RepoCard> {
    let facts = cached_facts(agent, dir, repo)?;
    let avatar = cached_avatar(agent, dir, &facts.maker);
    Some(RepoCard { facts, avatar })
}

fn is_fresh(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < FRESH)
}

fn cached_facts(agent: &ureq::Agent, dir: &Path, repo: &str) -> Option<RepoFacts> {
    let path: PathBuf = dir.join(format!("{}.json", repo.replace('/', "__")));
    let stored =
        || -> Option<RepoFacts> { serde_json::from_slice(&std::fs::read(&path).ok()?).ok() };
    if is_fresh(&path)
        && let Some(facts) = stored()
    {
        return Some(facts);
    }
    let fetched = get(agent, &format!("{API}/models/{repo}"), MAX_JSON)
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok())
        .map(|json| parse_facts(repo, &json));
    match fetched {
        Some(facts) => {
            if let Ok(bytes) = serde_json::to_vec(&facts) {
                let _ = std::fs::write(&path, bytes);
            }
            Some(facts)
        }
        None => stored(),
    }
}

fn cached_avatar(agent: &ureq::Agent, dir: &Path, maker: &str) -> Option<Arc<[u8]>> {
    if !valid_name(maker) {
        return None;
    }
    let path = dir.join(format!("avatar-{maker}"));
    let stored = || {
        std::fs::read(&path)
            .ok()
            .filter(|bytes| !bytes.is_empty())
            .map(Arc::<[u8]>::from)
    };
    if is_fresh(&path) {
        return stored();
    }
    let url = ["organizations", "users"].into_iter().find_map(|kind| {
        let body = get(agent, &format!("{API}/{kind}/{maker}/avatar"), MAX_JSON)?;
        avatar_url(&serde_json::from_slice(&body).ok()?)
    });
    match url.and_then(|url| get(agent, &url, MAX_AVATAR)) {
        Some(bytes) => {
            let _ = std::fs::write(&path, &bytes);
            Some(bytes.into())
        }
        None => stored(),
    }
}

fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    agent
        .get(url)
        .call()
        .ok()?
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn avatar_url(json: &Value) -> Option<String> {
    let url = json["avatarUrl"].as_str()?;
    (url.starts_with(AVATARS) && !url.ends_with(".svg")).then(|| url.to_string())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn valid_repo(repo: &str) -> bool {
    repo.split_once('/')
        .is_some_and(|(owner, name)| valid_name(owner) && valid_name(name))
}

pub fn owner(repo: &str) -> &str {
    repo.split('/').next().unwrap_or(repo)
}

fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

fn list(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items.iter().filter_map(text).collect(),
        other => text(other).into_iter().collect(),
    }
}

fn parse_facts(repo: &str, json: &Value) -> RepoFacts {
    let card = &json["cardData"];
    let base_model = list(&card["base_model"])
        .into_iter()
        .chain(
            list(&json["tags"])
                .into_iter()
                .filter_map(|tag| tag.strip_prefix("base_model:").map(str::to_string)),
        )
        .find(|base| valid_repo(base));
    let license = match text(&card["license"]) {
        Some(license) if license == "other" => text(&card["license_name"]),
        license => license,
    };
    RepoFacts {
        maker: owner(base_model.as_deref().unwrap_or(repo)).to_string(),
        base_model,
        license,
        architecture: text(&json["gguf"]["architecture"]),
        context_length: json["gguf"]["context_length"].as_u64(),
        downloads: json["downloads"].as_u64().unwrap_or(0),
        likes: json["likes"].as_u64().unwrap_or(0),
        updated: text(&json["lastModified"]).map(|at| at.chars().take(10).collect()),
        languages: list(&card["language"]),
        task: text(&json["pipeline_tag"]),
        tool_calling: json["gguf"]["chat_template"]
            .as_str()
            .map(super::template_calls_tools),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn credits_the_original_maker_not_the_repackager() {
        let facts = parse_facts(
            "bartowski/Llama-3.2-1B-Instruct-GGUF",
            &json!({
                "downloads": 10,
                "likes": 2,
                "lastModified": "2024-10-08T14:00:29.000Z",
                "tags": ["gguf", "base_model:quantized:meta-llama/Llama-3.2-1B-Instruct",
                         "base_model:meta-llama/Llama-3.2-1B-Instruct"],
                "cardData": {"license": "other", "license_name": "llama3.2", "language": "en"},
                "gguf": {"architecture": "llama", "context_length": 131072}
            }),
        );
        assert_eq!(facts.maker, "meta-llama");
        assert_eq!(facts.license.as_deref(), Some("llama3.2"));
        assert_eq!(facts.updated.as_deref(), Some("2024-10-08"));
        assert_eq!(facts.context_length, Some(131072));
        assert_eq!(facts.languages, ["en"]);
    }

    #[test]
    fn only_trusts_safe_names_and_the_avatar_host() {
        assert!(valid_repo("Qwen/Qwen2.5-3B-Instruct-GGUF"));
        assert!(!valid_repo("../etc/passwd"));
        assert!(!valid_repo("a/b?c"));
        let url = |u: &str| avatar_url(&json!({ "avatarUrl": u }));
        assert!(url("https://cdn-avatars.huggingface.co/v1/a.png").is_some());
        assert!(url("https://example.com/a.png").is_none());
        assert!(url("/avatars/abc.svg").is_none());
    }
}
