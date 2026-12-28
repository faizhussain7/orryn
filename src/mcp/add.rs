use std::collections::BTreeMap;
use std::io::Read;

use serde_json::Value;
use url::Url;

use super::{LOCAL, Server, Way, plain};
use crate::reader::{is_public, urls_in};

pub const KEY: &str = "Authorization";

const REGISTRY: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
const RUNNERS: &[&str] = &["npx", "uvx", "docker", "node", "python", "python3", "bunx", "deno", "pipx"];
const HELPERS: &[&str] = &["claude", "codex", "gemini", "code"];
const PLAIN_NAMES: &[&str] = &["mcp", "mcp-server", "server", "remote-mcp", "remote"];
const MOST: usize = 8;
const LARGEST: u64 = 4 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Given {
    Servers(Vec<Server>),
    Words(String),
    Problem(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    pub about: String,
    pub url: String,
    pub maker: String,
}

pub fn read(text: &str) -> Given {
    let text = text.trim();
    let first = text.split_whitespace().next().unwrap_or_default();
    let outcome = if text.starts_with('{') || text.starts_with('"') {
        configuration(text)
    } else if HELPERS.contains(&first) && !urls_in(text).is_empty() {
        linked("", &urls_in(text)[0], BTreeMap::new()).map(|one| vec![one])
    } else if RUNNERS.contains(&first) && text.contains(' ') {
        let mut words = words_of(text);
        let command = words.remove(0);
        program(&program_name(&words), command, words, BTreeMap::new()).map(|one| vec![one])
    } else if looks_like_link(text) {
        linked("", &whole(text), BTreeMap::new()).map(|one| vec![one])
    } else {
        return Given::Words(plain(text, 80));
    };
    match outcome {
        Ok(servers) => Given::Servers(servers),
        Err(problem) => Given::Problem(problem),
    }
}

pub fn by_link(name: &str, link: &str, key: &str, headers: Vec<(String, String)>) -> Result<Server, String> {
    let link = link.trim();
    if link.is_empty() {
        return Err("Type the link of the service".into());
    }
    let mut headers = paired(headers, |name| name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))?;
    if !key.trim().is_empty() {
        headers.insert(KEY.into(), bearer(key));
    }
    if headers.values().any(|value| value.chars().any(char::is_control)) {
        return Err("A key or header has a line break in it. Copy it again".into());
    }
    linked(name.trim(), &whole(link), headers)
}

pub fn by_command(name: &str, line: &str, env: Vec<(String, String)>) -> Result<Server, String> {
    let mut words = words_of(line);
    if words.is_empty() {
        return Err("Type the command that starts the program".into());
    }
    let env = paired(env, |name| !name.contains(['=', '\0']) && !name.contains(char::is_whitespace))?;
    let command = words.remove(0);
    let name = if !name.trim().is_empty() {
        name.trim().to_string()
    } else if words.is_empty() {
        program_name(std::slice::from_ref(&command))
    } else {
        program_name(&words)
    };
    program(&name, command, words, env)
}

pub fn bearer(key: &str) -> String {
    let key = key.trim();
    if key.contains(' ') { key.to_string() } else { format!("Bearer {key}") }
}

pub fn line_of(command: &str, args: &[String]) -> String {
    let quoted = |word: &str| match word {
        word if !word.is_empty() && !word.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') => word.to_string(),
        word if word.contains('"') => format!("'{word}'"),
        word => format!("\"{word}\""),
    };
    std::iter::once(command).chain(args.iter().map(String::as_str)).map(quoted).collect::<Vec<_>>().join(" ")
}

fn paired(pairs: Vec<(String, String)>, allowed: fn(&str) -> bool) -> Result<BTreeMap<String, String>, String> {
    let mut kept = BTreeMap::new();
    for (name, value) in pairs {
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() && value.is_empty() {
            continue;
        }
        if name.is_empty() {
            return Err("One value has no name".into());
        }
        if !allowed(name) {
            return Err(format!("{name} cannot be a name. Use letters, numbers and dashes"));
        }
        kept.insert(name.to_string(), value.to_string());
    }
    Ok(kept)
}

fn whole(link: &str) -> String {
    if link.contains("://") { link.to_string() } else { format!("https://{link}") }
}

fn looks_like_link(text: &str) -> bool {
    if text.contains(char::is_whitespace) {
        return false;
    }
    let host = text.split('/').next().unwrap_or_default();
    text.contains("://") || host.starts_with("localhost:") || host.contains('.') && !host.ends_with('.') && !host.starts_with('.')
}

fn linked(name: &str, link: &str, headers: BTreeMap<String, String>) -> Result<Server, String> {
    let url = Url::parse(link).map_err(|_| "This is not a complete link".to_string())?;
    if url.host_str().is_none() || !["https", "http"].contains(&url.scheme()) {
        return Err("Use a link that starts with https://".into());
    }
    if url.scheme() == "http" && is_public(link) {
        return Err("This link is not secure. Use one that starts with https://".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Take the name and password out of the link. Orryn asks for a key if one is needed".into());
    }
    let name = if name.is_empty() { host_name(&url) } else { name.to_string() };
    let link = url.as_str().split('#').next().unwrap_or(link).to_string();
    Ok(Server::new(&name, Way::Link { url: link, headers }))
}

fn host_name(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let parts: Vec<&str> = host.split('.').collect();
    if url.domain().is_none() || parts.len() < 2 {
        return host.to_string();
    }
    let kept = &parts[..parts.len() - 1];
    let named = kept.iter().rev().find(|part| part.len() > 3 || kept.len() == 1).or(kept.last());
    capital(named.copied().unwrap_or(host))
}

pub(super) fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn program_name(words: &[String]) -> String {
    let word = words.iter().find(|word| !word.starts_with('-') && word.as_str() != "run").map_or("Program", String::as_str);
    let last = word.rsplit('/').next().unwrap_or(word);
    let bare = last.split('@').next().unwrap_or(last);
    let bare = bare.trim_start_matches("mcp-server-").trim_start_matches("server-").trim_end_matches("-mcp").trim_end_matches("-mcp-server");
    capital(bare)
}

fn program(name: &str, command: String, args: Vec<String>, env: BTreeMap<String, String>) -> Result<Server, String> {
    if !LOCAL {
        return Err("This service is a program, so it runs only on a computer. On a phone, use a link".into());
    }
    let all = std::iter::once(&command).chain(&args).chain(env.keys()).chain(env.values());
    if all.flat_map(|text| text.chars()).any(crate::tools::hidden) {
        return Err("This command has hidden characters, so Orryn does not run it".into());
    }
    Ok(Server { on: false, ..Server::new(name, Way::Local { command, args, env }) })
}

pub fn words_of(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quote, mut begun) = (None, false);
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                begun = true;
            }
            None if c.is_whitespace() => {
                if begun || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                begun = false;
            }
            None => word.push(c),
        }
    }
    if begun || !word.is_empty() {
        words.push(word);
    }
    words
}

fn configuration(text: &str) -> Result<Vec<Server>, String> {
    let text = text.trim_end_matches(',');
    let value: Value = serde_json::from_str(text)
        .or_else(|_| serde_json::from_str(&format!("{{{text}}}")))
        .map_err(|_| "This configuration is not complete. Copy all of it, from { to }".to_string())?;
    let groups = ["mcpServers", "servers", "context_servers"];
    let all = groups.iter().find_map(|key| value[key].as_object()).or_else(|| {
        value["mcp"]["servers"].as_object()
    });
    let single = value.get("command").is_some() || value.get("url").is_some();
    let entries: Vec<(String, Value)> = match all {
        Some(all) => all.iter().map(|(name, one)| (name.clone(), one.clone())).collect(),
        None if single => vec![(String::new(), value.clone())],
        None => value.as_object().into_iter().flatten().map(|(name, one)| (name.clone(), one.clone())).collect(),
    };
    let texts = |value: &Value| -> BTreeMap<String, String> {
        value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.clone(), value.as_str().map_or_else(|| value.to_string(), str::to_string)))
            .collect()
    };
    let mut servers = Vec::new();
    for (name, one) in entries {
        let name = capital(&name);
        let link = ["url", "serverUrl", "httpUrl"].iter().find_map(|key| one[key].as_str());
        servers.push(match (link, &one["command"]) {
            (Some(link), _) => linked(&name, link, texts(&one["headers"]))?,
            (None, Value::String(command)) => {
                let mut args: Vec<String> =
                    one["args"].as_array().into_iter().flatten().filter_map(|arg| arg.as_str().map(str::to_string)).collect();
                let mut command = command.clone();
                if args.is_empty() && command.contains(' ') && !std::path::Path::new(&command).exists() {
                    args = words_of(&command);
                    command = args.remove(0);
                }
                let name = if name.is_empty() { program_name(&args) } else { name };
                program(&name, command, args, texts(&one["env"]))?
            }
            _ => return Err("This configuration has no link and no command".into()),
        });
    }
    if servers.is_empty() { Err("This configuration has no services in it".into()) } else { Ok(servers) }
}

pub fn search(words: &str) -> Result<Vec<Found>, String> {
    let request = crate::net::shared(8, 15)
        .get(REGISTRY)
        .query("search", words)
        .query("version", "latest")
        .query("limit", "60");
    let answer = crate::net::call(request).map_err(|failure| failure.to_string())?;
    let found: Value = serde_json::from_reader(answer.into_reader().take(LARGEST)).map_err(|_| crate::net::LOST.to_string())?;
    Ok(listed(&found, words))
}

pub fn listed(found: &Value, words: &str) -> Vec<Found> {
    let wanted = words.to_lowercase();
    let mut all: Vec<(usize, Found)> = found["servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let server = &entry["server"];
            let url = server["remotes"].as_array()?.iter().find_map(|remote| {
                let url = remote["url"].as_str().filter(|_| remote["type"] == "streamable-http")?;
                let asks = remote["headers"].as_array().is_some_and(|all| {
                    all.iter().any(|one| one["isRequired"] == true && !one["name"].as_str().unwrap_or_default().eq_ignore_ascii_case("authorization"))
                });
                (url.starts_with("https://") && is_public(url) && !url.contains('{') && !asks).then_some(url)
            })?;
            let full = server["name"].as_str()?;
            let (space, short) = full.split_once('/').unwrap_or((full, full));
            let maker = match space.strip_prefix("io.github.") {
                Some(person) => format!("{person} on GitHub"),
                None => space.split('.').rev().collect::<Vec<_>>().join("."),
            };
            let named = if PLAIN_NAMES.contains(&short) { space.rsplit('.').next().unwrap_or(short) } else { short };
            let title = server["title"].as_str().filter(|title| !title.is_empty()).map_or_else(|| capital(named), str::to_string);
            let owner = space.split('.').any(|part| part == wanted) && !space.starts_with("io.github.");
            let rank = if owner { 0 } else if title.to_lowercase().contains(&wanted) { 1 } else { 2 };
            let about = plain(server["description"].as_str().unwrap_or_default(), 160);
            Some((rank, Found { name: plain(&title, 40), about, url: url.to_string(), maker: plain(&maker, 60) }))
        })
        .collect();
    all.sort_by_key(|(rank, _)| *rank);
    let mut known = std::collections::HashSet::new();
    all.into_iter().map(|(_, one)| one).filter(|one| known.insert(one.url.clone())).take(MOST).collect()
}

impl Found {
    pub fn server(&self) -> Server {
        Server::new(&self.name, Way::Link { url: self.url.clone(), headers: BTreeMap::new() })
    }
}
