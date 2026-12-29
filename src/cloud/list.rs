use std::io::Read;

use serde_json::Value;

use super::limits::Limits;
use super::stream::words;
use super::{Account, Cost, Model, Service, claude, engine};
use crate::net::Failure;

const LARGEST: u64 = 32 * 1024 * 1024;
const NOT_CHAT: [&str; 22] = [
    "embed", "tts", "whisper", "dall-e", "audio", "realtime", "moderation", "image", "transcribe", "sora", "veo",
    "imagen", "lyria", "babbage", "davinci", "guard", "rerank", "speech", "aqa", "orpheus", "robotics", "live",
];

fn get(account: &Account, link: &str) -> Result<Value, String> {
    let mut call = crate::net::shared(10, 30).get(link).set("Accept", "application/json");
    let key = account.plan.as_ref().map_or(account.key.as_str(), |plan| plan.access.as_str());
    match account.service {
        Service::Claude => {
            for (name, value) in claude::headers(key) {
                call = call.set(name, &value);
            }
        }
        Service::Gemini => call = call.set("x-goog-api-key", key),
        _ if key.is_empty() => {}
        _ => call = call.set("Authorization", &format!("Bearer {key}")),
    }
    let read = |answer: ureq::Response| -> Value {
        serde_json::from_reader(answer.into_reader().take(LARGEST)).unwrap_or_default()
    };
    match call.call() {
        Ok(answer) => Ok(read(answer)),
        Err(ureq::Error::Status(status, answer)) => {
            let body = read(answer);
            let (code, words) = words(if body.is_array() { &body[0] } else { &body });
            let status = if account.service == Service::Gemini && status == 400 { 401 } else { status };
            Err(engine::explain(&account.name, status, &code, &words))
        }
        Err(error) => Err(format!("{} could not be reached. {}", account.name, Failure::from(error))),
    }
}

fn chats(id: &str) -> bool {
    let id = id.to_lowercase();
    !NOT_CHAT.iter().any(|word| id.contains(word))
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn number(value: &Value) -> u32 {
    value.as_u64().unwrap_or(0).min(u64::from(u32::MAX)) as u32
}

fn per_million((read, write): (f64, f64)) -> Cost {
    Cost { read: read * 1e6, write: write * 1e6 }
}

pub fn read(service: Service, body: &Value) -> Vec<Model> {
    let listed = body["data"].as_array().or(body["models"].as_array());
    let mut models: Vec<Model> = listed.into_iter().flatten().filter_map(|one| model(service, one)).collect();
    if service == Service::OpenAi {
        let made = |id: &str| listed.into_iter().flatten().find(|one| one["id"] == id).map_or(0, |one| number(&one["created"]));
        models.sort_by_key(|model| std::cmp::Reverse(made(&model.id)));
    }
    if matches!(service, Service::Groq | Service::Kimi | Service::Mistral | Service::Other) {
        models.sort_by_key(|model| model.name.to_lowercase());
    }
    models.dedup_by(|a, b| a.id == b.id);
    models
}

fn model(service: Service, one: &Value) -> Option<Model> {
    let has = |list: &Value, word: &str| list.as_array().is_some_and(|all| all.iter().any(|item| item == word));
    let id = [&one["id"], &one["slug"], &one["name"]].into_iter().find_map(|id| id.as_str())?.to_string();
    let plain = Model { id: id.clone(), name: id.clone(), sees: true, tools: true, thinks: true, ..Model::default() };
    let found = match service {
        Service::OpenRouter => {
            let kinds = &one["architecture"];
            if kinds["output_modalities"].is_array() && !has(&kinds["output_modalities"], "text") {
                return None;
            }
            let cost = |key: &str| one["pricing"][key].as_str().and_then(|cost| cost.parse::<f64>().ok());
            let free = id.ends_with(":free") || cost("prompt") == Some(0.0) && cost("completion") == Some(0.0);
            let supports = &one["supported_parameters"];
            Model {
                name: text(&one["name"]).trim_end_matches(" (free)").to_string(),
                context: number(&one["context_length"]),
                most: number(&one["top_provider"]["max_completion_tokens"]),
                sees: has(&kinds["input_modalities"], "image"),
                tools: has(supports, "tools"),
                thinks: has(supports, "reasoning"),
                cost: cost("prompt").zip(cost("completion")).filter(|(read, write)| *read >= 0.0 && *write >= 0.0).map(per_million),
                free,
                id,
                via: String::new(),
            }
        }
        Service::DeepSeek => Model {
            name: one["name"].as_str().unwrap_or(&id).to_string(),
            context: number(&one["context_window"]),
            most: number(&one["max_output_tokens"]),
            sees: has(&one["input_modalities"], "image"),
            thinks: one["effort"]["supported_levels"].as_array().is_none_or(|levels| !levels.is_empty()),
            ..plain
        },
        Service::Grok => {
            let price = |key: &str| one[key].as_f64().map(|price| price / 10_000.0);
            Model {
                context: number(&one["context_length"]),
                sees: has(&one["input_modalities"], "image"),
                thinks: !one["capabilities"]["reasoning_effort"].is_null() && one["capabilities"]["reasoning_effort"] != false,
                cost: price("prompt_text_token_price")
                    .zip(price("completion_text_token_price"))
                    .map(|(read, write)| Cost { read, write }),
                ..plain
            }
        }
        Service::Kimi => Model {
            context: number(&one["context_length"]),
            sees: one["supports_image_in"] == true,
            thinks: one["supports_reasoning"] == true,
            ..plain
        },
        Service::Mistral => {
            let can = &one["capabilities"];
            if can["completion_chat"] == false {
                return None;
            }
            Model {
                name: one["name"].as_str().unwrap_or(&id).to_string(),
                context: number(&one["max_context_length"]),
                sees: can["vision"] == true,
                tools: can["function_calling"] != false,
                thinks: can["reasoning"] == true,
                ..plain
            }
        }
        Service::Cerebras => {
            let (can, price) = (&one["capabilities"], |key: &str| one["pricing"][key].as_str()?.parse::<f64>().ok());
            Model {
                name: one["name"].as_str().unwrap_or(&id).to_string(),
                context: number(&one["limits"]["max_context_length"]),
                most: number(&one["limits"]["max_completion_tokens"]),
                sees: can["vision"] == true,
                tools: can["tools"] != false,
                thinks: can["reasoning"] == true,
                cost: price("prompt").zip(price("completion")).map(per_million),
                ..plain
            }
        }
        Service::ChatGpt => {
            if one["visibility"].as_str().is_some_and(|shown| shown != "list") {
                return None;
            }
            let name = one["display_name"].as_str().unwrap_or(&id).to_string();
            Model { name, context: number(&one["context_window"]), ..plain }
        }
        Service::Claude => {
            let can = &one["capabilities"];
            Model {
                name: one["display_name"].as_str().unwrap_or(&id).to_string(),
                context: number(&one["max_input_tokens"]),
                most: number(&one["max_tokens"]),
                sees: can["image_input"]["supported"] != false,
                thinks: can["thinking"]["types"]["adaptive"]["supported"] == true && can["effort"]["supported"] == true,
                ..plain
            }
        }
        Service::Gemini => {
            if !has(&one["supportedGenerationMethods"], "generateContent") {
                return None;
            }
            Model {
                id: id.trim_start_matches("models/").to_string(),
                name: one["displayName"].as_str().unwrap_or(&id).to_string(),
                context: number(&one["inputTokenLimit"]),
                most: number(&one["outputTokenLimit"]),
                thinks: one["thinking"] == true,
                ..plain
            }
        }
        Service::Groq => {
            if one["active"] == false {
                return None;
            }
            let sees = one["input_modalities"].is_array().then(|| has(&one["input_modalities"], "image")).unwrap_or(false);
            Model {
                context: number(&one["context_window"]),
                most: number(&one["max_completion_tokens"]),
                sees,
                thinks: false,
                ..plain
            }
        }
        Service::OpenAi => plain,
        Service::Other => Model { thinks: false, ..plain },
        Service::Computer => return None,
    };
    let found = Model { name: super::said(&found.name), ..found };
    (chats(&found.id) && !found.name.is_empty()).then_some(found)
}

pub fn models(account: &Account) -> Result<Vec<Model>, String> {
    let base = account.base();
    let link = match account.service {
        Service::Gemini => format!("{}/models?pageSize=1000", base.trim_end_matches("/openai")),
        Service::Claude => format!("{base}/models?limit=1000"),
        Service::Grok => format!("{base}/language-models"),
        _ => format!("{base}/models"),
    };
    if account.service == Service::OpenRouter {
        get(account, &format!("{base}/key"))?;
    }
    let mut listed = get(account, &link)?;
    if account.service == Service::Cerebras
        && let Ok(facts) = get(account, &format!("{}/public/v1/models", base.trim_end_matches("/v1")))
        && let (Some(own), Some(facts)) = (listed["data"].as_array_mut(), facts["data"].as_array())
    {
        for one in own {
            if let Some(known) = facts.iter().find(|fact| fact["id"] == one["id"]) {
                one.clone_from(known);
            }
        }
    }
    Ok(read(account.service, &listed))
}

pub fn free_left(body: &Value) -> Option<Limits> {
    let today = &body["data"]["free_model_daily_requests"];
    let of = today["limit"].as_u64()?;
    let left = today["remaining"].as_u64().or_else(|| Some(of.saturating_sub(today["used"].as_u64()?)))?;
    Some(Limits { left: Some(left), of: Some(of), resets: None, free_only: true })
}

pub fn openrouter_limits(account: &Account) -> Option<Limits> {
    free_left(&get(account, &format!("{}/key", account.base())).ok()?)
}
