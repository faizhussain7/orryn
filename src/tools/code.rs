use chrono::{DateTime, Duration, Local, TimeZone};
use serde_json::{Value, json};

use super::registry::{ONLINE, TOOLS, offered_here, tool_parameters_schema};
use super::{DevicePerm, ToolCall, ToolOutput, check_permission, permission_needed_output, at_files, plain_output, whole_file};
use crate::files::{Entry, Hit};
use crate::sandbox::Tool;

pub const CODE: &str = "run_code";
const LISTED: usize = 5_000;
const INSIDE: &[&str] = &[
    "device_info",
    "find_contacts",
    "list_events",
    "add_event",
    "find_files",
    "list_folder",
    "find_in_files",
    "read_file",
    "write_file",
    "edit_file",
    "workbench",
    "run_command",
    "command_output",
    "search_chats",
    "browse",
];
const GIVES: &[(&str, &str)] = &[
    ("find_files", "[{path, folder, bytes, changed}]"),
    ("list_folder", "[{path, folder, bytes, changed}]"),
    ("read_file", "the whole text"),
    ("find_in_files", "[{path, lines: [{line, text}]}]"),
    ("find_contacts", "[{name, phones, emails}]"),
    ("list_events", "[{title, start, end, all_day, location, notes}]"),
    ("run_command", "what it printed"),
];

type Found = Result<(String, Value), Box<ToolOutput>>;

pub(super) fn fields(schema: &Value) -> Vec<String> {
    let needed: Vec<&str> = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let rest = schema["properties"].as_object().into_iter().flatten().map(|(key, _)| key.as_str());
    needed.iter().copied().chain(rest.filter(|key| !needed.contains(key))).map(str::to_string).collect()
}

pub(super) fn own(device: bool, web: bool) -> Vec<Tool> {
    TOOLS
        .iter()
        .filter(|spec| INSIDE.contains(&spec.name) && offered_here(spec.name))
        .filter(|spec| if ONLINE.contains(&spec.name) { web } else { device })
        .map(|spec| Tool { name: spec.name.into(), fields: fields(&tool_parameters_schema(spec.name)) })
        .collect()
}

pub(super) fn schema(own: &[Tool], services: bool, direct: bool) -> Value {
    let has = |name: &str| own.iter().any(|tool| tool.name == name);
    let names: Vec<&str> = own.iter().map(|tool| tool.name.as_str()).collect();
    let gives: Vec<String> =
        GIVES.iter().filter(|(name, _)| has(name)).map(|(name, shape)| format!("{name} gives {shape}")).collect();
    let mut about = String::from(
        "Runs one short JavaScript program that calls your tools as functions and returns only what it prints. Use it for work with many calls, a loop, sums, or long results of which you need a part. For one or two calls use the tools themselves.",
    );
    if !names.is_empty() {
        about.push_str(&format!(" Functions, with the same arguments as the tools: {}.", names.join(", ")));
    }
    if services {
        let how = if direct { "" } else { " Find their names with find_tools first." };
        about.push_str(&format!(" The tools of connected services are functions too and give an object or text.{how}"));
    }
    if !gives.is_empty() {
        about.push_str(&format!(" {}. The others give text.", gives.join(", ")));
    }
    about.push_str(" A function that fails throws an Error. Show results with print(). There is no other access to files, the network or the device.");
    json!({ "type": "function", "function": {
        "name": CODE,
        "description": about,
        "parameters": {
            "type": "object",
            "properties": {
                "about": { "type": "string", "description": "What it does, in a few words for the user, in their language" },
                "code": { "type": "string" },
            },
            "required": ["about", "code"],
        },
    } })
}

impl ToolCall {
    pub fn inside_code(&self) -> bool {
        !matches!(
            self,
            Self::UseApp { .. }
                | Self::Screenshot { .. }
                | Self::Control { .. }
                | Self::Step(_)
                | Self::Browser { .. }
                | Self::Plan { .. }
                | Self::AskUser { .. }
                | Self::AskHelper { .. }
                | Self::AskDevice { .. }
                | Self::Routine(_)
                | Self::Skill { .. }
                | Self::FindTools { .. }
                | Self::NotConnected(_)
                | Self::FindPictures { .. }
                | Self::RequestPermission { .. }
                | Self::OpenApp { .. }
                | Self::Code { .. }
        )
    }
}

pub fn call(name: &str, arguments: &Value) -> Result<ToolCall, String> {
    let written = json!({ "name": name, "arguments": arguments });
    super::calls::read_value(&written).unwrap_or_else(|| Err(format!("There is no tool {name}")))
}

fn listed(entries: &[Entry]) -> Value {
    let row = |entry: &Entry| {
        let changed = entry.changed.map(|at| DateTime::<Local>::from(at).to_rfc3339());
        json!({ "path": entry.path, "folder": entry.folder, "bytes": entry.size, "changed": changed })
    };
    entries.iter().map(row).collect()
}

fn lines(hit: &Hit) -> Value {
    let lines: Vec<Value> = hit.lines.iter().map(|line| json!({ "line": line.number, "text": line.text })).collect();
    json!({ "path": hit.entry.path, "lines": lines })
}

fn files(place: &str, look: impl FnOnce() -> Result<(String, Value), String>) -> Found {
    let mut found = None;
    let out = at_files(place, || {
        found = Some(look()?);
        Ok(plain_output("Read", true, String::new()))
    });
    found.ok_or_else(|| Box::new(out))
}

fn people(query: &str) -> Found {
    if !check_permission(DevicePerm::Contacts) {
        return Err(Box::new(permission_needed_output(DevicePerm::Contacts, DevicePerm::Contacts.subtitle())));
    }
    let found = crate::platform::contacts::search(query.trim())
        .map_err(|problem| Box::new(plain_output("Contacts lookup failed", false, problem)))?;
    let rows = found.iter().map(|one| {
        let phones: Vec<&str> = one.phones.iter().map(|phone| phone.number.as_str()).collect();
        json!({ "name": one.display_name, "phones": phones, "emails": one.emails })
    });
    Ok((format!("Looked through {} contacts", found.len()), rows.collect()))
}

fn events(days: i64) -> Found {
    if !check_permission(DevicePerm::Calendar) {
        return Err(Box::new(permission_needed_output(DevicePerm::Calendar, DevicePerm::Calendar.subtitle())));
    }
    let now = Local::now();
    let end = now + Duration::days(days.max(1));
    let mut found = crate::platform::calendar::events(now.timestamp_millis(), end.timestamp_millis())
        .map_err(|problem| Box::new(plain_output("Calendar read failed", false, problem)))?;
    found.sort_by_key(|event| event.start_ms);
    let at = |ms: i64| Local.timestamp_millis_opt(ms).single().map(|at| at.to_rfc3339());
    let rows = found.iter().map(|event| {
        json!({
            "title": event.title,
            "start": at(event.start_ms),
            "end": at(event.end_ms),
            "all_day": event.all_day,
            "location": event.location,
            "notes": event.description,
        })
    });
    Ok((format!("Looked through {} events", found.len()), rows.collect()))
}

pub fn data(call: &ToolCall) -> Option<Found> {
    Some(match call {
        ToolCall::FindFiles { query } => files("", || {
            let found = crate::files::find(query, LISTED)?;
            Ok((format!("Found {} files", found.len()), listed(&found)))
        }),
        ToolCall::ListFolder { path } => files(path, || {
            let (folder, found, _) = crate::files::list(path, LISTED)?;
            Ok((format!("Listed {}", if folder.is_empty() { "your files" } else { &folder }), listed(&found)))
        }),
        ToolCall::ReadFile { path, part: 0 } => whole_file(path).map(|(path, text)| (format!("Read {path}"), text.into())),
        ToolCall::ReadFile { path, part } => files(path, || {
            let page = crate::files::read(path, *part)?;
            Ok((format!("Read {}", page.path), page.body.into()))
        }),
        ToolCall::SearchText { text, place } => files(place, || {
            let looked = crate::files::search(text, place)?;
            Ok((format!("Looked inside files for \"{text}\""), looked.hits.iter().map(lines).collect()))
        }),
        ToolCall::SearchContacts { query } => people(query),
        ToolCall::ListCalendar { days } => events(*days),
        _ => return None,
    })
}

pub fn answer(call: &ToolCall, out: &ToolOutput) -> Value {
    match call {
        ToolCall::Service(_) => {
            let text = out.fallback_reply.trim();
            serde_json::from_str(text).ok().filter(|value: &Value| value.is_object() || value.is_array()).unwrap_or_else(|| text.into())
        }
        ToolCall::RunCommand(_) | ToolCall::CommandOutput(_) => {
            let inside = out.llm_context.split_once("```\n").and_then(|(_, rest)| rest.rsplit_once("\n```"));
            inside.map_or("", |(text, _)| text).into()
        }
        _ => out.llm_context.as_str().into(),
    }
}
