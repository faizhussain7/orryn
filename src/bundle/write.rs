use std::io::{Cursor, Write};

use serde_json::{Map, Value, json};
use url::Url;
use zip::write::SimpleFileOptions;

use super::{Bundle, MANIFEST, OWN, SERVICES, movable};
use crate::mcp::{Server, Way};
use crate::routines::{DAYS, Routine, Start, clock};
use crate::skills::name_of;

const TELLING: [&str; 7] = ["key", "token", "secret", "pass", "auth", "credential", "signature"];
const LONG: usize = 20;

fn telling(name: &str) -> bool {
    let name = name.to_lowercase();
    TELLING.iter().any(|word| name.contains(word))
}

fn random(text: &str) -> bool {
    let plain = text.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~+=".contains(c));
    let mixed = |part: &str| {
        let digits = part.chars().filter(char::is_ascii_digit).count();
        part.len() >= 8 && digits >= 2 && part.len() - digits >= 2
    };
    text.len() >= LONG && plain && text.split(['-', '_', '.', '~', '+', '=']).any(mixed)
}

fn slot(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    let name = name.trim_matches('_');
    format!("${{{}}}", if name.is_empty() { "KEY" } else { name })
}

fn link(url: &str) -> String {
    let Ok(parsed) = Url::parse(url) else {
        return url.to_string();
    };
    let path = parsed.path().split('/').map(|part| if random(part) { slot("KEY") } else { part.to_string() }).collect::<Vec<_>>().join("/");
    let pairs = parsed.query().unwrap_or_default().split('&').filter(|pair| !pair.is_empty()).map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if telling(name) || random(value) { format!("{name}={}", slot(name)) } else { pair.to_string() }
    });
    let pairs = pairs.collect::<Vec<_>>().join("&");
    format!("{}{path}{}{pairs}", parsed.origin().ascii_serialization(), if pairs.is_empty() { "" } else { "?" })
}

fn arguments(args: &[String]) -> Vec<String> {
    let mut hide: Option<String> = None;
    args.iter()
        .map(|arg| {
            if let Some(name) = hide.take().filter(|_| !arg.starts_with('-')) {
                return slot(&name);
            }
            match arg.split_once('=') {
                Some((name, value)) if telling(name) || random(value) || value.contains("://") && value.contains('@') => format!("{name}={}", slot(name)),
                None if arg.starts_with('-') && telling(arg) => {
                    hide = Some(arg.clone());
                    arg.clone()
                }
                _ if random(arg) || arg.contains("://") && arg.contains('@') => slot("KEY"),
                _ => arg.clone(),
            }
        })
        .collect()
}

fn blank<'a>(names: impl Iterator<Item = &'a String>) -> Map<String, Value> {
    names.map(|name| (name.clone(), json!(slot(name)))).collect()
}

fn service(server: &Server) -> Value {
    match &server.way {
        Way::Link { url, headers } => {
            let mut whole = json!({ "type": "http", "url": link(url) });
            if !headers.is_empty() {
                whole["headers"] = blank(headers.keys()).into();
            }
            whole
        }
        Way::Local { command, args, env } => {
            let mut whole = json!({ "command": command, "args": arguments(args) });
            if !env.is_empty() {
                whole["env"] = blank(env.keys()).into();
            }
            whole
        }
    }
}

pub fn keyless(server: &Server) -> bool {
    let told = service(server);
    !["url", "args"].iter().any(|part| told[*part].to_string().contains("${"))
}

fn routine(routine: &Routine) -> Value {
    let mut whole = json!({ "name": routine.name, "ask": routine.ask });
    if let Start::Every(minutes) = routine.start {
        whole["every"] = json!(minutes);
    } else if let Some(at) = routine.at {
        whole["at"] = json!(clock(at));
    }
    let days: Vec<&str> = DAYS.iter().enumerate().filter(|(day, _)| routine.days & (1 << day) != 0).map(|(_, name)| *name).collect();
    if (1..DAYS.len()).contains(&days.len()) {
        whole["days"] = json!(days);
    }
    whole
}

pub fn pack(bundle: &Bundle) -> Result<Vec<u8>, String> {
    let name = name_of(&bundle.name);
    if name.is_empty() {
        return Err("Give it a name".into());
    }
    if bundle.is_empty() {
        return Err("Choose at least one thing to put in it".into());
    }
    let failed = |error: zip::result::ZipError| format!("The bundle could not be made: {error}");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, options).map_err(failed)?;
        zip.write_all(bytes).map_err(|error| failed(error.into()))
    };
    let text = |value: Value| serde_json::to_vec_pretty(&value).map_err(|error| error.to_string());
    let about = if bundle.about.is_empty() { bundle.holds() } else { bundle.about.clone() };
    put(MANIFEST, &text(json!({ "name": name, "version": "1.0.0", "description": about }))?)?;
    for skill in &bundle.skills {
        for (path, bytes) in &skill.files {
            put(&format!("skills/{}/{path}", skill.name), bytes)?;
        }
    }
    if !bundle.services.is_empty() {
        let mut services = Map::new();
        for server in &bundle.services {
            services.insert(server.name.clone(), service(server));
        }
        put(SERVICES, &text(json!({ "mcpServers": services }))?)?;
    }
    let mut own = Map::new();
    let routines: Vec<Value> = bundle.routines.iter().filter(|one| movable(one)).map(routine).collect();
    if !routines.is_empty() {
        own.insert("routines".into(), routines.into());
    }
    if !bundle.limits.is_empty() {
        own.insert("limits".into(), json!(bundle.limits));
    }
    if !own.is_empty() {
        put(OWN, &text(own.into())?)?;
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}
