use serde_json::{Value, json};

use super::Service;
use super::stream::{Ask, Decoder, Done, Names, Post, Say, Trouble, Writer, safe, tools, words};
use super::turns::{Turn, inline};

const SPACE: &str = "orryn";

pub fn post(ask: &Ask<'_>) -> Post {
    let plan = ask.account.service == Service::ChatGpt;
    let mut input = Vec::new();
    for turn in ask.turns {
        match turn {
            Turn::User { text, photos } => {
                let mut parts = vec![json!({ "type": "input_text", "text": text })];
                parts.extend(photos.iter().map(|photo| json!({ "type": "input_image", "image_url": inline(photo) })));
                input.push(json!({ "type": "message", "role": "user", "content": parts }));
            }
            Turn::Model { calls, .. } if !calls.is_empty() && let Some(same) = (ask.echo)(calls) => input.extend(same),
            Turn::Model { text, calls } => {
                if !text.is_empty() {
                    input.push(json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": text }] }));
                }
                input.extend(calls.iter().map(|call| {
                    let mut one = json!({
                        "type": "function_call",
                        "call_id": call.id,
                        "name": safe(&call.name),
                        "arguments": call.arguments.to_string(),
                    });
                    if plan {
                        one["namespace"] = SPACE.into();
                    }
                    one
                }));
            }
            Turn::Results(all) => input.extend(
                all.iter().map(|(id, text)| json!({ "type": "function_call_output", "call_id": id, "output": text })),
            ),
        }
    }
    let mut body = json!({ "model": ask.model.id, "input": input, "stream": true, "store": false });
    if !ask.system.is_empty() {
        body["instructions"] = ask.system.into();
    }
    let offered: Vec<Value> = tools(ask)
        .map(|(name, about, input)| json!({ "type": "function", "name": name, "description": about, "parameters": input, "strict": false }))
        .collect();
    if !offered.is_empty() {
        body["tools"] = if plan {
            json!([{ "type": "namespace", "name": SPACE, "description": "Tools of the Orryn app on the user's device", "tools": offered }])
        } else {
            offered.into()
        };
        body["tool_choice"] = if ask.calls { "auto" } else { "none" }.into();
    }
    if !ask.plain {
        if !ask.tools.is_empty() {
            body["parallel_tool_calls"] = false.into();
        }
        if ask.model.thinks {
            body["reasoning"] = json!({ "effort": ask.effort, "summary": "auto" });
            body["include"] = json!(["reasoning.encrypted_content"]);
        }
    }
    let key = ask.account.plan.as_ref().map_or(ask.account.key.as_str(), |plan| plan.access.as_str());
    Post {
        link: format!("{}/responses", ask.account.base()),
        headers: vec![("Authorization", format!("Bearer {key}"))],
        body,
    }
}

pub struct Responses {
    names: Names,
    done: Done,
    items: Vec<Value>,
    streamed: bool,
}

impl Responses {
    pub fn new(tools: &[Value]) -> Self {
        Self { names: Names::of(tools), done: Done::default(), items: Vec::new(), streamed: false }
    }

    fn usage(&mut self, response: &Value) {
        let count = |key: &str| response["usage"][key].as_u64().unwrap_or(0);
        self.done.tokens = count("output_tokens") as usize;
        self.done.used = (count("input_tokens") + count("output_tokens")) as u32;
    }
}

impl Decoder for Responses {
    fn read(&mut self, event: &Value, writer: &mut Writer, say: Say) -> Result<bool, Trouble> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let item = &event["item"];
        let calls = item["type"] == "function_call";
        Ok(match event["type"].as_str().unwrap_or_default() {
            "response.output_item.added" if calls => {
                self.streamed = false;
                writer.call(&text(&item["call_id"]), &self.names.real(&text(&item["name"])), say)
            }
            "response.function_call_arguments.delta" => {
                self.streamed = true;
                writer.arguments(&text(&event["delta"]), say)
            }
            "response.output_item.done" => {
                self.items.push(item.clone());
                let whole = if calls && !self.streamed { text(&item["arguments"]) } else { String::new() };
                writer.arguments(&whole, say)
            }
            "response.output_text.delta" | "response.refusal.delta" => writer.write(&text(&event["delta"]), say),
            "response.reasoning_summary_text.delta" => writer.think(&text(&event["delta"]), say),
            "response.reasoning_summary_part.added" if event["summary_index"].as_u64() > Some(0) => writer.think("\n\n", say),
            "response.completed" => {
                self.usage(&event["response"]);
                false
            }
            "response.incomplete" => {
                self.usage(&event["response"]);
                match event["response"]["incomplete_details"]["reason"].as_str() {
                    Some("content_filter") => self.done.refused = true,
                    _ => self.done.truncated = true,
                }
                false
            }
            "response.failed" => {
                let (code, words) = words(&event["response"]);
                let status = if code.contains("limit") { 429 } else { 500 };
                return Err(Trouble::Refused { status, code, words, wait: None });
            }
            "error" => {
                let (code, words) = words(event);
                let status = if code.contains("limit") { 429 } else { 500 };
                return Err(Trouble::Refused { status, code, words, wait: None });
            }
            _ => true,
        })
    }

    fn done(&mut self) -> Done {
        let sealed = |item: &Value| item["type"] != "reasoning" || item["encrypted_content"].is_string();
        let has = |kind: &str| self.items.iter().any(|item| item["type"] == kind);
        if has("reasoning") && has("function_call") && self.items.iter().all(sealed) {
            self.done.echo = std::mem::take(&mut self.items);
        }
        std::mem::take(&mut self.done)
    }
}
