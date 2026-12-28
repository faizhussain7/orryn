use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use serde_json::{Value, json};

use super::turns::Turn;
use super::{Account, Model};
use crate::net::Failure;

const LONGEST_LINE: u64 = 16 * 1024 * 1024;
const LONGEST_ANSWER: u64 = 256 * 1024;
const LOOK: Duration = Duration::from_millis(60);

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder(20, 600).redirects(0).build());

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    Stopped,
    Refused { status: u16, code: String, words: String, wait: Option<i64> },
    Lost(String),
    Said(String),
}

pub struct Ask<'a> {
    pub account: &'a Account,
    pub model: &'a Model,
    pub turns: &'a [Turn],
    pub tools: &'a [Value],
    pub system: &'a str,
    pub calls: bool,
    pub effort: &'static str,
    pub plain: bool,
    pub echo: &'a dyn Fn(&[super::turns::Call]) -> Option<Vec<Value>>,
}

pub struct Post {
    pub link: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Value,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Done {
    pub tokens: usize,
    pub used: u32,
    pub truncated: bool,
    pub refused: bool,
    pub echo: Vec<Value>,
    pub calls: Vec<String>,
}

pub type Say<'a> = &'a mut dyn FnMut(&str) -> bool;

pub trait Decoder {
    fn read(&mut self, event: &Value, writer: &mut Writer, say: Say) -> Result<bool, Trouble>;
    fn done(&mut self) -> Done;
}

#[derive(Default)]
pub struct Writer {
    thinking: bool,
    answering: bool,
    open: bool,
    filled: bool,
    halted: bool,
    pub said: bool,
    pub calls: Vec<String>,
}

impl Writer {
    fn put(&mut self, text: &str, say: Say) -> bool {
        self.said = true;
        self.halted |= !say(text);
        !self.halted
    }

    pub fn think(&mut self, text: &str, say: Say) -> bool {
        if self.answering || text.is_empty() {
            return true;
        }
        if !self.thinking {
            self.thinking = true;
            if !self.put("<think>\n", &mut *say) {
                return false;
            }
        }
        self.put(text, say)
    }

    fn answer(&mut self, say: Say) -> bool {
        if self.answering {
            return true;
        }
        self.answering = true;
        !self.thinking || self.put("\n</think>\n\n", say)
    }

    pub fn write(&mut self, text: &str, say: Say) -> bool {
        text.is_empty() || self.close(&mut *say) && self.answer(&mut *say) && self.put(text, say)
    }

    pub fn call(&mut self, id: &str, name: &str, say: Say) -> bool {
        if !self.close(&mut *say) || !self.answer(&mut *say) {
            return false;
        }
        (self.open, self.filled) = (true, false);
        self.calls.push(id.to_string());
        self.put(&format!("\n<tool_call>\n{{\"id\":{},\"name\":{},\"arguments\":", json!(id), json!(name)), say)
    }

    pub fn arguments(&mut self, text: &str, say: Say) -> bool {
        if !self.open || text.is_empty() {
            return true;
        }
        self.filled |= !text.trim().is_empty();
        self.put(text, say)
    }

    pub fn close(&mut self, say: Say) -> bool {
        if !std::mem::take(&mut self.open) {
            return true;
        }
        self.put(if self.filled { "}\n</tool_call>" } else { "{}}\n</tool_call>" }, say)
    }

    pub fn end(&mut self, whole: bool, say: Say) {
        if whole && !self.halted && self.close(&mut *say) {
            self.answer(say);
        }
    }
}

pub struct Names(HashMap<String, String>);

impl Names {
    pub fn of(tools: &[Value]) -> Self {
        let names = tools.iter().filter_map(|tool| tool["function"]["name"].as_str());
        Self(names.map(|name| (safe(name), name.to_string())).collect())
    }

    pub fn real(&self, given: &str) -> String {
        let bare = given.rsplit(['.', '/']).next().unwrap_or(given);
        self.0.get(given).or_else(|| self.0.get(bare)).cloned().unwrap_or_else(|| given.to_string())
    }
}

pub fn safe(name: &str) -> String {
    name.chars().take(64).map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

pub fn tools<'a>(ask: &'a Ask<'_>) -> impl Iterator<Item = (String, &'a str, Value)> {
    ask.tools.iter().filter_map(|tool| {
        let tool = &tool["function"];
        let input = match &tool["parameters"] {
            Value::Object(fields) if !fields.is_empty() => tool["parameters"].clone(),
            _ => json!({ "type": "object", "properties": {} }),
        };
        Some((safe(tool["name"].as_str()?), tool["description"].as_str().unwrap_or_default(), input))
    })
}

pub fn words(body: &Value) -> (String, String) {
    let error = match &body["error"] {
        Value::Null => body,
        error => error,
    };
    let text = |value: &Value| value.as_str().map(str::to_string).or_else(|| value.is_number().then(|| value.to_string()));
    let code = [&error["code"], &error["type"], &error["status"]].into_iter().find_map(text).unwrap_or_default();
    let words = [&error["metadata"]["raw"], &error["message"], &body["message"], &body["detail"], error]
        .into_iter()
        .find_map(|value| value.as_str().filter(|text| !text.trim().is_empty() && text.len() < 2_000))
        .unwrap_or_default();
    (code, super::said(words))
}

enum Event {
    Data(Value),
    End,
    Trouble(Trouble),
}

fn refused(account: &str, status: u16, answer: ureq::Response) -> Trouble {
    let now = chrono::Utc::now().timestamp();
    let (limits, wait) = super::limits::read(|name| answer.header(name).map(str::to_string), now);
    if limits.left.is_some() {
        super::limits::keep(account, limits);
    }
    let mut text = String::new();
    let _ = answer.into_reader().take(LONGEST_ANSWER).read_to_string(&mut text);
    let body: Value = serde_json::from_str(&text).unwrap_or_default();
    let body = if let Value::Array(all) = body { all.into_iter().next().unwrap_or_default() } else { body };
    let (code, words) = words(&body);
    let given = &body["error"]["metadata"]["headers"]["X-RateLimit-Reset"];
    let given = given.as_str().map(str::to_string).or_else(|| given.is_number().then(|| given.to_string()));
    let wait = given.and_then(|text| super::limits::moment(&text, now)).or(wait);
    Trouble::Refused { status, code, words, wait }
}

fn pump(account: &str, post: Post, send: &mpsc::Sender<Event>) {
    let mut call = AGENT.post(&post.link).set("Accept", "text/event-stream").set("Content-Type", "application/json");
    for (name, value) in &post.headers {
        call = call.set(name, value);
    }
    let answer = match call.send_string(&post.body.to_string()) {
        Ok(answer) if answer.status() < 300 => answer,
        Ok(answer) => {
            let status = answer.status();
            let _ = send.send(Event::Trouble(refused(account, status, answer)));
            return;
        }
        Err(ureq::Error::Status(status, answer)) => {
            let _ = send.send(Event::Trouble(refused(account, status, answer)));
            return;
        }
        Err(error) => {
            let _ = send.send(Event::Trouble(Trouble::Lost(Failure::from(error).to_string())));
            return;
        }
    };
    let (limits, _) = super::limits::read(|name| answer.header(name).map(str::to_string), chrono::Utc::now().timestamp());
    if limits.left.is_some() {
        super::limits::keep(account, limits);
    }
    lines(BufReader::new(answer.into_reader()), send);
}

fn lines(mut reader: impl BufRead, send: &mpsc::Sender<Event>) {
    let mut data = String::new();
    loop {
        let mut line = Vec::new();
        let read = reader.by_ref().take(LONGEST_LINE).read_until(b'\n', &mut line);
        let over = match read {
            Ok(0) => true,
            Ok(_) => false,
            Err(_) => {
                let _ = send.send(Event::Trouble(Trouble::Lost("The connection was lost".into())));
                return;
            }
        };
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(more) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(more.strip_prefix(' ').unwrap_or(more));
        }
        if !line.is_empty() && !over {
            continue;
        }
        let whole = std::mem::take(&mut data);
        if whole.trim() == "[DONE]" || over && whole.is_empty() {
            let _ = send.send(Event::End);
            return;
        }
        if let Ok(value) = serde_json::from_str(&whole)
            && send.send(Event::Data(value)).is_err()
        {
            return;
        }
    }
}

pub fn run(
    account: &str,
    post: Post,
    decoder: &mut dyn Decoder,
    writer: &mut Writer,
    cancel: &AtomicBool,
    say: Say,
) -> Result<Done, Trouble> {
    let (send, events) = mpsc::channel();
    let account = account.to_string();
    std::thread::Builder::new()
        .name("orryn-cloud".into())
        .spawn(move || pump(&account, post, &send))
        .map_err(|error| Trouble::Said(error.to_string()))?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Trouble::Stopped);
        }
        match events.recv_timeout(LOOK) {
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) | Ok(Event::End) => break,
            Ok(Event::Trouble(trouble)) => return Err(trouble),
            Ok(Event::Data(event)) => {
                if !decoder.read(&event, writer, &mut *say)? {
                    break;
                }
            }
        }
    }
    let mut done = decoder.done();
    if writer.halted {
        done.echo.clear();
    }
    if !writer.said && !done.refused && !done.truncated {
        return Err(Trouble::Lost("The answer came back empty".into()));
    }
    writer.end(!done.truncated, say);
    Ok(Done { calls: std::mem::take(&mut writer.calls), ..done })
}

#[cfg(test)]
pub fn play(decoder: &mut dyn Decoder, events: &str) -> (String, Result<Done, Trouble>) {
    let (send, read) = mpsc::channel();
    lines(events.as_bytes(), &send);
    let (mut text, mut writer) = (String::new(), Writer::default());
    let mut say = |piece: &str| {
        text.push_str(piece);
        true
    };
    for event in read.try_iter() {
        match event {
            Event::Data(value) => match decoder.read(&value, &mut writer, &mut say) {
                Ok(true) => {}
                Ok(false) => break,
                Err(trouble) => return (text, Err(trouble)),
            },
            Event::End => break,
            Event::Trouble(trouble) => return (text, Err(trouble)),
        }
    }
    let done = decoder.done();
    writer.end(!done.truncated, &mut say);
    let calls = writer.calls;
    (text, Ok(Done { calls, ..done }))
}
