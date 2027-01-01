use serde_json::Value;

use crate::controls::Setting;
use crate::notify::{Design, Link};

use crate::screen::steps;
use crate::web::{Search, Since};

use super::registry::{COMPUTER_FACTS, FACTS, PHONE_FACTS, TOOLS, fact, tool_parameters_schema};
use super::routines::Wish;
use super::trial::{Act, Trial};
use super::{DevicePerm, Look, Run, ToolCall, added, event_draft};

pub type Read = (crate::llm::ToolCallRecord, Result<ToolCall, String>);

const ON_SCREEN: &[&str] = &[
    "tap", "click", "double_tap", "double_click", "long_press", "right_click", "type", "type_text", "input_text",
    "press", "press_key", "key", "scroll", "scroll_down", "scroll_up", "swipe", "drag", "zoom", "look", "back",
    "go_back", "home", "go_home", "wait", "point",
];
const OPEN: &str = "<tool_call>";
const CLOSE: &str = "</tool_call>";
const MARKS: &[(&str, &str)] = &[
    ("<|tool_call>", "<tool_call|>"),
    ("<|tool_call_start|>", "<|tool_call_end|>"),
    ("<|tool_call|>", "<|/tool_call|>"),
    ("<start_function_call>", "<end_function_call>"),
];

pub fn contains_tool_start(text: &str) -> bool {
    let start = text.trim_start();
    let start = start.strip_prefix("```json").unwrap_or(start).trim_start();
    text.contains(OPEN)
        || MARKS.iter().any(|(open, _)| text.contains(open))
        || text.contains("<|python_tag|>")
        || text.contains("[TOOL_CALLS]")
        || text.contains("<function=")
        || text.contains("```tool")
        || (start.starts_with('{')
            && start
                .trim_start_matches(|c: char| c == '{' || c.is_whitespace())
                .starts_with("\"name\""))
        || written_call(text).is_some()
}

fn written_call(text: &str) -> Option<usize> {
    let names_a_tool = |rest: &str| {
        let value = rest
            .strip_prefix('{')?
            .trim_start()
            .strip_prefix("\"name\"")?
            .trim_start()
            .strip_prefix(':')?
            .trim_start()
            .strip_prefix('"')?;
        let (name, _) = value.split_once('"')?;
        known(name).then_some(())
    };
    text.match_indices('{').map(|(at, _)| at).find(|&at| {
        let line = text[..at].rsplit('\n').next().unwrap_or_default();
        line.trim().is_empty() && names_a_tool(&text[at..]).is_some()
    })
}

fn known(name: &str) -> bool {
    TOOLS.iter().any(|spec| spec.name == name && super::offered_here(name)) || added::knows(name)
}

fn every_name() -> Vec<String> {
    let own = TOOLS.iter().filter(|spec| super::offered_here(spec.name)).map(|spec| spec.name.to_string());
    own.chain(added::names()).collect()
}

fn first_json(text: &str) -> Option<Value> {
    serde_json::Deserializer::from_str(text)
        .into_iter::<Value>()
        .next()?
        .ok()
}

pub(super) fn loose_json(text: &str) -> Option<Value> {
    let text = &text[text.find(['{', '['])?..];
    let mut out = String::with_capacity(text.len() + 8);
    let mut open = Vec::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '\\' => match chars.peek() {
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => {
                        out.push(c);
                        out.extend(chars.next());
                    }
                    Some('u') => out.push(c),
                    _ => out.push_str("\\\\"),
                },
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                c if c.is_control() => {}
                _ => {
                    quoted = c != '"';
                    out.push(c);
                }
            }
            continue;
        }
        match c {
            '"' => quoted = true,
            '{' => open.push('}'),
            '[' => open.push(']'),
            '}' | ']' => {
                close(&mut out, &mut open, Some(c));
                if open.is_empty() {
                    break;
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    if quoted {
        return None;
    }
    close(&mut out, &mut open, None);
    serde_json::from_str(&out).ok()
}

fn close(out: &mut String, open: &mut Vec<char>, until: Option<char>) {
    while let Some(end) = open.pop() {
        out.truncate(out.trim_end().trim_end_matches(',').len());
        out.push(end);
        if until == Some(end) {
            break;
        }
    }
}

fn canonical(text: &str) -> String {
    let mut text = text.replace("<|python_tag|>", OPEN);
    for (open, close) in MARKS {
        text = text.replace(open, OPEN).replace(close, CLOSE);
    }
    text
}

fn scalar(raw: &str) -> Value {
    let raw = raw.trim();
    match raw {
        "True" => Value::Bool(true),
        "False" => Value::Bool(false),
        "None" => Value::Null,
        _ => serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string())),
    }
}

const QUOTES: [&str; 3] = ["<|\"|>", "<escape>", "\""];

fn braced_call(text: &str) -> Option<Value> {
    let (name, rest) = text.trim().strip_prefix("call:")?.split_once('{')?;
    let (args, _) = braced_fields(rest);
    Some(serde_json::json!({ "name": name.trim(), "arguments": args }))
}

fn braced_fields(mut rest: &str) -> (Value, &str) {
    let mut fields = serde_json::Map::new();
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        if let Some(after) = rest.strip_prefix('}') {
            return (Value::Object(fields), after);
        }
        let Some((key, value)) = rest.split_once(':') else {
            return (Value::Object(fields), "");
        };
        let key = QUOTES.iter().fold(key.to_string(), |key, quote| key.replace(quote, ""));
        let (found, after) = braced_value(value.trim_start());
        fields.insert(key.trim().to_string(), found);
        rest = after;
    }
}

fn braced_value(text: &str) -> (Value, &str) {
    if let Some(quote) = QUOTES.into_iter().find(|quote| text.starts_with(quote)) {
        let inner = &text[quote.len()..];
        let end = inner.find(quote).unwrap_or(inner.len());
        let after = inner[end..].strip_prefix(quote).unwrap_or_default();
        return (Value::String(inner[..end].to_string()), after);
    }
    if let Some(inner) = text.strip_prefix('{') {
        return braced_fields(inner);
    }
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut items = Vec::new();
        loop {
            rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
            if rest.is_empty() || rest.starts_with([']', '}']) {
                return (Value::Array(items), rest.strip_prefix(']').unwrap_or(rest));
            }
            let (item, after) = braced_value(rest);
            items.push(item);
            rest = after;
        }
    }
    let end = text.find([',', '}', ']']).unwrap_or(text.len());
    (scalar(&text[..end]), &text[end..])
}

fn python_calls(text: &str) -> Vec<Value> {
    let mut calls = Vec::new();
    let mut rest = text;
    while let Some((before, inner)) = rest.split_once('(') {
        let name = before
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
            .next()
            .unwrap_or_default();
        let mut args = serde_json::Map::new();
        let mut pieces = Vec::new();
        let (mut quote, mut escaped, mut deep, mut piece) = (None, false, 0usize, String::new());
        let mut end = inner.len();
        for (at, c) in inner.char_indices() {
            match quote {
                Some(_) if escaped => {
                    piece.push(if c == 'n' { '\n' } else { c });
                    escaped = false;
                }
                Some(_) if c == '\\' => escaped = true,
                Some(open) if c == open => {
                    quote = None;
                    piece.push('\u{1}');
                }
                None if c == '"' || c == '\'' => {
                    quote = Some(c);
                    piece.push('\u{1}');
                }
                None if deep == 0 && (c == ',' || c == ')') => {
                    pieces.push(std::mem::take(&mut piece));
                    if c == ')' {
                        end = at + 1;
                        break;
                    }
                }
                _ => {
                    match (quote, c) {
                        (None, '[' | '{' | '(') => deep += 1,
                        (None, ']' | '}' | ')') => deep = deep.saturating_sub(1),
                        _ => {}
                    }
                    piece.push(c);
                }
            }
        }
        for piece in pieces {
            if let Some((key, value)) = piece.split_once('=') {
                let value = value.trim();
                let found = match value.strip_prefix('\u{1}') {
                    Some(text) => Value::String(text.trim_end_matches('\u{1}').to_string()),
                    None if value.starts_with("[\u{1}") => value.split('\u{1}').skip(1).step_by(2).collect(),
                    None => scalar(value),
                };
                args.insert(key.trim().to_string(), found);
            }
        }
        if !name.is_empty() {
            calls.push(serde_json::json!({ "name": name, "arguments": args }));
        }
        rest = &inner[end..];
    }
    calls
}

fn push_tool_json(raw: &str, seq: &mut usize, calls: &mut Vec<Read>) {
    let Some(start) = raw.find(['{', '[']) else {
        return;
    };
    let raw = &raw[start..];
    let mut values: Vec<Value> = serde_json::Deserializer::from_str(raw)
        .into_iter::<Value>()
        .map_while(Result::ok)
        .collect();
    if values.is_empty() {
        values.extend(loose_json(raw));
    }
    for value in values {
        let items = match value {
            Value::Array(items) => items,
            one => vec![one],
        };
        for item in items {
            *seq += 1;
            calls.extend(parse_tool_value(&item, *seq));
        }
    }
}

pub fn extract_llm_tool_calls(text: &str) -> Vec<Read> {
    let text = canonical(text);
    let text = text.as_str();
    let mut calls = Vec::new();
    let mut seq = 0usize;

    let mut rest = text;
    while let Some(idx) = rest.find("<tool_call>") {
        let after = &rest[idx + 11..];
        let (body, next) = match after.find("</tool_call>") {
            Some(end) => (&after[..end], &after[end + 12..]),
            None => (after, ""),
        };
        let btrim = body.trim();
        let before = calls.len();
        if btrim.starts_with("<function=") {
            seq += 1;
            if let Some(pair) = parse_xml_function_call(btrim, seq) {
                calls.push(pair);
            }
        } else if btrim.starts_with("call:") {
            seq += 1;
            calls.extend(braced_call(btrim).and_then(|call| parse_tool_value(&call, seq)));
        } else if btrim.starts_with('{') || btrim.trim_start_matches('[').trim().starts_with('{') {
            push_tool_json(btrim, &mut seq, &mut calls);
        } else {
            for call in python_calls(btrim) {
                seq += 1;
                calls.extend(parse_tool_value(&call, seq));
            }
        }
        if calls.len() == before
            && let Some((steps, _)) = steps_so_far(&format!("{btrim}]")).filter(|(steps, _)| !steps.is_empty())
        {
            seq += 1;
            let call = serde_json::json!({ "name": "control", "arguments": { "steps": steps } });
            calls.extend(parse_tool_value(&call, seq));
        }
        if calls.len() == before
            && let Some(name) = every_name().into_iter().find(|name| btrim.contains(name.as_str()))
        {
            seq += 1;
            let record = crate::llm::ToolCallRecord {
                id: format!("call_{seq}"),
                name,
                arguments: serde_json::json!({}),
            };
            calls.push((record, Err(unread_call(btrim))));
        }
        rest = next;
    }

    if calls.is_empty() && text.contains("<function=") {
        let mut rest_xml = text;
        while let Some(idx) = rest_xml.find("<function=") {
            let after = &rest_xml[idx..];
            let (body, next) = match after.find("</function>") {
                Some(end) => (&after[..end + 11], &after[end + 11..]),
                None => (after, ""),
            };
            seq += 1;
            if let Some(pair) = parse_xml_function_call(body, seq) {
                calls.push(pair);
            }
            rest_xml = next;
        }
    }

    if calls.is_empty() && text.contains("[TOOL_CALLS]") {
        let mut rest_m = text;
        while let Some(idx) = rest_m.find("[TOOL_CALLS]") {
            let after = rest_m[idx + 12..].trim_start();
            if after.starts_with('[') || after.starts_with('{') {
                push_tool_json(after, &mut seq, &mut calls);
                break;
            }
            if let Some(args_idx) = after.find("[ARGS]") {
                let name = after[..args_idx].trim();
                let args_part = &after[args_idx + 6..];
                let (json_part, next) = match args_part.find("[TOOL_CALLS]") {
                    Some(n) => (&args_part[..n], &args_part[n..]),
                    None => (args_part, ""),
                };
                let args_val = serde_json::from_str(json_part.trim())
                    .ok()
                    .or_else(|| loose_json(json_part))
                    .unwrap_or_else(|| serde_json::json!({}));
                let synth = serde_json::json!({"name": name, "arguments": args_val});
                seq += 1;
                if let Some(pair) = parse_tool_value(&synth, seq) {
                    calls.push(pair);
                }
                rest_m = next;
            } else {
                break;
            }
        }
    }

    let mut rest_fence = text;
    while let Some(idx) = rest_fence.find("```tool") {
        let after = &rest_fence[idx + 7..];
        let after_nl = after.find('\n').map(|i| &after[i + 1..]).unwrap_or(after);
        let (body, next) = match after_nl.find("```") {
            Some(end) => (&after_nl[..end], &after_nl[end + 3..]),
            None => (after_nl, ""),
        };
        push_tool_json(body, &mut seq, &mut calls);
        rest_fence = next;
    }

    if calls.is_empty() {
        let trimmed = text.trim();
        let trimmed = trimmed.strip_prefix("```json").unwrap_or(trimmed);
        let trimmed = trimmed.trim_end_matches("```").trim();
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            push_tool_json(trimmed, &mut seq, &mut calls);
        } else if trimmed.trim_start_matches('[').split_once('(').is_some_and(|(name, _)| known(name)) {
            for call in python_calls(trimmed) {
                seq += 1;
                calls.extend(parse_tool_value(&call, seq));
            }
        }
    }

    if calls.is_empty()
        && let Some(call) = written_call(text)
            .and_then(|at| first_json(&text[at..]).or_else(|| loose_json(&text[at..])))
        && ["arguments", "args", "parameters"]
            .iter()
            .any(|key| call[key].is_object())
    {
        calls.extend(parse_tool_value(&call, seq + 1));
    }

    calls
}

pub fn steps_so_far(text: &str) -> Option<(Vec<String>, bool)> {
    let plain = QUOTES[..2].iter().fold(canonical(text), |text, quote| text.replace(quote, "\""));
    if !contains_tool_start(&plain) {
        return None;
    }
    let (before, after) = plain.split_once("control")?;
    if ["</tool_call>", "</function>", "}", ")"].iter().any(|end| before.contains(end)) {
        return None;
    }
    let after = &after[after.find("steps")? + "steps".len()..];
    let list = after.find('[')?;
    let between = |c: char| c.is_whitespace() || "\":=>".contains(c);
    if after.contains("control") || !after[..list].chars().all(between) {
        return None;
    }
    Some(steps::complete(&after[list + 1..]))
}

fn between_lines(text: &str) -> &str {
    let text = text.strip_prefix('\n').unwrap_or(text);
    text.strip_suffix('\n').unwrap_or(text)
}

fn parse_xml_function_call(raw: &str, seq: usize) -> Option<Read> {
    let start = raw.find("<function=")?;
    let after_name = &raw[start + 10..];
    let name_end = after_name.find('>')?;
    let name = after_name[..name_end].trim();
    let mut params = serde_json::Map::new();
    let mut rest = &after_name[name_end + 1..];
    while let Some(pidx) = rest.find("<parameter=") {
        let after_p = &rest[pidx + 11..];
        let Some(pend) = after_p.find('>') else {
            break;
        };
        let key = after_p[..pend].trim().to_string();
        let val_start = &after_p[pend + 1..];
        let (val_str, next) = match val_start.find("</parameter>") {
            Some(vclose) => (between_lines(&val_start[..vclose]), &val_start[vclose + 12..]),
            None => (between_lines(val_start), ""),
        };
        params.insert(key, Value::String(val_str.to_string()));
        rest = next;
    }
    let synth = serde_json::json!({
        "name": name,
        "arguments": Value::Object(params),
    });
    parse_tool_value(&synth, seq)
}

fn with_extras(args: &Value) -> Value {
    let mut args = args.clone();
    let Some(extras) = args["extras"].as_str().map(str::to_string) else {
        return args;
    };
    for part in extras.split(['\n', ';']) {
        let (key, value) = part.split_once(':').unwrap_or((part, "true"));
        let key = key.trim().trim_start_matches("- ").to_lowercase();
        if !key.is_empty() && args[&key].is_null() {
            args[&key] = value.trim().into();
        }
    }
    args
}

fn design(args: &Value) -> Design {
    let args = &with_extras(args);
    let text = |value: &Value, key: &str| match &value[key] {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    };
    let number = |key: &str| {
        text(args, key)
            .trim_end_matches('%')
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| *number >= 0.0)
    };
    let yes = |key: &str| {
        args[key] == true
            || args[key].as_str().is_some_and(|v| ["true", "yes"].contains(&v.to_lowercase().as_str()))
    };
    let items = |key: &str| match &args[key] {
        Value::Array(items) => items.clone(),
        Value::String(text) => {
            serde_json::from_str(text).unwrap_or_else(|_| text.lines().map(Value::from).collect())
        }
        _ => Vec::new(),
    };
    let title = text(args, "title");
    Design {
        title: if title.is_empty() {
            "Orryn".into()
        } else {
            title
        },
        body: text(args, "body"),
        subtitle: text(args, "subtitle"),
        image: text(args, "image"),
        icon: text(args, "icon"),
        lines: items("lines")
            .iter()
            .filter_map(Value::as_str)
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .take(7)
            .collect(),
        percent: number("progress").map(|number| number.min(100.0) as u8),
        color: text(args, "color"),
        timer: number("timer_seconds").map_or(0, |number| number.min(86_400.0) as u64),
        silent: yes("silent"),
        urgent: yes("urgent"),
        pinned: yes("pinned"),
        buttons: items("buttons")
            .iter()
            .map(|button| match button.as_str().and_then(|line| line.split_once(':')) {
                Some((label, link)) => Link {
                    label: label.trim().into(),
                    link: link.trim().into(),
                },
                None => Link {
                    label: text(button, "label"),
                    link: text(button, "link"),
                },
            })
            .collect(),
        tag: text(args, "tag"),
        ..Design::default()
    }
}

pub(super) fn read_value(written: &Value) -> Option<Result<ToolCall, String>> {
    parse_tool_value(written, 1).map(|(_, read)| read)
}

fn parse_tool_value(val: &Value, seq: usize) -> Option<Read> {
    let inner = val.get("function").unwrap_or(val);
    let raw_name = ["name", "tool", "tool_name"]
        .iter()
        .find_map(|key| inner.get(key)?.as_str())?
        .trim();
    let name = raw_name.to_ascii_lowercase();
    let given = ["arguments", "args", "parameters"]
        .iter()
        .find_map(|key| inner.get(key));
    let call_id = val
        .get("id")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("call_{seq}"));
    let service = |read: Result<ToolCall, String>| {
        let arguments = match &read {
            Ok(ToolCall::Service(one)) if name != added::USE => one.arguments.clone(),
            _ => fitted_to(None, given, inner),
        };
        Some((crate::llm::ToolCallRecord { id: call_id.clone(), name: raw_name.to_string(), arguments }, read))
    };
    if let Some(read) = added::read(&name, given, inner) {
        return service(read);
    }
    let args = fitted(&name, given, inner);

    let arg_str = |k: &str| -> String {
        match args.get(k) {
            Some(Value::String(text)) => text.trim().to_string(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        }
    };
    let arg_yes = |k: &str| {
        args.get(k).is_some_and(|value| {
            value == true
                || value
                    .as_str()
                    .is_some_and(|text| text.trim().eq_ignore_ascii_case("true"))
        })
    };
    let arg_i64 = |k: &str, default: i64| -> i64 {
        args.get(k)
            .and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
            })
            .unwrap_or(default)
    };

    let tc = match name.as_str() {
        "device_info" => Some(fact(&arg_str("about")).unwrap_or(ToolCall::DeviceStatus)),
        "list_permissions" | "check_permissions" | "permissions" => Some(ToolCall::ListPermissions),
        "list_tools" | "tools" => Some(ToolCall::ListTools),
        "request_permission" => {
            let p_str = arg_str("permission");
            DevicePerm::from_key(&p_str).map(|perm| ToolCall::RequestPermission { perm })
        }
        "find_contacts" | "search_contacts" | "get_contacts" | "contacts" => {
            Some(ToolCall::SearchContacts {
                query: [arg_str("name"), arg_str("query")].concat(),
            })
        }
        "list_events" | "list_calendar" | "get_calendar" | "calendar" => {
            Some(ToolCall::ListCalendar {
                days: arg_i64("days", 7).clamp(1, super::FARTHEST_DAY),
            })
        }
        "add_event" | "create_calendar_event" | "add_calendar_event" => {
            let title = arg_str("title");
            let when = arg_str("when");
            let loc = arg_str("location");
            match crate::routines::said::first(&when, chrono::Local::now()) {
                Ok(start) => Some(event_draft(title, start, Some(loc).filter(|place| !place.is_empty()))),
                Err(problem) => return service(Err(problem)),
            }
        }
        "get_location" | "location" => Some(ToolCall::GetLocation),
        "list_photos" | "get_photos" | "photos" => Some(ToolCall::ListPhotos {
            limit: arg_i64("limit", 8).clamp(1, 12) as i32,
        }),
        "bluetooth_status" | "get_bluetooth" | "bluetooth" => Some(ToolCall::BluetoothStatus),
        "phone_status" | "get_phone_info" | "phone" | "sim_status" => Some(ToolCall::PhoneStatus),
        "sensors_status" | "get_sensors" | "sensors" => Some(ToolCall::SensorsStatus),
        "hardware_status" | "camera_status" | "microphone_status" => Some(ToolCall::HardwareStatus),
        "show_notification" | "send_reminder" | "remind" => Some(ToolCall::SendReminder {
            design: Box::new(design(&args)),
        }),
        "read_clipboard" | "get_clipboard" | "clipboard" => Some(ToolCall::ReadClipboard),
        "open_maps" | "maps" => {
            let q = arg_str("query");
            if q.is_empty() {
                None
            } else {
                Some(ToolCall::OpenMaps { query: q })
            }
        }
        "find_files" | "search_files" => Some(ToolCall::FindFiles {
            query: arg_str("query"),
            part: arg_i64("part", 1).max(1) as usize,
        }),
        "list_folder" | "list_files" => Some(ToolCall::ListFolder {
            path: arg_str("path"),
            part: arg_i64("part", 1).max(1) as usize,
        }),
        "read_file" => {
            let path = arg_str("path");
            let part = arg_i64("part", 0).max(0) as usize;
            let link = path.contains("://").then(|| crate::browse::address(&path)).flatten();
            match link {
                Some(url) => Some(ToolCall::ReadPage { urls: vec![url], find: String::new(), part }),
                None => (!path.is_empty()).then_some(ToolCall::ReadFile { path, part }),
            }
        }
        "find_in_files" | "search_in_files" | "grep" => {
            let text = [arg_str("text"), arg_str("query"), arg_str("pattern")].concat();
            let place = [arg_str("folder"), arg_str("path")].concat();
            (!text.is_empty()).then_some(ToolCall::SearchText { text, place })
        }
        "open_file" => {
            let path = arg_str("path");
            (!path.is_empty()).then_some(ToolCall::OpenFile { path })
        }
        "open_app" | "launch_app" => {
            let name = arg_str("name");
            (!name.is_empty()).then_some(ToolCall::OpenApp { name })
        }
        "change_setting" | "set_setting" => {
            let value = match args.get("value") {
                Some(Value::String(value)) => value.clone(),
                Some(Value::Null) | None => String::new(),
                Some(other) => other.to_string(),
            };
            Setting::named(&arg_str("setting")).and_then(|setting| {
                let value = setting.value(&value)?;
                Some(ToolCall::ChangeSetting { setting, value })
            })
        }
        "use_app" => {
            let app = [arg_str("app"), arg_str("name")].concat();
            let task = arg_str("task");
            let ours = ["orryn browser", "orryn's browser"].contains(&app.to_lowercase().trim());
            let link = [arg_str("link"), arg_str("url"), arg_str("site")]
                .iter()
                .map(String::as_str)
                .chain(task.split_whitespace().filter(|_| ours))
                .filter(|_| ours || crate::screen::browser(&app))
                .find_map(crate::browse::address)
                .unwrap_or_default();
            (!app.is_empty()).then(|| {
                if ours && !(link.is_empty() && task.is_empty()) {
                    on_web(if link.is_empty() { &task } else { &link }, task.clone(), Since::Any)
                } else if link.is_empty() && only_opens(&task, &app) {
                    ToolCall::OpenApp { name: app }
                } else {
                    ToolCall::UseApp { app, task, link }
                }
            })
        }
        "screenshot" | "take_screenshot" | "capture_screen" => {
            let to = ["send_to", "share_to", "to"].iter().map(|key| arg_str(key)).find(|to| !to.is_empty());
            Some(ToolCall::Screenshot { to: to.unwrap_or_default() })
        }
        "control" => {
            let given = ["steps", "step", "actions", "action"].iter().find_map(|key| args.get(*key));
            let (steps, problem) = steps::read_all(given.unwrap_or(&Value::Null));
            Some(ToolCall::Control { steps, problem })
        }
        "browser" if arg_str("action").eq_ignore_ascii_case("tab_open") => {
            let target = ["text", "target", "url"].iter().map(|key| arg_str(key)).find(|text| !text.is_empty());
            let number = Some(arg_i64("item", 0)).filter(|number| *number > 0).map(|number| number.to_string());
            target.or(number).map(|target| on_web(&target, arg_str("find"), Since::Any).beside())
        }
        "browser" if crate::browse::READY => {
            let action = arg_str("action").to_ascii_lowercase();
            let mut text = arg_str("text");
            let mut fields = ["fields", "values", "form"].iter().find_map(|key| args.get(*key)).map(fields_given).unwrap_or_default();
            if action == "fill" && fields.is_empty() && text.contains('=') {
                fields = fields_given(&Value::String(std::mem::take(&mut text)));
            }
            crate::browse::ACTIONS
                .contains(&action.as_str())
                .then(|| ToolCall::Browser {
                    action,
                    item: arg_i64("item", 0).max(0) as usize,
                    to: arg_i64("to", 0).max(0) as usize,
                    text,
                    selector: arg_str("selector"),
                    seconds: arg_i64("seconds", 8).max(1) as u64,
                    fields,
                })
        }
        verb if ON_SCREEN.contains(&verb) => {
            let mut step = args.clone();
            step["action"] = verb.into();
            let (steps, problem) = steps::read_all(&step);
            Some(ToolCall::Control { steps, problem })
        }
        "plan" | "update_plan" | "todo" | "todo_write" => Some(ToolCall::Plan {
            steps: ["steps", "plan", "todos", "tasks", "items"].iter().find_map(|key| args.get(*key)).map(plan_steps).unwrap_or_default(),
            done: arg_i64("done", 0).max(0) as usize,
        }),
        "ask_user" | "ask_question" | "ask_user_question" | "askuserquestion" => {
            let question: String = arg_str("question");
            let choices = args.get("choices").or_else(|| args.get("options")).and_then(Value::as_array);
            let mut known: Vec<String> = Vec::new();
            for choice in choices.into_iter().flatten() {
                let text = choice.as_str().or_else(|| choice.get("label")?.as_str()).unwrap_or_default();
                let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() && !known.contains(&text) {
                    known.push(text);
                }
            }
            (!question.is_empty() && known.len() > 1).then_some(ToolCall::AskUser { question, choices: known })
        }
        "ask_helper" | "delegate" | "subagent" | "sub_agent" | "run_agent" | "spawn_agent" | "task" => {
            let job = ["job", "task", "prompt", "question", "query", "description"]
                .iter()
                .map(|key| arg_str(key))
                .find(|job| !job.is_empty());
            job.map(|job| ToolCall::AskHelper { job })
        }
        "write_file" => {
            let path = arg_str("path");
            let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
            (!path.is_empty()).then(|| ToolCall::WriteFile {
                path,
                text: text.to_string(),
            })
        }
        "check_code" | "find_errors" | "diagnostics" | "lsp" => {
            let path = [arg_str("path"), arg_str("folder")].concat();
            let name = [arg_str("name"), arg_str("symbol")].concat();
            (!path.is_empty()).then(|| if name.is_empty() { ToolCall::CheckCode { path } } else { ToolCall::FindName { name, place: path } })
        }
        "routine" | "set_routine" | "schedule" => Some(ToolCall::Routine(Wish {
            name: arg_str("name"),
            task: arg_str("task"),
            when: arg_str("when"),
        })),
        "workbench" | "try_in_copy" => {
            let folder = ["folder", "path", "name", "copy"].iter().map(|key| arg_str(key)).find(|given| !given.is_empty());
            let act = Act::named(&[arg_str("do"), arg_str("action")].concat())?;
            Some(ToolCall::Trial(Trial { act, folder: folder.unwrap_or_default() }))
        }
        "edit_file" | "replace_in_file" | "str_replace" => {
            let path = arg_str("path");
            let whole = |keys: &[&str]| keys.iter().find_map(|key| args.get(*key)?.as_str()).map(str::to_string);
            let old = whole(&["old", "old_string", "old_text", "old_str"]).unwrap_or_default();
            whole(&["new", "new_string", "new_text", "new_str"])
                .filter(|_| !(path.is_empty() || old.is_empty()))
                .map(|new| ToolCall::EditFile { path, old, new, all: arg_yes("all") || arg_yes("replace_all") })
        }
        "browse" | "web" | "web_search" | "search_web" | "read_page" | "open_page"
        | "fetch_page" | "open_url" | "open_website" => {
            const TARGETS: &[&str] = &["target", "url", "link", "query", "search", "urls", "links", "targets"];
            let target = TARGETS.iter().map(|key| arg_str(key)).find(|value| !value.is_empty());
            let find = arg_str("find");
            let new_tab = arg_yes("new_tab");
            let since = Since::named(&arg_str("since"));
            let several = links(TARGETS.iter().find_map(|key| args.get(*key)));
            let one = if several.len() == 1 { several.first().cloned() } else { None };
            let many = (several.len() > 1).then(|| ToolCall::ReadPage { urls: several, find: find.clone(), part: 0 });
            many.or_else(|| one
                .or(target)
                .or_else(|| (!find.is_empty()).then(|| find.clone()))
                .map(|target| on_web(&target, find, since))
                .map(|call| if new_tab { call.beside() } else { call }))
        }
        "find_pictures" | "find_images" | "image_search" => {
            let about = [arg_str("about"), arg_str("query")].concat();
            (!about.is_empty()).then(|| ToolCall::FindPictures {
                about,
                count: arg_i64("count", 4).clamp(1, 12) as usize,
            })
        }
        "run_command" => {
            let command = arg_str("command");
            let folder = [arg_str("folder"), arg_str("cwd")].concat();
            (!command.is_empty()).then(|| ToolCall::RunCommand(Run { background: arg_yes("background"), unlocked: arg_yes("unlocked"), ..Run::within(&command, &folder) }))
        }
        "command_output" | "stop_command" => {
            let job = arg_i64("command", arg_i64("id", 0)).max(0) as u64;
            (job > 0).then(|| {
                ToolCall::CommandOutput(Look {
                    job,
                    part: arg_i64("part", 0).max(0) as usize,
                    wait: arg_i64("wait", 0).max(0) as u64,
                    until: arg_str("until"),
                    stop: name == "stop_command" || arg_yes("stop"),
                })
            })
        }
        "save_memory" => {
            let fact = arg_str("fact");
            if fact.is_empty() {
                None
            } else {
                Some(ToolCall::SaveMemory { fact })
            }
        }
        "search_chats" | "search_history" | "past_chats" => {
            let about = [arg_str("about"), arg_str("query")].concat();
            (!about.is_empty()).then_some(ToolCall::SearchChats { about })
        }
        "list_memories" | "get_memories" | "memories" => Some(ToolCall::ListMemories),
        other
            if FACTS.contains(&other)
                || PHONE_FACTS.contains(&other)
                || COMPUTER_FACTS.contains(&other)
                || other.ends_with("_status") =>
        {
            fact(other)
        }
        _ => None,
    };
    let tc = match tc {
        Some(call) => Ok(call),
        None if !known(&name) && let Some(read) = added::near(&name, given, inner) => return service(read),
        None => match nearest(&name) {
            Some(meant) => {
                let mut call = inner.clone();
                call["name"] = meant.into();
                return parse_tool_value(&call, seq).map(|(mut record, read)| {
                    record.id = call_id;
                    (record, read)
                });
            }
            None => Err(unfit_call(&name, &args)),
        },
    };

    Some((
        crate::llm::ToolCallRecord {
            id: call_id,
            name: raw_name.to_string(),
            arguments: args,
        },
        tc,
    ))
}

fn properties(name: &str) -> Option<(Value, Vec<String>)> {
    let spec = TOOLS.iter().find(|spec| spec.name == name)?;
    let schema = tool_parameters_schema(spec.name);
    let required = schema["required"]
        .as_array()?
        .iter()
        .filter_map(|key| key.as_str().map(str::to_string))
        .collect();
    Some((schema["properties"].clone(), required))
}

fn fitted(name: &str, given: Option<&Value>, whole: &Value) -> Value {
    fitted_to(properties(name), given, whole)
}

pub(super) fn fitted_to(shape: Option<(Value, Vec<String>)>, given: Option<&Value>, whole: &Value) -> Value {
    let only = shape
        .as_ref()
        .and_then(|(_, required)| <&[String; 1]>::try_from(&required[..]).ok())
        .map(|[key]| key.clone());
    let mut args = match given {
        Some(Value::Object(args)) => args.clone(),
        Some(Value::String(text)) => match loose_json(text) {
            Some(Value::Object(args)) => args,
            Some(list @ Value::Array(_)) => only.iter().map(|key| (key.clone(), list.clone())).collect(),
            _ => only
                .iter()
                .filter(|_| !text.trim().is_empty())
                .map(|key| (key.clone(), Value::from(text.trim())))
                .collect(),
        },
        Some(list @ Value::Array(_)) => only.iter().map(|key| (key.clone(), list.clone())).collect(),
        Some(_) => serde_json::Map::new(),
        None => whole
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, _)| !["name", "tool", "tool_name", "id", "type"].contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    };
    if let (Some(key), Some((known, _))) = (only, shape)
        && args.len() == 1
        && let Some((found, value)) = args.iter().next()
        && known.get(found).is_none()
        && (value.is_string() || value.is_number())
    {
        let value = value.clone();
        args.insert(key, value);
    }
    Value::Object(args)
}

fn nearest(name: &str) -> Option<&'static str> {
    let plain =
        |name: &str| -> Vec<char> { name.chars().filter(|c| c.is_alphanumeric()).collect() };
    if TOOLS.iter().any(|spec| spec.name == name) {
        return None;
    }
    let last = name.rsplit(['.', ':', '/']).next().unwrap_or(name);
    let wanted = plain(last);
    TOOLS
        .iter()
        .filter(|spec| super::offered_here(spec.name))
        .map(|spec| (apart(&wanted, &plain(spec.name)), spec.name))
        .min()
        .filter(|(apart, name)| *apart <= name.len() / 5)
        .map(|(_, name)| name)
}

fn apart(one: &[char], two: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=two.len()).collect();
    for (i, a) in one.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, b) in two.iter().enumerate() {
            let swap = corner + usize::from(a != b);
            corner = row[j + 1];
            row[j + 1] = swap.min(row[j] + 1).min(corner + 1);
        }
    }
    row[two.len()]
}

fn unfit_call(name: &str, args: &Value) -> String {
    let Some((known, required)) = properties(name) else {
        return unread_call("");
    };
    let setting = args["setting"].as_str().and_then(Setting::named).map(Setting::takes);
    let needs: Vec<String> = required
        .iter()
        .map(|key| {
            let hint = match &setting {
                Some(takes) if key == "value" => Some(takes.as_str()),
                _ => known[key]["description"].as_str(),
            };
            match hint {
                Some(hint) => format!("{key} ({hint})"),
                None => key.clone(),
            }
        })
        .collect();
    format!(
        "Nothing was done. {name} needs {}. The call had {args}. Send it again with that filled in.",
        needs.join(" and ")
    )
}

fn plan_steps(given: &Value) -> Vec<String> {
    const NAMES: &[&str] = &["title", "step", "text", "content", "task", "name", "description", "action"];
    let written = |step: &Value| {
        let text = step.as_str().or_else(|| NAMES.iter().find_map(|name| step.get(*name)?.as_str()))?;
        Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|text| !text.is_empty())
    };
    match given {
        Value::Array(all) => all.iter().filter_map(written).collect(),
        Value::String(text) => text
            .lines()
            .map(|line| line.trim_start_matches(|c: char| c.is_ascii_digit() || " .)-*•".contains(c)).trim().to_string())
            .filter(|line| !line.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn field_given(written: &str) -> Option<(String, String)> {
    let (on, text) = written.split_once('=').or_else(|| written.split_once(": ")).or_else(|| written.split_once(':'))?;
    let bare = |text: &str| text.trim().trim_matches(['"', '\'', '“', '”', '`']).trim().to_string();
    Some((bare(on), bare(text))).filter(|(on, _)| !on.is_empty())
}

fn fields_in_line(line: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in line.split(',') {
        match found.last_mut() {
            Some(last) if !part.contains('=') => last.push_str(&format!(",{part}")),
            _ => found.push(part.to_string()),
        }
    }
    found
}

fn fields_given(given: &Value) -> Vec<(String, String)> {
    const ON: &[&str] = &["item", "number", "field", "name", "label", "key", "id"];
    const SET: &[&str] = &["value", "text", "set", "to", "content"];
    let plain = |value: &Value| match value {
        Value::String(text) => text.trim().to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    match given {
        Value::Array(all) => all
            .iter()
            .filter_map(|one| match one {
                Value::String(written) => field_given(written),
                Value::Object(parts) => {
                    let find = |names: &[&str]| names.iter().find_map(|name| parts.get(*name)).map(&plain);
                    match (find(ON), find(SET)) {
                        (Some(on), Some(text)) => Some((on, text)),
                        _ => parts.iter().next().filter(|_| parts.len() == 1).map(|(on, text)| (on.trim().to_string(), plain(text))),
                    }
                }
                _ => None,
            })
            .collect(),
        Value::Object(all) => all.iter().map(|(on, text)| (on.trim().to_string(), plain(text))).collect(),
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(inner @ (Value::Array(_) | Value::Object(_))) => fields_given(&inner),
            _ => text.split(['\n', ';']).flat_map(fields_in_line).filter_map(|one| field_given(&one)).collect(),
        },
        _ => Vec::new(),
    }
}

fn links(given: Option<&Value>) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut add = |text: &str| {
        let whole = crate::browse::address(text);
        let inside = || crate::reader::urls_in(text).into_iter().filter(|url| crate::reader::is_public(url)).collect();
        found.extend(whole.map_or_else(inside, |url| vec![url]));
    };
    match given {
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).for_each(&mut add),
        Some(Value::String(text)) => add(text),
        _ => {}
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|url| seen.insert(url.clone()));
    found
}

fn on_web(target: &str, find: String, since: Since) -> ToolCall {
    let search = || Search { words: target.trim().to_string(), since };
    match crate::browse::address(target) {
        Some(url) if crate::browse::READY => ToolCall::Browse { url, find, new_tab: false },
        Some(url) => ToolCall::ReadPage { urls: vec![url], find, part: 0 },
        None if crate::browse::READY => ToolCall::Browse {
            url: crate::browse::search_for(&search()),
            find,
            new_tab: false,
        },
        None => ToolCall::WebSearch(search()),
    }
}

fn only_opens(task: &str, app: &str) -> bool {
    const PLAIN: &[&str] = &[
        "open", "launch", "start", "show", "the", "app", "just", "it", "up", "for", "user", "me",
        "on", "mac", "phone", "pc",
    ];
    let app = app.to_lowercase();
    task.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .all(|word| PLAIN.contains(&word) || app.contains(word))
}

pub fn unread_call(text: &str) -> String {
    let names = every_name();
    let known = names.iter().find(|name| text.contains(name.as_str()));
    match known {
        Some(name) => format!(
            "Nothing was done, because that {name} call was incomplete or not written correctly. Send it again with every required value."
        ),
        None => format!(
            "Nothing was done, because there is no such tool. The tools are: {}.",
            names.join(", ")
        ),
    }
}

fn bare_call(text: &str) -> Option<&str> {
    let start = text.trim_start();
    let start = start.strip_prefix("```json").unwrap_or(start).trim_start();
    (start.starts_with('{') && contains_tool_start(text)).then_some(start)
}

pub fn call_over(text: &str) -> bool {
    const BLANK: usize = 200;
    const LONGEST: usize = 4_000;
    const LONG: &[&str] = &["write_file", "edit_file", "run_command", "show_notification"];
    if text.len() - text.trim_end().len() > BLANK {
        return true;
    }
    if text.len() > LONGEST && !LONG.iter().any(|name| text.contains(name))
        && !added::names().iter().any(|name| text.contains(name.as_str()))
    {
        return true;
    }
    if let Some(call) = bare_call(text).or_else(|| written_call(text).map(|at| &text[at..])) {
        return first_json(call).is_some();
    }
    let text = canonical(text);
    let Some((before, after)) = text.rsplit_once(CLOSE) else {
        return false;
    };
    let after = after.trim_start();
    before.contains(OPEN) && !after.is_empty() && !after.starts_with(['<', '['])
}

pub fn without_calls(text: &str) -> String {
    let cleaned = strip_tool_blocks(text);
    let answer = crate::reasoning::answer(&cleaned);
    let before = cleaned.len() - answer.len();
    let cut = if bare_call(answer).is_some() {
        before
    } else if let Some(at) = written_call(answer) {
        before + at
    } else {
        return cleaned;
    };
    cleaned[..cut]
        .trim_end()
        .trim_end_matches("```json")
        .trim_end_matches("```")
        .trim_end()
        .to_string()
}

pub fn strip_tool_blocks(text: &str) -> String {
    let text = canonical(text);
    let text = text.as_str();
    let mut stage1 = String::new();
    let mut rest = text;
    while let Some(idx) = rest.find("<tool_call>") {
        stage1.push_str(&rest[..idx]);
        let after = &rest[idx + 11..];
        if let Some(end) = after.find("</tool_call>") {
            rest = &after[end + 12..];
        } else {
            rest = "";
            break;
        }
    }
    stage1.push_str(rest);

    let mut stage2 = String::new();
    let mut rest_xml = stage1.as_str();
    while let Some(idx) = rest_xml.find("<function=") {
        stage2.push_str(&rest_xml[..idx]);
        let after = &rest_xml[idx + 10..];
        if let Some(end) = after.find("</function>") {
            rest_xml = &after[end + 11..];
        } else {
            rest_xml = "";
            break;
        }
    }
    stage2.push_str(rest_xml);

    let stage3 = match stage2.find("[TOOL_CALLS]") {
        Some(idx) => stage2[..idx].to_string(),
        None => stage2,
    };

    let mut out = String::new();
    let mut rest2 = stage3.as_str();
    while let Some(idx) = rest2.find("```tool") {
        out.push_str(&rest2[..idx]);
        let after = &rest2[idx + 7..];
        if let Some(end) = after.find("```") {
            rest2 = &after[end + 3..];
        } else {
            rest2 = "";
            break;
        }
    }
    out.push_str(rest2);
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(name: &str, args: Value) -> ToolCall {
        let text = format!("<tool_call>{}</tool_call>", serde_json::json!({ "name": name, "arguments": args }));
        match extract_llm_tool_calls(&text).into_iter().next() {
            Some((_, Ok(call))) => call,
            other => panic!("{text} became {other:?}"),
        }
    }

    #[test]
    fn a_plan_is_read_however_its_steps_are_written() {
        let wanted = ["Make the folder Rome", "Move 3 tickets"];
        for args in [
            serde_json::json!({ "steps": wanted, "done": 0 }),
            serde_json::json!({ "steps": [{ "step": wanted[0] }, { "description": wanted[1] }], "done": 0 }),
            serde_json::json!({ "todos": [{ "content": wanted[0], "status": "pending" }, { "content": wanted[1] }] }),
            serde_json::json!({ "steps": "1. Make the folder Rome\n2. Move 3 tickets", "done": 0 }),
        ] {
            let ToolCall::Plan { steps, done: 0 } = asked("plan", args.clone()) else { panic!("no plan from {args}") };
            assert_eq!(steps, wanted, "{args}");
        }
        let many: Vec<String> = (1..=30).map(|at| format!("Rename picture {at}")).collect();
        assert!(matches!(asked("plan", serde_json::json!({ "steps": many, "done": 0 })), ToolCall::Plan { steps, .. } if steps.len() == 30));
    }

    #[test]
    fn nothing_that_was_asked_is_cut_short() {
        let long = "Read every line of it. ".repeat(400).trim().to_string();
        assert!(matches!(asked("ask_helper", serde_json::json!({ "job": long })), ToolCall::AskHelper { job } if job == long));
        let choices: Vec<String> = (1..=9).map(|at| format!("Choice {at}")).collect();
        let ToolCall::AskUser { question, choices: known } = asked("ask_user", serde_json::json!({ "question": long, "choices": choices })) else { panic!("no question") };
        assert_eq!((question, known), (long, choices));
        assert!(matches!(asked("command_output", serde_json::json!({ "command": 1, "wait": 7200 })), ToolCall::CommandOutput(look) if look.wait == 7200));
        let links: Vec<String> = (1..=15).map(|at| format!("https://a.example/{at}")).collect();
        assert_eq!(crate::reader::urls_in(&links.join(" ")), links);
    }

    #[test]
    fn several_links_are_read_at_once_and_one_is_opened() {
        let both = vec!["https://a.example/1".to_string(), "https://b.example/2".to_string()];
        for args in [
            serde_json::json!({ "target": "https://a.example/1 https://b.example/2", "find": "price" }),
            serde_json::json!({ "target": "https://a.example/1, https://b.example/2, https://a.example/1", "find": "price" }),
            serde_json::json!({ "urls": ["https://a.example/1", "https://b.example/2"], "find": "price" }),
        ] {
            let ToolCall::ReadPage { urls, find, .. } = asked("browse", args) else { panic!("not read") };
            assert_eq!((urls, find.as_str()), (both.clone(), "price"));
        }
        match asked("browse", serde_json::json!({ "target": "https://a.example/1" })) {
            ToolCall::Browse { url, .. } => assert_eq!(url, both[0]),
            ToolCall::ReadPage { urls, .. } => assert_eq!(urls, both[..1]),
            other => panic!("one link became {other:?}"),
        }
        let most: Vec<String> = (0..20).map(|at| format!("https://a.example/{at}")).collect();
        let ToolCall::ReadPage { urls, .. } = asked("browse", serde_json::json!({ "target": most })) else { panic!("not read") };
        assert_eq!(urls.len(), 20);
    }

    #[test]
    fn an_event_keeps_its_own_day_or_is_sent_back() {
        let ToolCall::DraftCalendarEvent { title, when_label, location, .. } = asked("add_event", serde_json::json!({ "title": "Friday dinner | Sara", "when": "15 January 2099 19:30", "location": "Harbour" })) else { panic!("not an event") };
        assert_eq!((title.as_str(), when_label.as_str(), location.as_deref()), ("Friday dinner | Sara", "Thu Jan 15 · 19:30 – 20:30", Some("Harbour")));
        let unclear = "<tool_call>{\"name\": \"add_event\", \"arguments\": {\"title\": \"Dinner\", \"when\": \"some evening\"}}</tool_call>";
        let problem = extract_llm_tool_calls(unclear).remove(0).1.unwrap_err();
        assert!(problem.starts_with("Write when"), "{problem}");
    }

    #[test]
    fn words_that_only_mention_a_link_are_still_a_search() {
        for words in ["reviews of the new phone", "what is node.js used for", "site:example.com returns policy"] {
            let call = asked("browse", serde_json::json!({ "target": words, "since": "week" }));
            let wanted = Search { words: words.into(), since: Since::Week };
            match call {
                ToolCall::WebSearch(search) => assert_eq!(search, wanted),
                ToolCall::Browse { url, .. } => assert_eq!(crate::browse::searched(&url), Some(wanted), "{words}"),
                other => panic!("{words} became {other:?}"),
            }
        }
    }

    #[test]
    fn a_web_link_given_as_a_file_is_read_from_the_web() {
        let call = asked("read_file", serde_json::json!({ "path": "https://a.example/paper.pdf", "part": 3 }));
        let ToolCall::ReadPage { urls, part, .. } = call else { panic!("{call:?}") };
        assert_eq!((urls, part), (vec!["https://a.example/paper.pdf".to_string()], 3));
        assert!(matches!(asked("read_file", serde_json::json!({ "path": "/a/paper.pdf" })), ToolCall::ReadFile { .. }));
    }

    #[test]
    fn a_finished_call_ends_the_turn() {
        let call = "{\n  \"name\": \"use_app\",\n  \"arguments\": {\"app\": \"Notes\", \"task\": \"x\"}\n}";
        assert!(super::call_over(call));
        assert!(!super::call_over(&call[..call.len() - 1]));
        assert!(super::call_over(&format!("{{\"name\":{}", " ".repeat(300))));
        let tagged = format!("<tool_call>{call}</tool_call>");
        assert!(!super::call_over(&tagged));
        assert!(!super::call_over(&format!("{tagged}\n<tool_call>{{")));
        assert!(super::call_over(&format!("{tagged}\nNow I will")));
        assert_eq!(super::without_calls(call), "");
        assert_eq!(
            super::without_calls(&format!("<think>\nopen it\n</think>\n\n{call}")),
            "<think>\nopen it\n</think>"
        );
        assert_eq!(super::without_calls("Done."), "Done.");
    }

    #[test]
    fn a_call_written_after_words_still_runs() {
        let text = "We need the number.\n\n```json\n{\n  \"name\": \"read_file\",\n  \"arguments\": {\"path\": \"/a.txt\"}\n}\n```\n\nStep 2: open it.";
        let calls = super::extract_llm_tool_calls(text);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0.name, "read_file");
        assert!(super::contains_tool_start(text) && super::call_over(text));
        assert_eq!(super::without_calls(text), "We need the number.");
        let person = "Here it is:\n{\"name\": \"Asha\", \"age\": 4}";
        assert!(!super::contains_tool_start(person));
        assert!(super::extract_llm_tool_calls(person).is_empty());
        assert_eq!(super::without_calls(person), person);
    }

    #[test]
    fn damaged_calls_are_repaired() {
        for text in [
            "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"query\":\"tax\"}</tool_call>",
            "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"query\":\"tax\",},}</tool_call>",
            "<tool_call>{\"name\":\"findFiles\",\"arguments\":{\"query\":\"tax\"}}</tool_call>",
            "<tool_call>{\"name\":\"functions.find_files\",\"query\":\"tax\"}</tool_call>",
            "<tool_call>{\"name\":\"find_file\",\"arguments\":\"tax\"}</tool_call>",
            "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"filename\":\"tax\"}}</tool_call>",
        ] {
            let calls = extract_llm_tool_calls(text);
            assert!(
                matches!(&calls[..], [(_, Ok(ToolCall::FindFiles { query, .. }))] if query == "tax"),
                "{text} {calls:?}"
            );
        }
        let lines = "<tool_call>{\"name\":\"write_file\",\"arguments\":{\"path\":\"a.txt\",\"text\":\"one\ntwo \\d\"}}</tool_call>";
        assert!(matches!(
            &extract_llm_tool_calls(lines)[..],
            [(_, Ok(ToolCall::WriteFile { text, .. }))] if text == "one\ntwo \\d"
        ));
    }

    #[test]
    fn lists_and_groups_are_read_in_the_braced_format() {
        let text = "<|tool_call>call:show_notification{body:<|\"|>a, b}<|\"|>,buttons:[{label:<|\"|>Call<|\"|>,link:<|\"|>tel:123<|\"|>}],lines:[<|\"|>one<|\"|>,<|\"|>two<|\"|>],timer_seconds:60,title:<|\"|>Tea<|\"|>}<tool_call|>";
        let Ok(ToolCall::SendReminder { design }) = extract_llm_tool_calls(text).remove(0).1 else {
            panic!("not read");
        };
        assert_eq!(design.body, "a, b}");
        assert_eq!(design.lines, ["one", "two"]);
        assert_eq!(design.buttons[0].link, "tel:123");
        assert_eq!((design.timer, design.title.as_str()), (60, "Tea"));
    }

    #[test]
    fn notification_extras_are_read_from_lines() {
        let text = r##"<tool_call>{"name":"show_notification","arguments":{"title":"Tea","body":"Ready","extras":"color: #E5A446\npinned: true; urgent\nprogress: 40%"}}</tool_call>"##;
        let Ok(ToolCall::SendReminder { design }) = extract_llm_tool_calls(text).remove(0).1 else {
            panic!("not read");
        };
        assert_eq!(design.color, "#E5A446");
        assert!(design.pinned && design.urgent && !design.silent);
        assert_eq!(design.percent, Some(40));
    }

    #[test]
    fn a_page_is_always_read_and_pictures_are_asked_for_by_name() {
        let read = |name: &str, args: &str| {
            let text =
                format!("<tool_call>{{\"name\":\"{name}\",\"arguments\":{args}}}</tool_call>");
            extract_llm_tool_calls(&text).remove(0).1.unwrap()
        };
        assert!(matches!(
            read("find_pictures", "{\"about\":\"red panda\",\"count\":6}"),
            ToolCall::FindPictures { count: 6, .. }
        ));
        assert!(!matches!(
            read("browse", "{\"target\":\"last race winner\",\"pictures\":1}"),
            ToolCall::FindPictures { .. }
        ));
    }

    #[test]
    fn scrolling_and_the_browser_tool_are_read_as_their_own_calls() {
        let read = |name: &str, args: &str| {
            let text =
                format!("<tool_call>{{\"name\":\"{name}\",\"arguments\":{args}}}</tool_call>");
            extract_llm_tool_calls(&text).remove(0).1
        };
        assert!(matches!(
            read("control", "{\"steps\":[\"scroll down\"]}"),
            Ok(ToolCall::Control { steps, .. }) if steps[0].to_string() == "scroll down"
        ));
        if crate::browse::READY {
            assert!(matches!(
                read("browser", "{\"action\":\"storage\"}"),
                Ok(ToolCall::Browser { action, .. }) if action == "storage"
            ));
            assert!(matches!(
                read("browse", "{\"target\":\"github.com\"}"),
                Ok(ToolCall::Browse { .. })
            ));
        }
    }

    #[test]
    fn a_call_that_cannot_run_says_why() {
        let text = "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"query\":\"a\"}}</tool_call><tool_call>{\"name\":\"read_file\",\"arguments\":{}}</tool_call><tool_call>{\"name\":\"write_file\",\"arguments\":{\"path\":\"a\",\"text\":\"cut</tool_call>";
        let calls = extract_llm_tool_calls(text);
        assert_eq!(calls.len(), 3);
        assert!(calls[0].1.is_ok());
        assert!(matches!(&calls[1].1, Err(why) if why.contains("read_file needs path")));
        assert!(matches!(&calls[2].1, Err(why) if why.contains("write_file")));
        let unknown = "<tool_call>{\"name\":\"make_coffee\",\"arguments\":{}}</tool_call>";
        assert!(matches!(
            &extract_llm_tool_calls(unknown)[..],
            [(_, Err(why))] if why.contains("no such tool")
        ));
    }

    #[test]
    fn every_call_format_is_read() {
        for text in [
            "<|tool_call>call:find_files{query:<|\"|>tax, 2025<|\"|>}<tool_call|>",
            "<|tool_call_start|>[find_files(query=\"tax, 2025\")]<|tool_call_end|>",
            "[TOOL_CALLS][{\"name\":\"find_files\",\"arguments\":{\"query\":\"tax, 2025\"}}]",
            "<tool_call>{\"name\":\"find_files\",\"arguments\":{\"query\":\"tax, 2025\"}}</tool_call>",
            "{\"name\": \"find_files\", \"parameters\": {\"query\": \"tax, 2025\"}}",
        ] {
            assert!(contains_tool_start(text), "{text}");
            let calls = extract_llm_tool_calls(text);
            assert!(
                matches!(&calls[..], [(_, Ok(ToolCall::FindFiles { query, .. }))] if query == "tax, 2025"),
                "{text}"
            );
        }
    }
}
