use serde_json::{Value, json};

use super::stream::{Ask, Decoder, Done, Names, Post, Say, Trouble, Writer, safe, tools, words};
use super::turns::{Turn, coded, kind};

const VERSION: &str = "2026-10-21";
const MOST: u32 = 64_000;
const UNKNOWN: u32 = 8_192;

pub fn headers(key: &str) -> Vec<(&'static str, String)> {
    vec![("x-api-key", key.to_string()), ("anthropic-version", VERSION.to_string())]
}

fn user(messages: &mut Vec<Value>, parts: Vec<Value>) {
    match messages.last_mut().filter(|last| last["role"] == "user").and_then(|last| last["content"].as_array_mut()) {
        Some(content) => content.extend(parts),
        None => messages.push(json!({ "role": "user", "content": parts })),
    }
}

pub fn post(ask: &Ask<'_>) -> Post {
    let mut messages = Vec::new();
    for turn in ask.turns {
        match turn {
            Turn::User { text, photos } => {
                let mut parts: Vec<Value> = photos
                    .iter()
                    .map(|photo| {
                        let source = json!({ "type": "base64", "media_type": kind(&photo.bytes), "data": coded(photo) });
                        json!({ "type": "image", "source": source })
                    })
                    .collect();
                if !text.trim().is_empty() {
                    parts.push(json!({ "type": "text", "text": text }));
                }
                user(&mut messages, parts);
            }
            Turn::Model { calls, .. } if !calls.is_empty() && let Some(same) = (ask.echo)(calls) => {
                messages.push(json!({ "role": "assistant", "content": same }));
            }
            Turn::Model { text, calls } => {
                let mut parts = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({ "type": "text", "text": text }));
                }
                parts.extend(calls.iter().map(|call| {
                    let input = if call.arguments.is_object() { call.arguments.clone() } else { json!({}) };
                    json!({ "type": "tool_use", "id": call.id, "name": safe(&call.name), "input": input })
                }));
                messages.push(json!({ "role": "assistant", "content": parts }));
            }
            Turn::Results(all) => user(
                &mut messages,
                all.iter()
                    .map(|(id, text)| {
                        let text = if text.trim().is_empty() { "Done." } else { text };
                        json!({ "type": "tool_result", "tool_use_id": id, "content": text })
                    })
                    .collect(),
            ),
        }
    }
    let most = if ask.model.most == 0 { UNKNOWN } else { ask.model.most.min(MOST) };
    let mut body = json!({ "model": ask.model.id, "max_tokens": most, "messages": messages, "stream": true });
    if !ask.system.is_empty() {
        body["system"] = json!([{ "type": "text", "text": ask.system }]);
    }
    let offered: Vec<Value> = tools(ask)
        .map(|(name, about, input)| {
            let mut tool = json!({ "name": name, "description": about, "input_schema": input });
            if !ask.plain {
                tool["eager_input_streaming"] = true.into();
            }
            tool
        })
        .collect();
    if !offered.is_empty() {
        body["tools"] = offered.into();
        body["tool_choice"] =
            if ask.calls { json!({ "type": "auto", "disable_parallel_tool_use": true }) } else { json!({ "type": "none" }) };
    }
    if !ask.plain {
        body["cache_control"] = json!({ "type": "ephemeral" });
        if ask.model.thinks {
            body["thinking"] = json!({ "type": "adaptive", "display": "summarized" });
            body["output_config"] = json!({ "effort": ask.effort });
        }
    }
    Post { link: format!("{}/messages", ask.account.base()), headers: headers(&ask.account.key), body }
}

pub struct Claude {
    names: Names,
    done: Done,
    blocks: Vec<Value>,
    input: String,
    over: bool,
    asked: u64,
}

impl Claude {
    pub fn new(tools: &[Value]) -> Self {
        Self { names: Names::of(tools), done: Done::default(), blocks: Vec::new(), input: String::new(), over: false, asked: 0 }
    }
}

fn grow(block: &mut Value, key: &str, more: &str) {
    let before = block[key].as_str().unwrap_or_default();
    block[key] = format!("{before}{more}").into();
}

impl Decoder for Claude {
    fn read(&mut self, event: &Value, writer: &mut Writer, say: Say) -> Result<bool, Trouble> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let count = |value: &Value| value.as_u64().unwrap_or(0);
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                let usage = &event["message"]["usage"];
                self.asked = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
                    .iter()
                    .map(|key| count(&usage[*key]))
                    .sum();
            }
            "content_block_start" => {
                let block = event["content_block"].clone();
                let kept = match block["type"].as_str() {
                    Some("tool_use") => {
                        self.input.clear();
                        writer.call(&text(&block["id"]), &self.names.real(&text(&block["name"])), say)
                    }
                    Some("text") => writer.write(&text(&block["text"]), say),
                    Some("thinking") => writer.think(&text(&block["thinking"]), say),
                    _ => true,
                };
                self.blocks.push(block);
                return Ok(kept);
            }
            "content_block_delta" => {
                let delta = &event["delta"];
                let Some(block) = self.blocks.last_mut() else {
                    return Ok(true);
                };
                return Ok(match delta["type"].as_str() {
                    Some("text_delta") => {
                        let more = text(&delta["text"]);
                        grow(block, "text", &more);
                        writer.write(&more, say)
                    }
                    Some("thinking_delta") => {
                        let more = text(&delta["thinking"]);
                        grow(block, "thinking", &more);
                        writer.think(&more, say)
                    }
                    Some("signature_delta") => {
                        grow(block, "signature", &text(&delta["signature"]));
                        true
                    }
                    Some("input_json_delta") => {
                        let more = text(&delta["partial_json"]);
                        self.input.push_str(&more);
                        writer.arguments(&more, say)
                    }
                    _ => true,
                });
            }
            "content_block_stop" => {
                if let Some(block) = self.blocks.last_mut().filter(|block| block["type"] == "tool_use") {
                    block["input"] = serde_json::from_str(&self.input).unwrap_or_else(|_| json!({}));
                }
            }
            "message_delta" => {
                self.done.tokens = count(&event["usage"]["output_tokens"]) as usize;
                self.done.used = (self.asked + self.done.tokens as u64) as u32;
                match event["delta"]["stop_reason"].as_str() {
                    Some("max_tokens" | "model_context_window_exceeded") => self.done.truncated = true,
                    Some("refusal") => self.done.refused = true,
                    _ => {}
                }
            }
            "message_stop" => self.over = true,
            "error" => {
                let (code, words) = words(event);
                let status = if code == "overloaded_error" { 529 } else { 500 };
                return Err(Trouble::Refused { status, code, words, wait: None });
            }
            _ => {}
        }
        Ok(!self.over)
    }

    fn done(&mut self) -> Done {
        let thought = |block: &Value| matches!(block["type"].as_str(), Some("thinking" | "redacted_thinking"));
        if self.over && self.blocks.iter().any(thought) && self.blocks.iter().any(|block| block["type"] == "tool_use") {
            self.done.echo = self
                .blocks
                .iter()
                .filter(|block| block["type"] != "text" || !text_of(block).is_empty())
                .cloned()
                .collect();
        }
        std::mem::take(&mut self.done)
    }
}

fn text_of(block: &Value) -> &str {
    block["text"].as_str().unwrap_or_default()
}
