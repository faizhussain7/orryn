use std::borrow::Cow;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::Service;
use super::stream::{Ask, Decoder, Done, Names, Post, Say, Trouble, Writer, safe, tools, words};
use super::turns::{Turn, inline};

const SHORT: usize = 9;
const LETTERS: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const UNSIGNED: &str = "skip_thought_signature_validator";

fn known(service: Service, id: &str) -> Cow<'_, str> {
    if service != Service::Mistral || id.len() == SHORT && id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return id.into();
    }
    let hash = Sha256::digest(id.as_bytes());
    hash.iter().take(SHORT).map(|byte| char::from(LETTERS[usize::from(*byte) % LETTERS.len()])).collect::<String>().into()
}

pub fn post(ask: &Ask<'_>) -> Post {
    let service = ask.account.service;
    let mut messages = Vec::new();
    if !ask.system.is_empty() {
        messages.push(json!({ "role": "system", "content": ask.system }));
    }
    for turn in ask.turns {
        match turn {
            Turn::User { text, photos } if photos.is_empty() => messages.push(json!({ "role": "user", "content": text })),
            Turn::User { text, photos } => {
                let mut parts = vec![json!({ "type": "text", "text": text })];
                parts.extend(photos.iter().map(|photo| json!({ "type": "image_url", "image_url": { "url": inline(photo) } })));
                messages.push(json!({ "role": "user", "content": parts }));
            }
            Turn::Model { calls, .. } if !calls.is_empty() && let Some(same) = (ask.echo)(calls) => messages.extend(same),
            Turn::Model { text, calls } => {
                let mut message = json!({ "role": "assistant", "content": text });
                if !calls.is_empty() {
                    let calls = calls.iter().enumerate().map(|(at, call)| {
                        let mut one = json!({
                            "id": known(service, &call.id),
                            "type": "function",
                            "function": { "name": safe(&call.name), "arguments": call.arguments.to_string() },
                        });
                        if service == Service::Gemini && at == 0 {
                            one["extra_content"] = json!({ "google": { "thought_signature": UNSIGNED } });
                        }
                        one
                    });
                    message["tool_calls"] = calls.collect();
                }
                messages.push(message);
            }
            Turn::Results(all) => messages.extend(
                all.iter().map(|(id, text)| json!({ "role": "tool", "tool_call_id": known(service, id), "content": text })),
            ),
        }
    }
    let mut body = json!({ "model": ask.model.id, "messages": messages, "stream": true });
    let offered: Vec<Value> = tools(ask)
        .map(|(name, about, input)| {
            json!({ "type": "function", "function": { "name": name, "description": about, "parameters": input } })
        })
        .collect();
    if !offered.is_empty() {
        body["tools"] = offered.into();
        body["tool_choice"] = if ask.calls { "auto" } else { "none" }.into();
    }
    if service == Service::OpenRouter {
        body["provider"] = json!({ "data_collection": if ask.account.any_rules { "allow" } else { "deny" } });
    }
    if !ask.plain {
        if service != Service::Mistral {
            body["stream_options"] = json!({ "include_usage": true });
        }
        if !matches!(service, Service::Gemini | Service::DeepSeek | Service::Kimi) && !ask.tools.is_empty() {
            body["parallel_tool_calls"] = false.into();
        }
        match service {
            Service::OpenRouter if ask.model.thinks => body["reasoning"] = json!({ "effort": ask.effort }),
            Service::Groq | Service::Other => {}
            _ if ask.model.thinks => body["reasoning_effort"] = ask.effort.into(),
            _ => {}
        }
    }
    let mut headers = Vec::new();
    if !ask.account.key.is_empty() {
        headers.push(("Authorization", format!("Bearer {}", ask.account.key)));
    }
    Post { link: format!("{}/chat/completions", ask.account.base()), headers, body }
}

#[derive(Default)]
struct Call {
    index: u64,
    id: String,
    name: String,
    arguments: String,
    extra: Value,
}

pub struct Chat {
    names: Names,
    done: Done,
    text: String,
    thought: String,
    details: Vec<Value>,
    calls: Vec<Call>,
}

impl Chat {
    pub fn new(tools: &[Value]) -> Self {
        Self {
            names: Names::of(tools),
            done: Done::default(),
            text: String::new(),
            thought: String::new(),
            details: Vec::new(),
            calls: Vec::new(),
        }
    }

    fn detail(&mut self, piece: &Value) {
        let same = |one: &Value| one["type"] == piece["type"] && one["index"] == piece["index"] && !piece["index"].is_null();
        let (Some(known), Some(fields)) = (self.details.last_mut().filter(|one| same(one)), piece.as_object()) else {
            self.details.push(piece.clone());
            return;
        };
        for (name, value) in fields {
            match (known[name].as_str(), value.as_str()) {
                (Some(before), Some(more)) if ["text", "summary", "data"].contains(&name.as_str()) => {
                    known[name] = format!("{before}{more}").into();
                }
                _ if !value.is_null() => known[name] = value.clone(),
                _ => {}
            }
        }
    }

    fn step(&mut self, piece: &Value, writer: &mut Writer, say: Say) -> bool {
        let named = piece["function"]["name"].as_str().filter(|name| !name.is_empty());
        let index = piece["index"].as_u64().unwrap_or(self.calls.len() as u64);
        let known = self.calls.iter().position(|call| call.index == index);
        let at = match (known, named) {
            (Some(at), _) => at,
            (None, None) => return true,
            (None, Some(name)) => {
                let given = piece["id"].as_str().filter(|id| !id.is_empty());
                let id = given.map_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()), str::to_string);
                if !writer.call(&id, &self.names.real(name), &mut *say) {
                    return false;
                }
                self.calls.push(Call { index, id, name: name.to_string(), ..Call::default() });
                self.calls.len() - 1
            }
        };
        if !piece["extra_content"].is_null() {
            self.calls[at].extra = piece["extra_content"].clone();
        }
        let more = match &piece["function"]["arguments"] {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            whole => whole.to_string(),
        };
        self.calls[at].arguments.push_str(&more);
        at + 1 != self.calls.len() || writer.arguments(&more, say)
    }
}

impl Decoder for Chat {
    fn read(&mut self, event: &Value, writer: &mut Writer, say: Say) -> Result<bool, Trouble> {
        if !event["error"].is_null() {
            let (code, words) = words(event);
            let status = code.parse().unwrap_or(500);
            return Err(Trouble::Refused { status, code, words, wait: None });
        }
        if let Some(total) = event["usage"]["total_tokens"].as_u64() {
            self.done.used = total as u32;
            self.done.tokens = event["usage"]["completion_tokens"].as_u64().unwrap_or(0) as usize;
        }
        let choice = &event["choices"][0];
        let delta = if choice["delta"].is_object() { &choice["delta"] } else { &choice["message"] };
        let mut shown = false;
        for key in ["reasoning_content", "reasoning"] {
            if let Some(text) = delta[key].as_str().filter(|text| !text.is_empty() && !shown) {
                shown = true;
                if key == "reasoning_content" {
                    self.thought.push_str(text);
                }
                if !writer.think(text, &mut *say) {
                    return Ok(false);
                }
            }
        }
        for piece in delta["reasoning_details"].as_array().into_iter().flatten() {
            self.detail(piece);
            let text = piece["text"].as_str().or(piece["summary"].as_str()).filter(|_| !shown).unwrap_or_default();
            if !writer.think(text, &mut *say) {
                return Ok(false);
            }
        }
        let parts = delta["content"].as_array().into_iter().flatten().filter_map(|part| part["text"].as_str());
        for text in delta["content"].as_str().into_iter().chain(parts) {
            self.text.push_str(text);
            if !writer.write(text, &mut *say) {
                return Ok(false);
            }
        }
        for piece in delta["tool_calls"].as_array().into_iter().flatten() {
            if !self.step(piece, writer, &mut *say) {
                return Ok(false);
            }
        }
        match choice["finish_reason"].as_str() {
            Some("length") => self.done.truncated = true,
            Some("content_filter") => self.done.refused = true,
            Some("error") => return Err(Trouble::Said("The model stopped with an error".into())),
            _ => {}
        }
        Ok(true)
    }

    fn done(&mut self) -> Done {
        let signed = self.calls.iter().any(|call| !call.extra.is_null());
        if !self.calls.is_empty() && (signed || !self.details.is_empty() || !self.thought.is_empty()) {
            let calls: Vec<Value> = self
                .calls
                .iter()
                .map(|call| {
                    let arguments = if call.arguments.trim().is_empty() { "{}" } else { &call.arguments };
                    let mut one = json!({ "id": call.id, "type": "function", "function": { "name": call.name, "arguments": arguments } });
                    if !call.extra.is_null() {
                        one["extra_content"] = call.extra.clone();
                    }
                    one
                })
                .collect();
            let mut message = Map::new();
            message.insert("role".into(), "assistant".into());
            message.insert("content".into(), self.text.clone().into());
            message.insert("tool_calls".into(), calls.into());
            if !self.details.is_empty() {
                message.insert("reasoning_details".into(), self.details.clone().into());
            } else if !self.thought.is_empty() {
                message.insert("reasoning_content".into(), self.thought.clone().into());
            }
            self.done.echo = vec![Value::Object(message)];
        }
        std::mem::take(&mut self.done)
    }
}
