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

const ARCHITECTURES: &str = include_str!("architectures.txt");
const API: &str = "https://huggingface.co/api";
const AVATARS: &str = "https://cdn-avatars.huggingface.co/";
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_AVATAR: u64 = 2 * 1024 * 1024;
const FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const WORKERS: usize = 8;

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
    #[serde(default)]
    pub parameters: Option<u64>,
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created: Option<String>,
    #[serde(default)]
    pub eyes: Option<super::sight::EyesFile>,
}

#[derive(Debug, Clone)]
pub struct RepoCard {
    pub facts: RepoFacts,
    pub avatar: Option<Arc<[u8]>>,
}

#[derive(Default)]
struct Shared {
    cards: Mutex<HashMap<String, Arc<RepoCard>>>,
    readmes: Mutex<HashMap<String, Arc<str>>>,
    failed: Mutex<HashSet<String>>,
    changed: AtomicBool,
}

#[derive(Default)]
pub struct Hub {
    shared: Arc<Shared>,
    asked: HashSet<String>,
    read: HashSet<String>,
    queue: Option<Sender<Job>>,
}

enum Job {
    Card(String),
    Readme(String),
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
        self.send(Job::Card(repo.to_string()), wake);
    }

    pub fn readme(&self, repo: &str) -> Option<Arc<str>> {
        self.shared.readmes.lock().get(repo).cloned()
    }

    pub fn want_readme(&mut self, repo: &str, wake: &Wake) {
        if !valid_repo(repo) || !self.read.insert(repo.to_string()) {
            return;
        }
        self.send(Job::Readme(repo.to_string()), wake);
    }

    fn send(&mut self, job: Job, wake: &Wake) {
        let queue = self
            .queue
            .get_or_insert_with(|| start(self.shared.clone(), wake.clone()));
        let _ = queue.send(job);
    }

    pub fn missed(&self, repo: &str) -> bool {
        self.shared.failed.lock().contains(repo)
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

fn start(shared: Arc<Shared>, wake: Wake) -> Sender<Job> {
    let (sender, receiver) = channel::<Job>();
    let receiver = Arc::new(Mutex::new(receiver));
    for _ in 0..WORKERS {
        let (shared, receiver, wake) = (shared.clone(), receiver.clone(), wake.clone());
        let _ = std::thread::Builder::new()
            .name("orryn-hub".into())
            .spawn(move || work(&shared, &receiver, &wake));
    }
    sender
}

fn work(shared: &Shared, receiver: &Mutex<Receiver<Job>>, wake: &Wake) {
    let agent = crate::net::shared(6, 12);
    let dir = crate::paths::app_root().join("hub");
    let _ = std::fs::create_dir_all(&dir);
    loop {
        let next = receiver.lock().recv();
        let Ok(job) = next else {
            return;
        };
        let repo = match job {
            Job::Card(repo) => repo,
            Job::Readme(repo) => {
                let text = load_readme(&agent, &dir, &repo).unwrap_or_default();
                shared.readmes.lock().insert(repo, text.into());
                shared.changed.store(true, Ordering::Release);
                wake();
                continue;
            }
        };
        match load(&agent, &dir, &repo) {
            Some(card) => {
                shared.cards.lock().insert(repo, Arc::new(card));
                shared.changed.store(true, Ordering::Release);
                wake();
            }
            None => {
                shared.failed.lock().insert(repo);
                shared.changed.store(true, Ordering::Release);
                wake();
            }
        }
    }
}

fn load(agent: &ureq::Agent, dir: &Path, repo: &str) -> Option<RepoCard> {
    let facts = cached_facts(agent, dir, repo)?;
    let avatar = cached_avatar(agent, dir, &facts.maker);
    Some(RepoCard { facts, avatar })
}

fn load_readme(agent: &ureq::Agent, dir: &Path, repo: &str) -> Option<String> {
    let path = dir.join(format!("{}.md", repo.replace('/', "__")));
    if is_fresh(&path)
        && let Ok(text) = std::fs::read_to_string(&path)
    {
        return Some(text);
    }
    let base = cached_facts(agent, dir, repo).and_then(|facts| facts.base_model);
    let fetched = base
        .iter()
        .map(String::as_str)
        .chain([repo])
        .filter(|name| valid_repo(name))
        .find_map(|name| {
            let url = format!("https://huggingface.co/{name}/raw/main/README.md");
            let body = get(agent, &url, MAX_JSON)?;
            Some(clean_readme(&String::from_utf8_lossy(&body))).filter(|text| !text.is_empty())
        });
    match fetched {
        Some(text) => {
            let _ = std::fs::write(&path, &text);
            Some(text)
        }
        None => std::fs::read_to_string(&path).ok(),
    }
}

fn without_tags(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('<') {
        let tag =
            rest[open + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        let Some(close) = rest[open..].find('>').filter(|_| tag) else {
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        };
        out.push_str(&rest[..open]);
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

fn clean_readme(raw: &str) -> String {
    let body = raw
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(raw, |(_, body)| body);
    let mut out = String::new();
    let mut fenced = false;
    let mut blank = true;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let line = if fenced {
            line.to_string()
        } else {
            without_tags(line)
        };
        let trimmed = line.trim();
        if !fenced && (trimmed.starts_with("![") || trimmed.starts_with("[![")) {
            continue;
        }
        if trimmed.is_empty() {
            if !blank {
                out.push('\n');
            }
            blank = true;
            continue;
        }
        blank = false;
        out.push_str(&line);
        out.push('\n');
        if out.len() > 6000 && !fenced {
            break;
        }
    }
    if fenced {
        out.push_str("```\n");
    }
    out.trim().to_string()
}

fn is_fresh(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .is_some_and(|age| age < FRESH)
}

fn cached_facts(agent: &ureq::Agent, dir: &Path, repo: &str) -> Option<RepoFacts> {
    let path: PathBuf = dir.join(format!("{}.v3.json", repo.replace('/', "__")));
    let stored =
        || -> Option<RepoFacts> { serde_json::from_slice(&std::fs::read(&path).ok()?).ok() };
    if is_fresh(&path)
        && let Some(facts) = stored()
    {
        return Some(facts);
    }
    let fetched = get(agent, &format!("{API}/models/{repo}?blobs=true"), MAX_JSON)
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

pub fn check_supported(repo: &str) -> Result<(), String> {
    if !valid_repo(repo) {
        return Ok(());
    }
    let agent = crate::net::shared(6, 12);
    let architecture = get(&agent, &format!("{API}/models/{repo}"), MAX_JSON)
        .and_then(|body| serde_json::from_slice::<Value>(&body).ok())
        .and_then(|json| text(&json["gguf"]["architecture"]));
    match architecture {
        Some(kind) if !ARCHITECTURES.lines().any(|known| known == kind) => Err(format!(
            "Orryn can't run this type of model yet ({kind}). Choose a different model."
        )),
        _ => Ok(()),
    }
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
        parameters: json["gguf"]["total"].as_u64(),
        library: text(&json["library_name"]),
        tags: list(&json["tags"])
            .into_iter()
            .filter(|tag| !tag.contains(':') && tag.len() <= 24)
            .take(10)
            .collect(),
        created: text(&json["createdAt"]).map(|at| at.chars().take(10).collect()),
        eyes: super::sight::pick(&json["siblings"]),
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
