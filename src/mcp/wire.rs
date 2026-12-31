use std::collections::HashSet;
use std::io::BufRead;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::{Answer, Challenge, Fault, Tool, view};
use crate::skills::served;

pub const MODERN: &str = "2026-07-28";
pub const OLDER: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
pub const UNSUPPORTED: i64 = -32022;

pub const NO_METHOD: i64 = -32601;
const MODERN_FAULTS: [i64; 3] = [-32020, -32021, UNSUPPORTED];
const LONGEST_NAME: usize = 128;
const LONGEST_ABOUT: usize = 1_200;
const LARGEST_SHAPE: usize = 24_000;
const MOST_PICTURES: usize = 6;

pub fn client() -> Value {
    json!({ "name": "Orryn", "version": env!("CARGO_PKG_VERSION") })
}

pub fn request(id: u64, method: &str, mut params: Value, version: &str) -> Value {
    if version == MODERN {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": version,
            "io.modelcontextprotocol/clientInfo": client(),
            "io.modelcontextprotocol/clientCapabilities": view::declared(),
        });
    }
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub fn notice(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub fn hello(id: u64) -> Value {
    let params = json!({ "protocolVersion": OLDER[0], "capabilities": view::declared(), "clientInfo": client() });
    request(id, "initialize", params, OLDER[0])
}

pub fn reply_to(message: &Value) -> Option<Value> {
    let (id, method) = (message.get("id")?, message["method"].as_str()?);
    Some(match method {
        "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": NO_METHOD, "message": "Orryn does not offer this" },
        }),
    })
}

pub fn result(message: &Value) -> Result<Value, Fault> {
    if let Some(error) = message.get("error") {
        return Err(Fault::Rpc {
            code: error["code"].as_i64().unwrap_or_default(),
            message: plain(error["message"].as_str().unwrap_or("The service gave no reason"), 300),
            data: error["data"].clone(),
        });
    }
    Ok(message["result"].clone())
}

pub fn answers(message: &Value, id: u64) -> bool {
    message.get("method").is_none() && (message["id"] == id || message["id"].as_str().is_some_and(|given| given.parse() == Ok(id)))
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Can {
    pub skills: bool,
    pub prompts: bool,
    pub files: bool,
}

impl Can {
    pub fn new(told: &Value) -> Self {
        let can = &told["capabilities"];
        let files = can["resources"].is_object();
        Self { skills: files && can["extensions"][served::EXTENSION].is_object(), prompts: can["prompts"].is_object(), files }
    }

    pub fn older(welcome: &Value) -> Self {
        Self { skills: false, ..Self::new(welcome) }
    }
}

pub enum Era {
    Modern,
    Older,
}

pub fn era(discovered: Result<Value, Fault>) -> Result<Era, Fault> {
    let choose = |versions: &Value| {
        let known = |version: &str| versions.as_array().is_some_and(|all| all.iter().any(|one| one == version));
        if known(MODERN) {
            Ok(Era::Modern)
        } else if OLDER.iter().any(|version| known(version)) {
            Ok(Era::Older)
        } else {
            Err(Fault::Said("This service needs a newer Orryn".into()))
        }
    };
    match discovered {
        Ok(found) if found["supportedVersions"].is_array() => choose(&found["supportedVersions"]),
        Ok(_) => Ok(Era::Older),
        Err(Fault::Rpc { code: UNSUPPORTED, data, .. }) => choose(&data["supported"]),
        Err(fault @ Fault::Rpc { code, .. }) if MODERN_FAULTS.contains(&code) => Err(fault),
        Err(Fault::Rpc { .. } | Fault::Http(_)) => Ok(Era::Older),
        Err(fault) => Err(fault),
    }
}

pub fn agreed(welcome: &Value) -> Result<&'static str, Fault> {
    let version = welcome["protocolVersion"].as_str().unwrap_or_default();
    OLDER
        .into_iter()
        .find(|known| *known == version)
        .ok_or_else(|| Fault::Said("This service speaks a version of MCP that Orryn does not know".into()))
}

pub fn events(from: impl BufRead, mut each: impl FnMut(&str) -> bool) -> std::io::Result<()> {
    let mut data = String::new();
    for line in from.lines() {
        let line = line?;
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            if !data.is_empty() && !each(data.trim_end_matches('\n')) {
                return Ok(());
            }
            data.clear();
        } else if let Some(rest) = line.strip_prefix("data:") {
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            data.push('\n');
        }
    }
    if !data.is_empty() {
        each(data.trim_end_matches('\n'));
    }
    Ok(())
}

pub fn challenge(header: &str) -> Challenge {
    let mut found = Challenge::default();
    let mut rest = header;
    while let Some((before, after)) = rest.split_once('=') {
        let key = before.rsplit([',', ' ', '\t']).next().unwrap_or_default().to_ascii_lowercase();
        let after = after.trim_start();
        let (value, left) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => after.split_at(after.find([',', ' ']).unwrap_or(after.len())),
        };
        match key.as_str() {
            "resource_metadata" => found.metadata = Some(value.to_string()),
            "scope" => found.scope = Some(value.to_string()).filter(|scope| !scope.is_empty()),
            "error" => found.error = value.to_string(),
            _ => {}
        }
        rest = left;
    }
    found
}

fn token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

fn marks(schema: &Value) -> usize {
    match schema {
        Value::Object(fields) => {
            usize::from(fields.get("x-mcp-header").is_some_and(|mark| !mark.is_object()))
                + fields.values().map(marks).sum::<usize>()
        }
        Value::Array(items) => items.iter().map(marks).sum(),
        _ => 0,
    }
}

fn mirrors(schema: &Value, path: &[String], found: &mut Vec<(Vec<String>, String, String)>) {
    for (key, spec) in schema["properties"].as_object().into_iter().flatten() {
        let mut here = path.to_vec();
        here.push(key.clone());
        if let Some(name) = spec["x-mcp-header"].as_str() {
            let kind = spec["type"].as_str().unwrap_or_default().to_string();
            found.push((here.clone(), name.to_string(), kind));
        }
        mirrors(spec, &here, found);
    }
}

pub fn mirrorable(schema: &Value) -> bool {
    let mut found = Vec::new();
    mirrors(schema, &[], &mut found);
    let mut names = HashSet::new();
    found.len() == marks(schema)
        && found.iter().all(|(_, name, kind)| {
            token(name)
                && ["string", "integer", "boolean"].contains(&kind.as_str())
                && names.insert(name.to_ascii_lowercase())
        })
}

pub fn mirrored(schema: &Value, args: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    mirrors(schema, &[], &mut found);
    found
        .into_iter()
        .filter_map(|(path, name, _)| {
            let value = path.iter().try_fold(args, |at, key| at.get(key))?;
            let value = match value {
                Value::String(text) => text.clone(),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => return None,
            };
            Some((format!("Mcp-Param-{name}"), header_value(&value)))
        })
        .collect()
}

pub fn header_value(text: &str) -> String {
    let safe = text.bytes().all(|b| (0x20..0x7f).contains(&b)) && text.trim() == text;
    if safe && !text.starts_with("=?base64?") {
        text.to_string()
    } else {
        format!("=?base64?{}?=", STANDARD.encode(text))
    }
}

pub fn plain(text: &str, most: usize) -> String {
    let clean: String = text.chars().filter(|c| !crate::tools::hidden(*c)).collect();
    clean.trim().chars().take(most).collect()
}

pub fn tools(result: &Value, mirrors_headers: bool) -> Vec<Tool> {
    let listed = result["tools"].as_array().into_iter().flatten();
    listed
        .filter_map(|tool| {
            let name = tool["name"].as_str().filter(|name| {
                !name.is_empty() && name.len() <= LONGEST_NAME && !name.chars().any(char::is_control)
            })?;
            let input = &tool["inputSchema"];
            if mirrors_headers && !mirrorable(input) || input.to_string().len() > LARGEST_SHAPE {
                return None;
            }
            let title = [&tool["title"], &tool["annotations"]["title"]].into_iter().find_map(Value::as_str);
            Some(Tool {
                name: name.to_string(),
                title: plain(title.unwrap_or_default(), 80),
                about: plain(tool["description"].as_str().unwrap_or_default(), LONGEST_ABOUT),
                input: input.clone(),
                reads: tool["annotations"]["readOnlyHint"] == true,
                view: view::link(tool),
                not_for_model: !view::seen_by(tool, "model"),
                not_for_pages: !view::seen_by(tool, "app"),
            })
        })
        .collect()
}

pub fn whole(result: &Value) -> Result<(), String> {
    if result["resultType"] == "input_required" {
        return Err("The service asked for more details in a way Orryn cannot answer yet".into());
    }
    Ok(())
}

pub fn answer(result: &Value) -> Result<Answer, Fault> {
    whole(result).map_err(Fault::Said)?;
    let mut parts = Vec::new();
    let mut pictures = Vec::new();
    for part in result["content"].as_array().into_iter().flatten() {
        match part["type"].as_str().unwrap_or_default() {
            "text" => parts.push(part["text"].as_str().unwrap_or_default().to_string()),
            "image" if pictures.len() < MOST_PICTURES => {
                pictures.extend(part["data"].as_str().and_then(|data| STANDARD.decode(data).ok()));
            }
            "resource_link" => {
                let name = part["title"].as_str().or(part["name"].as_str()).unwrap_or("Link");
                parts.push(format!("{name}: {}", part["uri"].as_str().unwrap_or_default()));
            }
            "resource" => parts.extend(part["resource"]["text"].as_str().map(str::to_string)),
            _ => {}
        }
    }
    parts.retain(|part| !part.trim().is_empty());
    if parts.is_empty() && !result["structuredContent"].is_null() {
        parts.push(result["structuredContent"].to_string());
    }
    if !pictures.is_empty() {
        parts.push(format!("{} shown to the user.", if pictures.len() == 1 { "A picture is" } else { "Pictures are" }));
    }
    Ok(Answer { ok: result["isError"] != true, text: parts.join("\n\n"), pictures })
}
