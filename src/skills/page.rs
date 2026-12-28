use std::collections::BTreeSet;

use serde_json::{Map, Value};

const LONGEST_NAME: usize = 64;
const LONGEST_ABOUT: usize = 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Head {
    pub name: String,
    pub about: String,
    pub body: String,
}

pub fn name_of(text: &str) -> String {
    let mut name = String::new();
    for c in text.trim().to_lowercase().chars() {
        let sign = matches!(c, '\u{80}'..='\u{bf}' | '\u{2000}'..='\u{206f}' | '\u{3000}'..='\u{303f}' | '\u{fe00}'..='\u{fe0f}' | '\u{ff00}'..='\u{ff0f}');
        if c.is_ascii_alphanumeric() || !c.is_ascii() && !sign && !c.is_whitespace() && !crate::tools::hidden(c) {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.chars().take(LONGEST_NAME).collect();
    name.trim_end_matches('-').to_string()
}

pub fn about(text: &str) -> String {
    crate::mcp::plain(text, LONGEST_ABOUT)
}

pub fn same_top(text: &str, given: &Map<String, Value>) -> bool {
    let mut lines = text.trim_start_matches('\u{feff}').trim_start().lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    let top: Vec<&str> = lines.take_while(|line| line.trim_end() != "---").collect();
    let named = |line: &&str| {
        let (name, _) = line.split_once(':')?;
        (!name.starts_with([' ', '\t', '#', '-'])).then(|| name.trim_end().trim_matches(['"', '\'']).to_string())
    };
    let keys: BTreeSet<String> = top.iter().filter_map(named).collect();
    let bare = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    keys == given.keys().cloned().collect()
        && given.iter().all(|(key, value)| value.as_str().is_none_or(|value| bare(value) == bare(&field(&top, key))))
}

pub fn read(text: &str) -> Result<Head, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Err("SKILL.md has no name and description at the top".into());
    }
    let mut top: Vec<&str> = Vec::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        top.push(line);
    }
    if !closed {
        return Err("The top part of SKILL.md does not end with ---".into());
    }
    let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    let about = about(&field(&top, "description"));
    if about.is_empty() {
        return Err("SKILL.md has no description".into());
    }
    Ok(Head { name: name_of(&field(&top, "name")), about, body })
}

fn field(lines: &[&str], key: &str) -> String {
    let Some((at, first)) = lines.iter().enumerate().find_map(|(at, line)| {
        let (name, value) = line.split_once(':')?;
        (name.trim_end() == key && (value.is_empty() || value.starts_with([' ', '\t']))).then_some((at, value.trim()))
    }) else {
        return String::new();
    };
    let more: Vec<&str> = lines[at + 1..]
        .iter()
        .take_while(|line| line.trim().is_empty() || line.starts_with([' ', '\t']))
        .copied()
        .collect();
    if first.starts_with(['|', '>']) && first.len() <= 3 {
        return block(&more, first.starts_with('|'));
    }
    let whole = std::iter::once(first).chain(more.iter().map(|line| line.trim())).filter(|part| !part.is_empty());
    unquoted(&whole.collect::<Vec<_>>().join(" "))
}

fn block(lines: &[&str], kept: bool) -> String {
    let deep = |line: &&str| line.len() - line.trim_start().len();
    let least = lines.iter().filter(|line| !line.trim().is_empty()).map(deep).min().unwrap_or(0);
    let lines: Vec<&str> = lines.iter().map(|line| line.get(least..).unwrap_or("").trim_end()).collect();
    if kept {
        return lines.join("\n").trim().to_string();
    }
    let parts = lines.split(|line| line.is_empty()).filter(|part| !part.is_empty());
    parts.map(|part| part.join(" ")).collect::<Vec<_>>().join("\n")
}

fn unquoted(text: &str) -> String {
    if let Some(inner) = text.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\'' if chars.peek() == Some(&'\'') => {
                    chars.next();
                    out.push('\'');
                }
                '\'' => break,
                c => out.push(c),
            }
        }
        return out;
    }
    if let Some(inner) = text.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let code: String = chars.by_ref().take(4).collect();
                        out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                    }
                    Some(c) => out.push(c),
                    None => break,
                },
                c => out.push(c),
            }
        }
        return out;
    }
    text.split(" #").next().unwrap_or(text).trim().to_string()
}

pub fn written(name: &str, about: &str, body: &str) -> String {
    let quoted = |text: &str| serde_json::Value::from(text).to_string();
    let name = if name.is_ascii() { name.to_string() } else { quoted(name) };
    format!("---\nname: {name}\ndescription: {}\n---\n\n{}\n", quoted(about), body.trim())
}
