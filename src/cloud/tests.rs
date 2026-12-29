use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

use super::stream::{Ask, Trouble, play};
use super::turns::{Call, Turn, turns};
use super::{Account, CloudEngine, Local, Model, Plan, Service, address, chat, claude, list, responses, signin};
use crate::llm::{ChatMsg, GenerationStats, InferenceEngine, Shape, ToolCallRecord};
use crate::state::{OrrynState, SharedState};

fn offered() -> Vec<Value> {
    let input = json!({ "type": "object", "properties": { "target": { "type": "string" } } });
    vec![json!({ "type": "function", "function": { "name": "browse", "description": "Open a page", "parameters": input } })]
}

fn events(all: &[Value]) -> String {
    all.iter().map(|event| format!("data: {event}\n\n")).collect()
}

fn called(text: &str) -> (String, Value) {
    let calls = crate::tools::extract_llm_tool_calls(crate::reasoning::answer(text));
    assert_eq!(calls.len(), 1, "{text}");
    (calls[0].0.id.clone(), calls[0].0.arguments.clone())
}

#[test]
fn a_chat_stream_becomes_thoughts_words_and_a_call() {
    let sent = format!(
        ": OPENROUTER PROCESSING\n\n{}data: [DONE]\n\n",
        events(&[
            json!({ "choices": [{ "delta": { "reasoning": "Look", "reasoning_details": [{ "type": "reasoning.text", "index": 0, "text": "Look" }] } }] }),
            json!({ "choices": [{ "delta": { "reasoning": " it up", "reasoning_details": [{ "type": "reasoning.text", "index": 0, "text": " it up", "signature": "s1" }] } }] }),
            json!({ "choices": [{ "delta": { "content": "One moment." } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "call_a", "function": { "name": "browse", "arguments": "" } }] } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": "{\"target\":" } }] } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": "\"Rome\"}" } }] } }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }], "usage": { "total_tokens": 90, "completion_tokens": 12 } }),
        ])
    );
    let (text, done) = play(&mut chat::Chat::new(&offered()), &sent);
    let done = done.unwrap();
    assert!(text.starts_with("<think>\nLook it up\n</think>\n\nOne moment."), "{text}");
    assert_eq!(called(&text), ("call_a".to_string(), json!({ "target": "Rome" })));
    assert_eq!((done.used, done.tokens, done.calls.as_slice()), (90, 12, ["call_a".to_string()].as_slice()));
    assert_eq!(done.echo[0]["reasoning_details"], json!([{ "type": "reasoning.text", "index": 0, "text": "Look it up", "signature": "s1" }]));
    assert_eq!(done.echo[0]["tool_calls"][0]["function"]["arguments"], "{\"target\":\"Rome\"}");
}

#[test]
fn a_gemini_call_keeps_its_signature() {
    let signature = json!({ "google": { "thought_signature": "abc" } });
    let call = json!({ "id": "", "function": { "name": "browse", "arguments": "{\"target\":\"Rome\"}" }, "extra_content": signature });
    let (text, done) = play(
        &mut chat::Chat::new(&offered()),
        &events(&[json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": "stop" }] })]),
    );
    let done = done.unwrap();
    assert_eq!(called(&text).1, json!({ "target": "Rome" }));
    assert_eq!(done.echo[0]["tool_calls"][0]["extra_content"], signature);
    assert_eq!(done.echo[0]["tool_calls"][0]["id"], done.calls[0].as_str());
}

#[test]
fn a_claude_stream_is_kept_whole_for_the_next_step() {
    let (text, done) = play(
        &mut claude::Claude::new(&offered()),
        &events(&[
            json!({ "type": "message_start", "message": { "usage": { "input_tokens": 10, "cache_read_input_tokens": 40 } } }),
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "thinking_delta", "thinking": "Search" } }),
            json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "signature_delta", "signature": "sig" } }),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({ "type": "ping" }),
            json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "tool_use", "id": "toolu_1", "name": "browse", "input": {} } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "{\"target\":\"Ro" } }),
            json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "input_json_delta", "partial_json": "me\"}" } }),
            json!({ "type": "content_block_stop", "index": 1 }),
            json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" }, "usage": { "output_tokens": 7 } }),
            json!({ "type": "message_stop" }),
        ]),
    );
    let done = done.unwrap();
    assert!(text.starts_with("<think>\nSearch\n</think>"), "{text}");
    assert_eq!(called(&text), ("toolu_1".to_string(), json!({ "target": "Rome" })));
    assert_eq!((done.used, done.tokens), (57, 7));
    assert_eq!(done.echo, [
        json!({ "type": "thinking", "thinking": "Search", "signature": "sig" }),
        json!({ "type": "tool_use", "id": "toolu_1", "name": "browse", "input": { "target": "Rome" } }),
    ]);
    let refusal = json!({ "type": "message_delta", "delta": { "stop_reason": "refusal" }, "usage": {} });
    assert!(play(&mut claude::Claude::new(&[]), &events(&[refusal])).1.unwrap().refused);
    let busy = json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } });
    assert!(matches!(play(&mut claude::Claude::new(&[]), &events(&[busy])).1, Err(Trouble::Refused { status: 529, .. })));
}

#[test]
fn a_responses_stream_keeps_its_sealed_thoughts() {
    let thought = json!({ "type": "reasoning", "id": "rs_1", "encrypted_content": "sealed", "summary": [] });
    let call = json!({ "type": "function_call", "id": "fc_1", "call_id": "call_9", "name": "browse", "arguments": "{\"target\":\"Rome\"}" });
    let (text, done) = play(
        &mut responses::Responses::new(&offered()),
        &events(&[
            json!({ "type": "response.reasoning_summary_text.delta", "delta": "Search" }),
            json!({ "type": "response.output_item.done", "item": thought }),
            json!({ "type": "response.output_item.added", "item": { "type": "function_call", "call_id": "call_9", "name": "browse", "arguments": "" } }),
            json!({ "type": "response.function_call_arguments.delta", "delta": "{\"target\":\"Rome\"}" }),
            json!({ "type": "response.output_item.done", "item": call }),
            json!({ "type": "response.completed", "response": { "usage": { "input_tokens": 30, "output_tokens": 5 } } }),
        ]),
    );
    let done = done.unwrap();
    assert_eq!(called(&text), ("call_9".to_string(), json!({ "target": "Rome" })));
    assert_eq!((done.used, done.echo), (35, vec![thought, call]));
    let full = json!({ "type": "response.failed", "response": { "error": { "code": "rate_limit_exceeded", "message": "Slow down." } } });
    let (_, failed) = play(&mut responses::Responses::new(&[]), &events(&[full]));
    assert_eq!(failed, Err(Trouble::Refused { status: 429, code: "rate_limit_exceeded".into(), words: "Slow down".into(), wait: None }));
}

fn ask<'a>(account: &'a Account, model: &'a Model, turns: &'a [Turn], tools: &'a [Value]) -> Ask<'a> {
    Ask { account, model, turns, tools, system: "Be kind", calls: true, effort: "low", plain: false, echo: &|_| None }
}

#[test]
fn every_service_gets_a_request_it_accepts() {
    let model = Model { id: "m".into(), name: "M".into(), most: 500_000, tools: true, thinks: true, ..Model::default() };
    let all = turns(&[
        ChatMsg::user("Go"),
        ChatMsg::Assistant {
            thought: String::new(),
            content: String::new(),
            tool_calls: vec![ToolCallRecord { id: "call_1".into(), name: "browse".into(), arguments: json!({ "target": "Rome" }) }],
        },
        ChatMsg::Tool { call_id: "call_1".into(), name: "browse".into(), content: String::new() },
    ]);
    let tools = offered();

    let mut account = Account::new(Service::OpenRouter, "", "k");
    let post = chat::post(&ask(&account, &model, &all, &tools));
    assert_eq!(post.link, "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(post.headers, [("Authorization", "Bearer k".to_string())]);
    assert_eq!(post.body["provider"]["data_collection"], "deny");
    assert_eq!(post.body["reasoning"]["effort"], "low");
    account.any_rules = true;
    assert_eq!(chat::post(&ask(&account, &model, &all, &tools)).body["provider"]["data_collection"], "allow");
    let plain = chat::post(&Ask { plain: true, ..ask(&account, &model, &all, &tools) }).body;
    assert!(plain["stream_options"].is_null() && plain["reasoning"].is_null() && plain["parallel_tool_calls"].is_null());

    let account = Account::new(Service::Gemini, "", "k");
    let body = chat::post(&ask(&account, &model, &all, &tools)).body;
    assert!(body["messages"][2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"].is_string(), "{body}");
    assert!(body["provider"].is_null() && body["reasoning_effort"] == "low");

    for (service, link) in [
        (Service::DeepSeek, "https://api.deepseek.com/chat/completions"),
        (Service::Grok, "https://api.x.ai/v1/chat/completions"),
        (Service::Kimi, "https://api.moonshot.ai/v1/chat/completions"),
        (Service::Mistral, "https://api.mistral.ai/v1/chat/completions"),
        (Service::Cerebras, "https://api.cerebras.ai/v1/chat/completions"),
    ] {
        let account = Account::new(service, "", "k");
        let post = chat::post(&ask(&account, &model, &all, &tools));
        assert_eq!(post.link, link);
        assert_eq!(post.body["reasoning_effort"], "low", "{service:?}");
        assert_eq!(post.body["stream_options"].is_null(), service == Service::Mistral, "{service:?}");
        let one_by_one = matches!(service, Service::DeepSeek | Service::Kimi);
        assert_eq!(post.body["parallel_tool_calls"].is_null(), one_by_one, "{service:?}");
        let (call, result) = (&post.body["messages"][2]["tool_calls"][0]["id"], &post.body["messages"][3]["tool_call_id"]);
        assert!(call == result && call.is_string(), "{service:?}: {}", post.body);
        assert_eq!(call.as_str().unwrap().len() == 9, service == Service::Mistral, "{service:?}");
    }

    let account = Account::new(Service::Claude, "", "k");
    let post = claude::post(&ask(&account, &model, &all, &tools));
    assert_eq!(post.link, "https://api.anthropic.com/v1/messages");
    assert_eq!(post.body["max_tokens"], 64_000);
    assert_eq!(post.body["thinking"]["type"], "adaptive");
    assert_eq!(post.body["messages"][2]["content"][0]["content"], "Done.");
    for gone in ["temperature", "top_p", "top_k"] {
        assert!(post.body[gone].is_null());
    }
    let closing = claude::post(&Ask { calls: false, ..ask(&account, &model, &all, &tools) }).body;
    assert!(closing["tool_choice"]["type"] == "none" && closing["tools"].is_array());

    let mut account = Account::new(Service::ChatGpt, "", "");
    account.plan = Some(Plan { access: "token".into(), ..Plan::default() });
    let post = responses::post(&ask(&account, &model, &all, &tools));
    assert_eq!(post.headers, [("Authorization", "Bearer token".to_string())]);
    assert_eq!((&post.body["tools"][0]["type"], &post.body["store"]), (&json!("namespace"), &json!(false)));
    for gone in ["max_output_tokens", "temperature", "top_p", "metadata", "truncation", "user", "previous_response_id"] {
        assert!(post.body[gone].is_null(), "{gone}");
    }
}

#[test]
fn what_a_model_wrote_for_itself_goes_back_unchanged() {
    let account = Account::new(Service::Claude, "", "k");
    let model = Model::default();
    let call = Call { id: "a".into(), name: "browse".into(), arguments: json!({}), known: Some("a".into()) };
    let all = [
        Turn::User { text: "Go".into(), photos: Vec::new() },
        Turn::Model { text: String::new(), calls: vec![call] },
        Turn::Results(vec![("a".into(), "Read".into())]),
    ];
    let same = vec![json!({ "type": "thinking", "thinking": "", "signature": "s" }), json!({ "type": "tool_use", "id": "a" })];
    let find = |calls: &[Call]| calls[0].known.is_some().then(|| same.clone());
    let body = claude::post(&Ask { echo: &find, ..ask(&account, &model, &all, &[]) }).body;
    assert_eq!(body["messages"][1]["content"], Value::from(same));
}

#[test]
fn only_models_that_can_chat_are_listed() {
    let names = |service, body: Value| list::read(service, &body).into_iter().map(|model| model.id).collect::<Vec<_>>();
    let router = json!({ "data": [
        { "id": "a/small:free", "name": "A: Small (free)", "context_length": 32000, "supported_parameters": ["tools"],
          "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["text"] }, "pricing": { "prompt": "0", "completion": "0" } },
        { "id": "a/paid", "name": "A: Paid", "pricing": { "prompt": "0.000001", "completion": "0.000002" }, "supported_parameters": ["reasoning"] },
        { "id": "a/painter", "name": "Painter", "architecture": { "output_modalities": ["image"] } },
    ] });
    let found = list::read(Service::OpenRouter, &router);
    assert_eq!(found.len(), 2);
    assert!(found[0].free && found[0].tools && found[0].sees && !found[0].thinks && found[0].name == "A: Small");
    assert!(!found[1].free && found[1].thinks && !found[1].tools);
    let google = json!({ "models": [
        { "name": "models/gemini-x", "displayName": "Gemini X", "inputTokenLimit": 1000, "thinking": true, "supportedGenerationMethods": ["generateContent"] },
        { "name": "models/embedding-x", "supportedGenerationMethods": ["embedContent"] },
    ] });
    assert_eq!(names(Service::Gemini, google), ["gemini-x"]);
    let open = json!({ "data": [{ "id": "gpt-old", "created": 1 }, { "id": "gpt-new", "created": 9 }, { "id": "whisper-1" }, { "id": "text-embedding-3" }] });
    assert_eq!(names(Service::OpenAi, open), ["gpt-new", "gpt-old"]);
    let plan = json!({ "models": [{ "slug": "gpt-x", "display_name": "GPT X", "visibility": "list" }, { "slug": "inner", "visibility": "hide" }] });
    assert_eq!(names(Service::ChatGpt, plan), ["gpt-x"]);
    let anthropic = json!({ "data": [{ "id": "claude-x", "display_name": "Claude X", "max_input_tokens": 1000000, "max_tokens": 128000,
        "capabilities": { "effort": { "supported": true }, "thinking": { "types": { "adaptive": { "supported": true } } } } }] });
    let found = list::read(Service::Claude, &anthropic);
    assert!(found[0].thinks && found[0].context == 1_000_000 && found[0].name == "Claude X");
    let seek = json!({ "data": [{ "id": "deepseek-x", "context_window": 1000000 }] });
    assert_eq!(names(Service::DeepSeek, seek), ["deepseek-x"]);
    let grok = json!({ "models": [{ "id": "grok-x", "context_length": 256000, "input_modalities": ["text", "image"],
        "prompt_text_token_price": 30000, "completion_text_token_price": 150000 }] });
    let found = list::read(Service::Grok, &grok);
    let cost = found[0].cost.unwrap();
    assert!(found[0].sees && found[0].context == 256_000 && cost.read == 3.0 && cost.write == 15.0);
    let kimi = json!({ "data": [{ "id": "kimi-x", "context_length": 262144, "supports_image_in": true, "supports_reasoning": true }] });
    let found = list::read(Service::Kimi, &kimi);
    assert!(found[0].sees && found[0].thinks && found[0].context == 262_144);
    let mistral = json!({ "data": [
        { "id": "mistral-x", "name": "Mistral X", "max_context_length": 128000, "capabilities": { "completion_chat": true, "function_calling": true, "vision": false } },
        { "id": "mistral-ocr", "capabilities": { "completion_chat": false } },
    ] });
    assert_eq!(names(Service::Mistral, mistral), ["mistral-x"]);
    let left = list::free_left(&json!({ "data": { "free_model_daily_requests": { "used": 8, "limit": 50, "remaining": 42 } } })).unwrap();
    assert_eq!(left.words().as_deref(), Some("42 of 50 free messages left"));
}

#[test]
fn an_address_is_checked_before_anything_is_sent_to_it() {
    for (typed, wanted) in [
        ("localhost:11434", Some("http://localhost:11434/v1")),
        ("http://192.168.1.4:1234/v1/", Some("http://192.168.1.4:1234/v1")),
        ("api.example.com", Some("https://api.example.com/v1")),
        ("https://api.example.com/openai/v1/chat/completions", Some("https://api.example.com/openai/v1")),
        ("http://api.example.com/v1", None),
        ("https://me:pass@api.example.com", None),
        ("https://api.example.com/v1?key=1", None),
        ("ftp://api.example.com", None),
        ("", None),
    ] {
        assert_eq!(address(typed).ok().as_deref(), wanted, "{typed}");
    }
}

#[test]
fn a_sign_in_is_only_believed_with_a_true_signature() {
    let key = json!({ "keys": [{ "kty": "RSA", "e": "AQAB", "n": concat!(
        "ofgWCuLjybRlzo0tZWJjNiuSfb4p4fAkd_wWJcyQoTbji9k0l8W26mPddxHmfHQp-Vaw-4qPCJrcS2mJPMEzP1Pt0Bm4d4QlL-yRT-SFd2lZS-pCgNMs",
        "D1W_YpRPEwOWvG6b32690r2jZ47soMZo9wGzjb_7OMg0LOL-bSf63kpaSHSXndS5z5rexMdbBYUsLA9e-KXBdQOS-UTo7WTBEMa2R2CapHg665xsmtdV",
        "MTBQY4uDZlxvb3qCo5ZwKh9kG4LT6_I5IhlJH7aGhyxXFvUK-DWNmoudF8NAco9_h9iaGNj8q2ethFkMLs91kzk2PAcDTW9gb54h4FRWyuXpoQ"
    ) }] });
    let token = concat!(
        "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ.",
        "cC4hiUPoj9Eetdgtv3hF80EGrhuB__dzERat0XF9g2VtQgr9PJbu3XOiZj5RZmh7AAuHIm4Bh-0Qc_lF5YKt_O8W2Fp5jujGbds9uJdbF9CUAr7t1dnZcAcQjbKBYNX4",
        "BAynRFdiuB--f_nZLgrnbyTyWzO75vRK5h6xBArLIARNPvkSjtQBMHlb1L07Qe7K0GarZRmB_eSN9383LcOLn6_dO--xi12jzDwusC-eOkHWEsqtFZESc6BfI7noOPqv",
        "hJ1phCnvWh6IeYI2w9QOYEUipUTI8np6LbgGY9Fs98rqVt5AXLIhWkWywlVmtVrBp0igcN_IoypGlUPQGe77Rw"
    );
    assert_eq!(signin::signed(token, &key).unwrap()["iss"], "joe");
    assert_eq!(signin::signed(&token.replacen("eyJpc3Mi", "eyJpc3Mj", 1), &key), None);
    assert_eq!(signin::signed(token, &json!({ "keys": [] })), None);
    let claims = json!({ "iss": "https://auth.openai.com", "aud": ["app"], "exp": 1_000, "nonce": "n" });
    assert!(signin::meant(&claims, "app", "n", 900));
    assert!(!signin::meant(&claims, "other", "n", 900));
    assert!(!signin::meant(&claims, "app", "m", 900));
    assert!(!signin::meant(&claims, "app", "n", 9_000));
}

#[test]
fn a_page_that_comes_back_must_carry_the_same_state() {
    assert_eq!(signin::judge("/callback?code=a&state=other", "/callback", "mine"), None);
    assert_eq!(signin::judge("/favicon.ico", "/callback", "mine"), None);
    assert_eq!(signin::judge("/callback?code=a&state=mine", "/callback", "mine"), Some(Ok("code=a&state=mine".into())));
    let refused = signin::judge("/callback?error=access_denied&state=mine", "/callback", "mine");
    assert_eq!(refused, Some(Err("Sign-in was cancelled".into())));
}

struct Server {
    base: String,
    asked: Arc<Mutex<Vec<Value>>>,
}

fn serve(answers: Vec<(u16, &'static str, String)>) -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://127.0.0.1:{}/v1", listener.local_addr().unwrap().port());
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let seen = asked.clone();
    std::thread::spawn(move || {
        for (status, headers, body) in answers {
            let Ok((mut visitor, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(visitor.try_clone().unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(given) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = given.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut sent = vec![0; length];
            reader.read_exact(&mut sent).unwrap();
            seen.lock().push(serde_json::from_slice(&sent).unwrap());
            let _ = write!(visitor, "HTTP/1.1 {status} X\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    Server { base, asked }
}

struct Near;

impl InferenceEngine for Near {
    fn label(&self) -> &str {
        "Near"
    }
    fn ready(&self) -> bool {
        true
    }
    fn generate_stream(
        &self,
        _: &[ChatMsg],
        _: &[Value],
        _: &str,
        _: &AtomicBool,
        say: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        say("From this device");
        Ok(GenerationStats::default())
    }
}

fn engine(server: &Server, model: Model) -> (CloudEngine, SharedState) {
    let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
    let account = Account::new(Service::Other, &server.base, "");
    let local: Local = Box::new(|| Some(Ok(("Near".to_string(), Box::new(Near) as Box<dyn InferenceEngine>))));
    (CloudEngine::new(&state, &account, &model, Shape::Free, local), state)
}

fn talk(engine: &CloudEngine, messages: &[ChatMsg]) -> (String, Result<GenerationStats, String>) {
    let mut text = String::new();
    let done = engine.generate_stream(messages, &offered(), "", &AtomicBool::new(false), &mut |piece| {
        text.push_str(piece);
        true
    });
    (text, done)
}

fn words(text: &str) -> (u16, &'static str, String) {
    let event = json!({ "choices": [{ "delta": { "content": text }, "finish_reason": "stop" }] });
    (200, "Content-Type: text/event-stream\r\n", format!("data: {event}\n\ndata: [DONE]\n\n"))
}

fn wrong(status: u16, headers: &'static str, message: &str) -> (u16, &'static str, String) {
    (status, headers, json!({ "error": { "message": message } }).to_string())
}

fn small() -> Model {
    Model { id: "m".into(), name: "M".into(), tools: true, ..Model::default() }
}

#[test]
fn a_used_up_limit_goes_on_with_the_model_on_this_device() {
    let server = serve(vec![wrong(429, "Retry-After: 3600\r\n", "Daily limit"), words("Never asked")]);
    let (engine, state) = engine(&server, small());
    let (text, done) = talk(&engine, &[ChatMsg::user("Hi")]);
    let done = done.unwrap();
    assert_eq!((text.as_str(), done.model_name.as_str()), ("From this device", "Near"));
    assert!(done.notice.unwrap().contains("so Near carries on"));
    assert_eq!(talk(&engine, &[ChatMsg::user("Hi")]).0, "From this device");
    assert_eq!(server.asked.lock().len(), 1, "a resting service was asked again");
    state.write().settings.cloud_fallback = false;
    assert!(talk(&engine, &[ChatMsg::user("Hi")]).1.unwrap_err().contains("limit"));
}

#[test]
fn another_cloud_model_takes_over_before_the_one_on_this_device() {
    let full = || wrong(429, "Retry-After: 3600\r\n", "Daily limit");
    let (first, second) = (serve(vec![full()]), serve(vec![words("From the second"), full()]));
    let (beneath, state) = engine(&second, small());
    {
        let mut state = state.write();
        state.settings.cloud_fallback = false;
        state.settings.cloud_backup = Some("chosen".into());
    }
    let beneath = Arc::new(beneath);
    struct Beneath(Arc<CloudEngine>);
    impl InferenceEngine for Beneath {
        fn label(&self) -> &str {
            self.0.label()
        }
        fn ready(&self) -> bool {
            true
        }
        fn generate_stream(
            &self,
            messages: &[ChatMsg],
            tools: &[Value],
            context: &str,
            cancel: &AtomicBool,
            say: &mut dyn FnMut(&str) -> bool,
        ) -> Result<GenerationStats, String> {
            self.0.generate_stream(messages, tools, context, cancel, say)
        }
    }
    let local: Local =
        Box::new(move || Some(Ok((super::tagged("Second"), Box::new(Beneath(beneath.clone())) as Box<dyn InferenceEngine>))));
    let engine = CloudEngine::new(&state, &Account::new(Service::Other, &first.base, ""), &small(), Shape::Free, local);
    let (text, done) = talk(&engine, &[ChatMsg::user("Hi")]);
    let done = done.unwrap();
    assert_eq!((text.as_str(), done.model_name.as_str()), ("From the second", "Second · cloud"));
    assert!(done.notice.unwrap().ends_with("so Second carries on"));
    let (text, done) = talk(&engine, &[ChatMsg::user("Hi")]);
    let done = done.unwrap();
    assert_eq!((text.as_str(), done.model_name.as_str()), ("From this device", "Near"));
    assert!(done.notice.unwrap().ends_with("so Near carries on"));
}

#[test]
fn what_a_service_cost_this_month_is_added_up() {
    let mut state = OrrynState::ephemeral();
    let paid = Model { cost: Some(super::Cost { read: 3.0, write: 15.0 }), ..small() };
    state.spend("a", &paid, 100_000, 10_000);
    state.spend("a", &paid, 100_000, 10_000);
    state.spend("b", &small(), 5, 5);
    state.spend("c", &Model { free: true, ..small() }, 5, 5);
    let spent = state.spent_by("a").unwrap();
    assert_eq!((spent.asked, spent.read, spent.wrote, spent.unpriced), (2, 200_000, 20_000, false));
    assert_eq!(super::dollars(spent.dollars), "$0.90");
    assert!(state.spent_by("b").unwrap().unpriced && !state.spent_by("c").unwrap().unpriced);
    state.spent[0].month = "2020-01".into();
    assert!(state.spent_by("a").is_none(), "an old month still counts");
    assert_eq!(super::dollars(0.004), "under $0.01");
}

#[test]
fn a_short_wait_and_a_passing_fault_are_waited_out() {
    let server = serve(vec![wrong(429, "Retry-After: 1\r\n", "Slow down"), wrong(503, "", "Busy"), words("Here")]);
    let (engine, _state) = engine(&server, small());
    let (text, done) = talk(&engine, &[ChatMsg::user("Hi")]);
    assert_eq!((text.as_str(), done.unwrap().notice), ("Here", None));
}

#[test]
fn a_server_that_knows_fewer_options_gets_a_plain_request() {
    let server = serve(vec![wrong(400, "", "Unknown field stream_options"), words("Here"), words("Again")]);
    let (engine, _state) = engine(&server, small());
    assert_eq!(talk(&engine, &[ChatMsg::user("Hi")]).0, "Here");
    assert_eq!(talk(&engine, &[ChatMsg::user("Hi")]).0, "Again");
    let asked = server.asked.lock();
    assert!(asked[0]["stream_options"].is_object() && asked[1]["stream_options"].is_null() && asked[2]["stream_options"].is_null());
}

#[test]
fn a_chat_that_is_too_long_is_shortened_and_sent_again() {
    let server = serve(vec![wrong(400, "", "This model's maximum context length is 8192 tokens"), words("Here")]);
    let (engine, _state) = engine(&server, small());
    let mut messages = Vec::new();
    for at in 0..40 {
        messages.push(ChatMsg::user(format!("{at} {}", "x".repeat(2_000))));
        messages.push(ChatMsg::Assistant { thought: String::new(), content: "Yes".into(), tool_calls: Vec::new() });
    }
    messages.push(ChatMsg::user("The last question"));
    assert_eq!(talk(&engine, &messages).0, "Here");
    let asked = server.asked.lock();
    let size = |at: usize| asked[at].to_string().len();
    assert!(size(1) * 3 < size(0) * 2, "{} {}", size(0), size(1));
    assert!(asked[1].to_string().contains("The last question"));
}

#[test]
fn a_wrong_key_is_said_plainly() {
    let server = serve(vec![wrong(401, "", "Incorrect API key provided.")]);
    let (engine, _state) = engine(&server, small());
    let problem = talk(&engine, &[ChatMsg::user("Hi")]).1.unwrap_err();
    assert!(problem.contains("did not accept") && problem.contains("Cloud models"), "{problem}");
}
