use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Bundle, MANIFEST, OWN, SERVICES};
use crate::mcp::{Server, add, plain};
use crate::routines::{DAYS, EVERY_DAY, Routine, SHORTEST, Start, minutes};
use crate::skills::limits::Limits;
use crate::skills::{Draft, get, name_of, written};

pub type Reader<'a> = dyn FnMut(&str, u64) -> Result<Option<Vec<u8>>, String> + 'a;

const LARGEST: u64 = 1024 * 1024;
const MOST_SERVICES: usize = 40;
const MOST_ROUTINES: usize = 20;
const MOST_COMMANDS: usize = 40;
const LONGEST_ASK: usize = 4_000;
const INSIDE: [&str; 3] = ["${CLAUDE_PLUGIN_ROOT}", "${CLAUDE_PLUGIN_DATA}", "${CLAUDE_PROJECT_DIR}"];
const ELSEWHERE: [&str; 5] = ["agents/", "hooks/", "output-styles/", "themes/", "monitors/"];

enum Left {
    Inside,
    Asks(String),
}

fn at(root: &str, path: &str) -> String {
    if root.is_empty() { path.to_string() } else { format!("{root}/{path}") }
}

fn within(folder: &str, root: &str) -> bool {
    root.is_empty() || folder == root || folder.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'))
}

fn roots(names: &[String], wanted: &dyn Fn(&str) -> bool) -> Vec<String> {
    let ends = |name: &str| {
        [MANIFEST, OWN].iter().find_map(|file| {
            let before = name.strip_suffix(file)?;
            (before.is_empty() || before.ends_with('/')).then(|| before.trim_end_matches('/').to_string())
        })
    };
    let all: BTreeSet<String> = names.iter().filter_map(|name| ends(name)).filter(|root| wanted(root)).collect();
    all.iter().filter(|root| !all.iter().any(|other| other != *root && within(root, other))).cloned().collect()
}

fn shallowest(names: &[String], wanted: &dyn Fn(&str) -> bool) -> String {
    let above = |name: &str| {
        let mut folders = vec![String::new()];
        folders.extend(name.match_indices('/').map(|(at, _)| name[..at].to_string()));
        folders
    };
    let first = names.first().and_then(|name| name.split_once('/')).map(|(first, _)| format!("{first}/"));
    let shared = first.filter(|first| names.iter().all(|name| name.starts_with(first.as_str())));
    let folders: BTreeSet<String> = names.iter().flat_map(|name| above(name)).collect();
    let fits = |folder: &&String| wanted(folder) && shared.as_ref().is_none_or(|shared| within(folder, shared.trim_end_matches('/')));
    folders.iter().filter(fits).min_by_key(|folder| folder.len()).cloned().unwrap_or_default()
}

fn filled(text: &str) -> Result<String, Left> {
    if INSIDE.iter().any(|own| text.contains(own)) {
        return Err(Left::Inside);
    }
    let mut whole = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        let Some((name, left)) = after.split_once('}') else { break };
        whole.push_str(before);
        match name.split_once(":-") {
            Some((_, usual)) => whole.push_str(usual),
            None => return Err(Left::Asks(name.trim_start_matches("user_config.").to_string())),
        }
        rest = left;
    }
    whole.push_str(rest);
    Ok(whole)
}

fn service(name: &str, given: &Value) -> Result<(Server, Option<String>), String> {
    let shown = plain(name, 40);
    let told = |left: Left| match left {
        Left::Inside => format!("{shown} is a program inside this bundle. Orryn does not run those, so it is left out"),
        Left::Asks(what) => format!("{shown} needs “{}”, which is not in the bundle. Add this service yourself in Settings, MCP", plain(&what, 60)),
    };
    let mut given = given.clone();
    let fields = given.as_object_mut().ok_or_else(|| format!("{shown} could not be read"))?;
    let mut note = None;
    for (key, value) in fields.iter_mut() {
        match value {
            Value::String(text) => *text = filled(text).map_err(told)?,
            Value::Array(all) => {
                for one in all {
                    if let Value::String(text) = one {
                        *text = filled(text).map_err(told)?;
                    }
                }
            }
            Value::Object(pairs) if key == "env" => {
                for value in pairs.values_mut() {
                    *value = match filled(value.as_str().unwrap_or_default()) {
                        Err(Left::Inside) => return Err(told(Left::Inside)),
                        Err(Left::Asks(_)) => json!(""),
                        Ok(_) if !value.is_string() => json!(value.to_string()),
                        Ok(text) => json!(text),
                    };
                }
            }
            Value::Object(pairs) if key == "headers" => {
                let blank: Vec<String> =
                    pairs.iter().filter(|(_, value)| filled(value.as_str().unwrap_or_default()).is_err()).map(|(name, _)| name.clone()).collect();
                pairs.retain(|name, _| !blank.contains(name));
                let other = blank.iter().find(|name| !name.eq_ignore_ascii_case(add::KEY));
                note = other.map(|name| format!("{shown} also needs the header “{}”. Fill it in under Settings, MCP", plain(name, 60)));
                for value in pairs.values_mut() {
                    if let Ok(text) = filled(value.as_str().unwrap_or_default()) {
                        *value = json!(text);
                    }
                }
            }
            _ => {}
        }
    }
    match add::read(&json!({ "mcpServers": { name: given } }).to_string()) {
        add::Given::Servers(mut servers) if servers.len() == 1 => Ok((servers.remove(0), note)),
        add::Given::Problem(problem) => Err(format!("{shown} is left out. {problem}")),
        _ => Err(format!("{shown} could not be read")),
    }
}

fn command(stem: &str, text: &str, source: &str) -> Option<Draft> {
    let draft = |text: String| get::draft(stem, vec![(crate::skills::PAGE.into(), text.into_bytes())], source).ok();
    let mut found = draft(text.to_string()).or_else(|| {
        let body = match text.trim_start().strip_prefix("---").and_then(|rest| rest.split_once("\n---")) {
            Some((_, body)) => body.split_once('\n').map_or("", |(_, body)| body),
            None => text,
        };
        let about = body.lines().map(|line| line.trim().trim_start_matches('#').trim()).find(|line| !line.is_empty())?;
        draft(written(&name_of(stem), about, body))
    })?;
    found.name = name_of(stem);
    (!found.name.is_empty()).then_some(found)
}

fn routine(given: &Value) -> Option<Routine> {
    let (name, ask) = (plain(given["name"].as_str()?, 60), plain(given["ask"].as_str()?, LONGEST_ASK));
    let start = match given["every"].as_u64() {
        Some(every) => Start::Every(u32::try_from(every).ok()?.max(SHORTEST)),
        None => Start::Time,
    };
    let at = given["at"].as_str().and_then(minutes);
    if name.is_empty() || ask.is_empty() || start == Start::Time && at.is_none() {
        return None;
    }
    let named = given["days"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let days = named.filter_map(|day| DAYS.iter().position(|known| known.eq_ignore_ascii_case(day))).fold(0, |all, day| all | 1 << day);
    Some(Routine { at, days: if days == 0 { EVERY_DAY } else { days }, on: false, ..Routine::new(&name, &ask, start) })
}

struct Inside<'a, 'b> {
    names: &'a [String],
    root: String,
    open: &'a mut Reader<'b>,
}

impl Inside<'_, '_> {
    fn json(&mut self, path: &str) -> Result<Option<Value>, String> {
        let path = path.trim_start_matches("./");
        let whole = at(&self.root, path);
        if !self.names.contains(&whole) {
            return Ok(None);
        }
        let bytes = (self.open)(&whole, LARGEST)?.filter(|bytes| bytes.len() as u64 <= LARGEST);
        let read = bytes.and_then(|bytes| serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok());
        read.map(Some).ok_or_else(|| format!("{path} in this bundle could not be read"))
    }

    fn services(&mut self, given: &Value, bundle: &mut Bundle) -> Result<(), String> {
        match given {
            Value::String(path) if !path.ends_with(".json") => bundle.notes.push("One of its services is a packed program. It is left out".into()),
            Value::String(path) => {
                if let Some(inner) = self.json(path)? {
                    self.services(&inner, bundle)?;
                }
            }
            Value::Array(all) => {
                for one in all.iter().take(MOST_SERVICES) {
                    self.services(one, bundle)?;
                }
            }
            Value::Object(all) => {
                let all = all.get("mcpServers").and_then(Value::as_object).unwrap_or(all);
                for (name, given) in all {
                    if bundle.services.len() >= MOST_SERVICES || bundle.services.iter().any(|known| known.name.eq_ignore_ascii_case(name)) {
                        continue;
                    }
                    match service(name, given) {
                        Ok((server, note)) => {
                            bundle.services.push(server);
                            bundle.notes.extend(note);
                        }
                        Err(note) => bundle.notes.push(note),
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn commands(&mut self, bundle: &mut Bundle) -> Result<(), String> {
        let folder = at(&self.root, "commands/");
        let pages = self.names.iter().filter(|name| name.starts_with(&folder) && name.ends_with(".md"));
        for name in pages.take(MOST_COMMANDS) {
            let stem = name.rsplit('/').next().unwrap_or(name).trim_end_matches(".md");
            let Some(bytes) = (self.open)(name, LARGEST)? else { continue };
            let known = |found: &Draft| bundle.skills.iter().any(|skill| skill.name == found.name);
            if let Some(found) = command(stem, &String::from_utf8_lossy(&bytes), &bundle.source).filter(|found| !known(found)) {
                bundle.skills.push(found);
            }
        }
        Ok(())
    }

    fn own(&mut self, bundle: &mut Bundle) -> Result<(), String> {
        let Some(given) = self.json(OWN)? else {
            return Ok(());
        };
        let routines = given["routines"].as_array().into_iter().flatten();
        bundle.routines = routines.filter_map(routine).take(MOST_ROUTINES).collect();
        let mut unknown = false;
        for (skill, powers) in given["limits"].as_object().into_iter().flatten() {
            let mut limits = Limits::new();
            for power in powers.as_array().into_iter().flatten() {
                match serde_json::from_value(power.clone()) {
                    Ok(power) => _ = limits.insert(power),
                    Err(_) => unknown = true,
                }
            }
            if !limits.is_empty() && bundle.skills.iter().any(|known| known.name == *skill) {
                bundle.limits.insert(skill.clone(), limits);
            }
        }
        if unknown {
            bundle.notes.push("It has a limit for a skill that this version of Orryn does not know".into());
        }
        Ok(())
    }
}

pub fn read(names: &[String], top: &str, source: &str, wanted: &dyn Fn(&str) -> bool, open: &mut Reader) -> Result<Bundle, String> {
    let mut bundle = Bundle { source: source.into(), limits: BTreeMap::new(), ..Bundle::default() };
    let roots = roots(names, wanted);
    if roots.len() > 1 {
        let some: Vec<&str> = roots.iter().map(|root| root.rsplit('/').next().unwrap_or(root)).take(6).collect();
        let more = if roots.len() > some.len() { " and more" } else { "" };
        bundle.notes.push(format!(
            "There are {} bundles in it: {}{more}. These are their skills. For the services of one, use the link of its own folder",
            roots.len(),
            some.join(", ")
        ));
        bundle.skills = get::drafts(names, top, source, wanted, open)?;
    } else {
        let root = roots.into_iter().next().unwrap_or_else(|| shallowest(names, wanted));
        bundle.skills = get::drafts(names, top, source, &|folder| wanted(folder) && within(folder, &root), open)?;
        for skill in &mut bundle.skills {
            if INSIDE.iter().any(|own| skill.text().contains(own)) {
                skill.warnings.push("It uses other files of this bundle, which are not kept with the skill. Parts of it may not work".into());
            }
        }
        let mut inside = Inside { names, root, open };
        let manifest = inside.json(MANIFEST)?.unwrap_or_default();
        bundle.name = plain(manifest["name"].as_str().unwrap_or_default(), 60);
        bundle.about = plain(manifest["description"].as_str().unwrap_or_default(), 300);
        bundle.maker = plain(manifest["author"]["name"].as_str().or(manifest["author"].as_str()).unwrap_or_default(), 60);
        inside.commands(&mut bundle)?;
        inside.services(&manifest["mcpServers"], &mut bundle)?;
        inside.services(&json!(SERVICES), &mut bundle)?;
        inside.own(&mut bundle)?;
        let other = |part: &&str| names.iter().any(|name| name.starts_with(&at(&inside.root, part)));
        if !bundle.name.is_empty() && ELSEWHERE.iter().any(|part| other(&part)) {
            bundle.notes.push("It also has parts that only Claude Code can use. They are left out".into());
        }
    }
    if !bundle.is_empty() {
        return Ok(bundle);
    }
    Err(bundle.notes.into_iter().next().unwrap_or_else(|| "There is no skill, service or routine in it".into()))
}
