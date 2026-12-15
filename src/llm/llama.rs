use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use hf_chat_template::{ChatTemplate, Content, Message, RenderInput};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
use llama_cpp_2::context::session::LlamaStateSeqFlags;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use serde_json::{Map, Value, json};

use super::{ChatMsg, GenerationStats, InferenceEngine};

const START_CTX: u32 = if cfg!(target_os = "android") {
    6144
} else {
    8192
};
const SMALLEST_CTX: u32 = 1024;
const RUNTIME_MEMORY: u64 = 300 * 1024 * 1024;
const REPLY_RESERVE: usize = 1024;
const N_BATCH: usize = 512;
const N_UBATCH: u32 = 256;
const CALL_TOKENS: &[&str] = &[
    "<tool_call>",
    "</tool_call>",
    "<|tool_call>",
    "<tool_call|>",
    "<|tool_call|>",
    "<|/tool_call|>",
    "<|tool_call_start|>",
    "<|tool_call_end|>",
    "<start_function_call>",
    "<end_function_call>",
    "<|python_tag|>",
    "[TOOL_CALLS]",
    "[ARGS]",
    "<|\"|>",
    "<escape>",
];
const THOUGHT_TOKENS: [&str; 6] = [
    "<think>",
    "</think>",
    "<|channel>",
    "<channel|>",
    "<|channel|>",
    "<|message|>",
];

struct CachedRuntime {
    path: PathBuf,
    ctx: Option<LlamaContext<'static>>,
    model: *mut LlamaModel,
    n_ctx: u32,
    ctx_limit: u32,
    cached_tokens: Vec<LlamaToken>,
    jinja_tmpl: Option<ChatTemplate>,
    tmpl_supports_tools: bool,
    bos_str: String,
    eos_str: String,
}

unsafe impl Send for CachedRuntime {}

impl Drop for CachedRuntime {
    fn drop(&mut self) {
        self.ctx = None;
        if !self.model.is_null() {
            unsafe {
                drop(Box::from_raw(self.model));
            }
            self.model = std::ptr::null_mut();
        }
    }
}

static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();
static RUNTIME: OnceLock<Mutex<Option<CachedRuntime>>> = OnceLock::new();

fn backend() -> Result<&'static LlamaBackend, String> {
    BACKEND
        .get_or_init(|| {
            check_cpu()?;
            LlamaBackend::init().map_err(|e| format!("llama backend init: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(target_os = "android")]
fn check_cpu() -> Result<(), String> {
    const HALF_FLOAT: libc::c_ulong = 1 << 10;
    const DOT_PRODUCT: libc::c_ulong = 1 << 20;
    let needed = HALF_FLOAT | DOT_PRODUCT;
    if unsafe { libc::getauxval(libc::AT_HWCAP) } & needed == needed {
        Ok(())
    } else {
        Err("This phone's processor is too old to run local models.".into())
    }
}

#[cfg(not(target_os = "android"))]
fn check_cpu() -> Result<(), String> {
    Ok(())
}

fn runtime_slot() -> &'static Mutex<Option<CachedRuntime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

pub fn unload_cached_model(path: Option<&Path>) {
    let mut guard = match runtime_slot().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let should_clear = match (path, guard.as_ref()) {
        (None, Some(_)) => true,
        (Some(target), Some(rt)) => rt.path == target,
        _ => false,
    };
    if should_clear {
        *guard = None;
    }
}

fn special_token_text(model: &LlamaModel, token: LlamaToken) -> String {
    let vocab = model.vocab();
    let bytes = vocab.token_to_piece(token, true, None);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn context_limit(model: &LlamaModel) -> u32 {
    let trained = match model.n_ctx_train() {
        0 => START_CTX,
        n => n,
    };
    let heads = u64::from(model.n_head().max(1));
    let kv_heads = match model.n_head_kv() {
        0 => heads,
        n => u64::from(n),
    };
    let arch = model
        .meta_val_str("general.architecture")
        .unwrap_or_default();
    let width = |name: &str| {
        model
            .meta_val_str(&format!("{arch}.attention.{name}"))
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(model.n_embd().max(1) as u64 / heads)
    };
    let cells =
        u64::from(model.n_layer()) * kv_heads * (width("key_length") + width("value_length"));
    let per_token = cells * 17 / 16 + 1024;
    let weights = model.size();
    let spare =
        crate::device::model_memory().saturating_sub(weights + weights / 10 + RUNTIME_MEMORY);
    let fits = u32::try_from(spare / per_token).unwrap_or(u32::MAX) / 256 * 256;
    trained.min(fits.max(START_CTX))
}

fn open_context(
    model: &'static LlamaModel,
    size: u32,
) -> Result<(LlamaContext<'static>, bool), String> {
    let be = backend()?;
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 4) as i32)
        .unwrap_or(4);
    let base = || {
        LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(size))
            .with_n_batch(N_BATCH as u32)
            .with_n_ubatch(N_UBATCH)
            .with_n_threads(n_threads)
            .with_n_threads_batch(n_threads)
    };
    let compact = base()
        .with_type_k(KvCacheType::Q8_0)
        .with_type_v(KvCacheType::Q8_0)
        .with_flash_attention_policy(1);
    if let Ok(ctx) = model.new_context(be, compact) {
        return Ok((ctx, true));
    }
    model
        .new_context(be, base())
        .map(|ctx| (ctx, false))
        .map_err(|e| format!("Failed to create inference context: {e}"))
}

fn grow(rt: &mut CachedRuntime, needed: u32) -> Result<bool, String> {
    let needed = needed.min(rt.ctx_limit);
    if needed <= rt.n_ctx {
        return Ok(false);
    }
    let model: &'static LlamaModel = unsafe { &*rt.model };
    let old = rt.n_ctx;
    let state = match rt.ctx.as_ref() {
        Some(ctx) if !rt.cached_tokens.is_empty() => {
            ctx.state_seq_get(0, LlamaStateSeqFlags::empty()).ok()
        }
        _ => None,
    };
    rt.ctx = None;
    let roomy = old.saturating_mul(2).max(needed).min(rt.ctx_limit);
    let mut opened = open_context(model, roomy);
    if opened.is_err() && needed < roomy {
        opened = open_context(model, needed);
    }
    let grown = opened.is_ok();
    let mut ctx = match opened {
        Ok((ctx, _)) => ctx,
        Err(_) => {
            rt.ctx_limit = old;
            open_context(model, old)?.0
        }
    };
    rt.n_ctx = ctx.n_ctx();
    let restored = state.is_some_and(|state| ctx.state_seq_set(&state, 0).is_ok());
    if !restored {
        ctx.clear_kv_cache();
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        let mut pos = 0;
        for chunk in rt.cached_tokens.chunks(N_BATCH) {
            batch.clear();
            for (i, &token) in chunk.iter().enumerate() {
                batch
                    .add(token, pos + i as i32, &[0], i + 1 == chunk.len())
                    .map_err(|e| format!("Batch add failed: {e}"))?;
            }
            if let Err(e) = ctx.decode(&mut batch) {
                ctx.clear_kv_cache();
                rt.cached_tokens.clear();
                rt.ctx = Some(ctx);
                return Err(format!("Prompt decode failed: {e}"));
            }
            pos += chunk.len() as i32;
        }
    }
    rt.ctx = Some(ctx);
    Ok(grown)
}

fn ensure_runtime<'a>(
    guard: &'a mut Option<CachedRuntime>,
    path: &Path,
) -> Result<&'a mut CachedRuntime, String> {
    let need_load = match guard.as_ref() {
        Some(rt) => rt.path != path || rt.ctx.is_none(),
        None => true,
    };
    if need_load {
        *guard = None;
        let be = backend()?;
        let model_params = LlamaModelParams::default();
        let boxed = Box::new(
            LlamaModel::load_from_file(be, path, &model_params)
                .map_err(|e| format!("Failed to load GGUF model: {e}"))?,
        );
        let model_ptr = Box::into_raw(boxed);
        let model_ref: &'static LlamaModel = unsafe { &*model_ptr };
        let mut ctx_limit = context_limit(model_ref);
        let mut size = START_CTX.min(ctx_limit);
        let (ctx, compact) = loop {
            match open_context(model_ref, size) {
                Ok(opened) => break opened,
                Err(_) if size / 2 >= SMALLEST_CTX => {
                    size /= 2;
                    ctx_limit = size;
                }
                Err(e) => {
                    unsafe {
                        drop(Box::from_raw(model_ptr));
                    }
                    return Err(e);
                }
            }
        };
        if !compact {
            ctx_limit = (ctx_limit / 2).max(size);
        }

        let raw_tmpl = model_ref
            .chat_template(None)
            .ok()
            .and_then(|t| t.to_string().ok())
            .filter(|s| !s.trim().is_empty());
        let tmpl_supports_tools = raw_tmpl
            .as_deref()
            .map(|s| s.contains("tools"))
            .unwrap_or(false);
        let jinja_tmpl = raw_tmpl
            .as_deref()
            .and_then(|s| ChatTemplate::from_str(s).ok());
        let vocab = model_ref.vocab();
        let bos_str = special_token_text(model_ref, vocab.bos());
        let eos_str = special_token_text(model_ref, vocab.eos());

        *guard = Some(CachedRuntime {
            path: path.to_path_buf(),
            n_ctx: ctx.n_ctx(),
            ctx_limit,
            ctx: Some(ctx),
            model: model_ptr,
            cached_tokens: Vec::new(),
            jinja_tmpl,
            tmpl_supports_tools,
            bos_str,
            eos_str,
        });
    }
    guard
        .as_mut()
        .ok_or_else(|| "Model runtime unavailable".to_string())
}

fn sampler(model: &LlamaModel, seed: u32, page: bool) -> LlamaSampler {
    let read = |key: &str, fallback: f32| {
        model
            .meta_val_str(&format!("general.sampling.{key}"))
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(fallback)
    };
    let temp = read("temp", 0.8);
    let mut chain = vec![
        LlamaSampler::penalties(
            model.n_vocab(),
            read("penalty_last_n", 64.0) as i32,
            if page {
                1.0
            } else {
                read("penalty_repeat", 1.05)
            },
            0.0,
            0.0,
        ),
        LlamaSampler::top_k(read("top_k", 40.0) as i32),
        LlamaSampler::top_p(read("top_p", 0.95), 1),
        LlamaSampler::min_p(read("min_p", 0.05), 1),
    ];
    if temp > 0.0 {
        chain.push(LlamaSampler::temp(temp));
        chain.push(LlamaSampler::dist(seed));
    } else {
        chain.push(LlamaSampler::greedy());
    }
    LlamaSampler::chain_simple(chain)
}

pub struct LlamaEngine {
    label: String,
    path: PathBuf,
    think: bool,
    page: bool,
    budget: usize,
}

impl LlamaEngine {
    pub fn load(
        path: &Path,
        name: &str,
        think: bool,
        page: bool,
        budget: usize,
    ) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("Missing model file: {}", path.display()));
        }
        let mut guard = runtime_slot()
            .lock()
            .map_err(|_| "Inference lock poisoned".to_string())?;
        let rt = ensure_runtime(&mut guard, path)?;
        super::note_context(rt.cached_tokens.len() as u32, rt.ctx_limit);
        Ok(Self {
            label: name.to_string(),
            path: path.to_path_buf(),
            think,
            page,
            budget,
        })
    }

    fn render_template(
        rt: &CachedRuntime,
        messages: &[ChatMsg],
        tools: &[Value],
        system_text: &str,
        think: bool,
    ) -> Option<(String, bool)> {
        if let Some(ref tmpl) = rt.jinja_tmpl {
            let mut hf_msgs: Vec<Message> = Vec::with_capacity(messages.len() + 1);
            if !system_text.is_empty() {
                hf_msgs.push(Message::system(system_text.to_string()));
            }
            for m in messages {
                match m {
                    ChatMsg::User(text) => hf_msgs.push(Message::user(text.clone())),
                    ChatMsg::Assistant {
                        content,
                        tool_calls,
                    } => {
                        let tc_vals: Vec<Value> = tool_calls
                            .iter()
                            .map(|tc| {
                                json!({
                                    "id": tc.id,
                                    "type": "function",
                                    "function": {
                                        "name": tc.name,
                                        "arguments": tc.arguments,
                                    }
                                })
                            })
                            .collect();
                        hf_msgs.push(Message {
                            role: "assistant".to_string(),
                            content: if content.is_empty() && !tc_vals.is_empty() {
                                None
                            } else {
                                Some(Content::Text(content.clone()))
                            },
                            tool_calls: tc_vals,
                            extra: Map::new(),
                        });
                    }
                    ChatMsg::Tool {
                        call_id,
                        name,
                        content,
                    } => {
                        let mut extra = Map::new();
                        extra.insert("name".to_string(), Value::String(name.clone()));
                        extra.insert("tool_call_id".to_string(), Value::String(call_id.clone()));
                        hf_msgs.push(Message {
                            role: "tool".to_string(),
                            content: Some(Content::Text(content.clone())),
                            tool_calls: Vec::new(),
                            extra,
                        });
                    }
                }
            }
            let mut extra = Map::new();
            extra.insert("enable_thinking".to_string(), Value::Bool(think));
            if !rt.bos_str.is_empty() {
                extra.insert("bos_token".to_string(), Value::String(rt.bos_str.clone()));
            }
            if !rt.eos_str.is_empty() {
                extra.insert("eos_token".to_string(), Value::String(rt.eos_str.clone()));
            }
            let input = RenderInput {
                messages: hf_msgs,
                tools: tools.to_vec(),
                documents: Vec::new(),
                add_generation_prompt: true,
                extra,
            };
            if let Ok(rendered) = tmpl.render(&input) {
                if !rendered.trim().is_empty() {
                    let has_bos = !rt.bos_str.is_empty() && rendered.starts_with(&rt.bos_str);
                    return Some((rendered, !has_bos));
                }
            }
        }
        None
    }

    fn render_prompt(
        rt: &CachedRuntime,
        model: &LlamaModel,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        think: bool,
    ) -> (String, bool) {
        let mut system_text = memory_context.trim().to_string();
        let used = !tools.is_empty() || messages.iter().any(|m| matches!(m, ChatMsg::Tool { .. }));
        if rt.tmpl_supports_tools || !used {
            if let Some(done) = Self::render_template(rt, messages, tools, &system_text, think) {
                return done;
            }
        }
        let plain = plain_messages(messages);
        let messages = &plain[..];
        if !tools.is_empty() {
            if !system_text.is_empty() {
                system_text.push_str("\n\n");
            }
            system_text.push_str(&tool_guide(tools));
        }
        if used {
            if let Some(done) = Self::render_template(rt, messages, &[], &system_text, think) {
                return done;
            }
        }

        let mut msgs = Vec::new();
        if !system_text.is_empty() {
            if let Ok(m) = LlamaChatMessage::new("system".into(), system_text.clone()) {
                msgs.push(m);
            }
        }
        for m in messages {
            match m {
                ChatMsg::User(text) => {
                    if let Ok(lm) = LlamaChatMessage::new("user".into(), text.clone()) {
                        msgs.push(lm);
                    }
                }
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                } => {
                    let mut body = content.clone();
                    for tc in tool_calls {
                        if !body.is_empty() {
                            body.push('\n');
                        }
                        let payload = json!({"name": tc.name, "arguments": tc.arguments});
                        body.push_str(&format!("<tool_call>\n{}\n</tool_call>", payload));
                    }
                    if let Ok(lm) = LlamaChatMessage::new("assistant".into(), body) {
                        msgs.push(lm);
                    }
                }
                ChatMsg::Tool { content, .. } => {
                    let wrapped = format!("<tool_response>\n{}\n</tool_response>", content);
                    if let Ok(lm) = LlamaChatMessage::new("user".into(), wrapped) {
                        msgs.push(lm);
                    }
                }
            }
        }

        if let Ok(tmpl) = model.chat_template(None) {
            if let Ok(formatted) = model.apply_chat_template(&tmpl, &msgs, true) {
                if !formatted.trim().is_empty() {
                    return (formatted, true);
                }
            }
        }

        let mut out = String::new();
        if !system_text.is_empty() {
            out.push_str("<|im_start|>system\n");
            out.push_str(&system_text);
            out.push_str("<|im_end|>\n");
        }
        for m in messages {
            match m {
                ChatMsg::User(text) => {
                    out.push_str("<|im_start|>user\n");
                    out.push_str(text);
                    out.push_str("<|im_end|>\n");
                }
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                } => {
                    out.push_str("<|im_start|>assistant\n");
                    out.push_str(content);
                    for tc in tool_calls {
                        let payload = json!({"name": tc.name, "arguments": tc.arguments});
                        out.push_str(&format!("<tool_call>\n{}\n</tool_call>\n", payload));
                    }
                    out.push_str("<|im_end|>\n");
                }
                ChatMsg::Tool { content, .. } => {
                    out.push_str("<|im_start|>user\n<tool_response>\n");
                    out.push_str(content);
                    out.push_str("\n</tool_response><|im_end|>\n");
                }
            }
        }
        out.push_str("<|im_start|>assistant\n");
        (out, true)
    }
}

fn tool_guide(tools: &[Value]) -> String {
    let list: Vec<String> = tools.iter().map(|t| t["function"].to_string()).collect();
    format!(
        "You can use these tools on the user's device:\n{}\n\nTo use one, reply with only this and wait for the result:\n<tool_call>\n{{\"name\": \"tool name\", \"arguments\": {{}}}}\n</tool_call>\nFor anything else, answer normally.",
        list.join("\n")
    )
}

fn plain_messages(messages: &[ChatMsg]) -> Vec<ChatMsg> {
    let mut plain: Vec<ChatMsg> = Vec::with_capacity(messages.len());
    let mut results = false;
    for message in messages {
        match message {
            ChatMsg::User(text) => plain.push(ChatMsg::User(text.clone())),
            ChatMsg::Assistant {
                content,
                tool_calls,
            } => {
                let mut body = content.clone();
                for call in tool_calls {
                    let payload = json!({"name": call.name, "arguments": call.arguments});
                    body.push_str(&format!("\n<tool_call>\n{payload}\n</tool_call>"));
                }
                plain.push(ChatMsg::Assistant {
                    content: body.trim().to_string(),
                    tool_calls: Vec::new(),
                });
            }
            ChatMsg::Tool { content, .. } => {
                let wrapped = format!("<tool_response>\n{content}\n</tool_response>");
                match plain.last_mut() {
                    Some(ChatMsg::User(text)) if results => {
                        text.push('\n');
                        text.push_str(&wrapped);
                    }
                    _ => plain.push(ChatMsg::User(wrapped)),
                }
            }
        }
        results = matches!(message, ChatMsg::Tool { .. });
    }
    plain
}

fn feed(
    rt: &mut CachedRuntime,
    tokens: &[LlamaToken],
    batch: &mut LlamaBatch,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let ctx = rt
        .ctx
        .as_mut()
        .ok_or_else(|| "Inference context missing".to_string())?;

    let mut lcp = 0usize;
    let max_cmp = rt.cached_tokens.len().min(tokens.len().saturating_sub(1));
    while lcp < max_cmp && rt.cached_tokens[lcp] == tokens[lcp] {
        lcp += 1;
    }

    if lcp > 0
        && lcp < rt.cached_tokens.len()
        && !matches!(
            ctx.clear_kv_cache_seq(Some(0), Some(lcp as u32), None),
            Ok(true)
        )
    {
        lcp = 0;
    }
    if lcp == 0 {
        ctx.clear_kv_cache();
    }
    rt.cached_tokens.truncate(lcp);

    let mut pos: i32 = lcp as i32;
    let total_prompt = tokens.len();
    let mut retried = false;
    'prompt: loop {
        for chunk in tokens[pos as usize..].chunks(N_BATCH) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            batch.clear();
            for (i, &tok) in chunk.iter().enumerate() {
                let is_last_overall = (pos as usize) + i + 1 == total_prompt;
                batch
                    .add(tok, pos + i as i32, &[0], is_last_overall)
                    .map_err(|e| format!("Batch add failed: {e}"))?;
            }
            if let Err(error) = ctx.decode(batch) {
                if retried {
                    return Err(format!("Prompt decode failed: {error}"));
                }
                retried = true;
                ctx.clear_kv_cache();
                rt.cached_tokens.clear();
                pos = 0;
                continue 'prompt;
            }
            rt.cached_tokens.extend_from_slice(chunk);
            pos += chunk.len() as i32;
        }
        break;
    }
    Ok(true)
}

impl InferenceEngine for LlamaEngine {
    fn label(&self) -> &str {
        &self.label
    }

    fn ready(&self) -> bool {
        true
    }

    fn supports_tools(&self) -> bool {
        true
    }

    fn warm(&self, tools: &[Value], context: &str) {
        let Ok(mut guard) = runtime_slot().lock() else {
            return;
        };
        let Ok(rt) = ensure_runtime(&mut guard, &self.path) else {
            return;
        };
        if !rt.cached_tokens.is_empty() {
            return;
        }
        let model: &LlamaModel = unsafe { &*rt.model };
        let [one, two] = ["a", "1"].map(|text| {
            let messages = [ChatMsg::User(text.into())];
            let (prompt, add_bos) =
                Self::render_prompt(rt, model, &messages, tools, context, self.think);
            model.vocab().tokenize(prompt.as_bytes(), add_bos, true)
        });
        let shared = one.iter().zip(&two).take_while(|(a, b)| a == b).count();
        if shared == 0 || grow(rt, (shared + REPLY_RESERVE) as u32).is_err() {
            return;
        }
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        let _ = feed(rt, &one[..shared], &mut batch, &AtomicBool::new(false));
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<GenerationStats, String> {
        let mut guard = runtime_slot()
            .lock()
            .map_err(|_| "Inference lock poisoned".to_string())?;
        let rt = ensure_runtime(&mut guard, &self.path)?;
        let model: &LlamaModel = unsafe { &*rt.model };

        let (messages, opening) = match messages.split_last() {
            Some((
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                },
                earlier,
            )) if tool_calls.is_empty() => (earlier, content.as_str()),
            _ => (messages, ""),
        };
        let vocab = model.vocab();
        let reserve = REPLY_RESERVE.min(rt.ctx_limit as usize / 4);
        let mut first = 0;
        let (tokens, thought_opened) = loop {
            let (mut prompt, add_bos) = Self::render_prompt(
                rt,
                model,
                &messages[first..],
                tools,
                memory_context,
                self.think,
            );
            let opened = prompt.trim_end().ends_with("<think>");
            match opening.strip_prefix("<think>") {
                Some(rest) if opened => prompt.push_str(rest.trim_start_matches('\n')),
                _ => prompt.push_str(opening),
            }
            let mut tokens = vocab.tokenize(prompt.as_bytes(), add_bos, true);
            grow(rt, (tokens.len() + reserve) as u32)?;
            let max_prompt = (rt.n_ctx as usize).saturating_sub(reserve);
            if tokens.len() <= max_prompt {
                break (tokens, opened);
            }
            let later = messages
                .iter()
                .enumerate()
                .skip(first + 1)
                .find(|(_, m)| matches!(m, ChatMsg::User(_)));
            match later {
                Some((index, _)) => first = index,
                None => {
                    let tail = tokens.split_off(tokens.len() - max_prompt * 2 / 3);
                    tokens.truncate(max_prompt / 3);
                    tokens.extend(tail);
                    break (tokens, opened);
                }
            }
        };
        if tokens.is_empty() {
            return Err("Prompt tokenized to 0 tokens".into());
        }
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        if !feed(rt, &tokens, &mut batch, cancel)? {
            return Ok(GenerationStats {
                model_name: self.label.clone(),
                tokens: 0,
                tok_per_sec: 0.0,
                truncated: false,
            });
        }
        let mut pos = tokens.len() as i32;

        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(42);

        let mut sampler = sampler(model, seed, self.page);

        let mut generated = 0usize;
        let mut pending_bytes: Vec<u8> = Vec::new();
        let mut emitted_any = false;
        let mut finished = false;
        if thought_opened && opening.is_empty() {
            on_chunk("<think>\n");
            emitted_any = true;
        }
        let mut thinking = thought_opened && !opening.contains("</think>");
        let mut thought = 0usize;
        let mut thought_tail = String::new();
        let mut closing: VecDeque<LlamaToken> = VecDeque::new();
        let started = Instant::now();

        loop {
            super::note_context(pos as u32, rt.ctx_limit);
            if cancel.load(Ordering::Relaxed) {
                finished = true;
                break;
            }
            let last_idx = batch.n_tokens() - 1;
            let ctx = rt.ctx.as_mut().ok_or("Inference context missing")?;
            let token = match closing.pop_front() {
                Some(token) => token,
                None => sampler.sample(ctx, last_idx),
            };

            if vocab.is_eog(token) {
                finished = true;
                break;
            }

            let mut piece = vocab.token_to_piece(token, false, None);
            if piece.is_empty() {
                let marker = vocab.token_to_piece(token, true, None);
                let calling = CALL_TOKENS.iter().filter(|_| !tools.is_empty());
                if THOUGHT_TOKENS
                    .iter()
                    .chain(calling)
                    .any(|m| m.as_bytes() == &marker[..])
                {
                    piece = marker;
                }
            }
            if thinking {
                thought += 1;
                thought_tail.push_str(&String::from_utf8_lossy(&piece));
                if thought_tail.contains("</think>") {
                    thinking = false;
                } else if self.budget > 0 && thought == self.budget {
                    closing = vocab.tokenize(b"\n</think>\n\n", false, true).into();
                }
                let keep = thought_tail.len().saturating_sub(16);
                if let Some(cut) =
                    (keep..thought_tail.len()).find(|at| thought_tail.is_char_boundary(*at))
                {
                    thought_tail.drain(..cut);
                }
            } else if thought == 0 && piece == b"<think>" {
                thinking = true;
            }
            pending_bytes.extend_from_slice(&piece);

            match std::str::from_utf8(&pending_bytes) {
                Ok(valid) => {
                    let s = if !emitted_any {
                        valid.trim_start()
                    } else {
                        valid
                    };
                    if !s.is_empty() {
                        emitted_any = true;
                        on_chunk(s);
                    }
                    pending_bytes.clear();
                }
                Err(err) => {
                    let valid_up_to = err.valid_up_to();
                    if valid_up_to > 0 {
                        if let Ok(valid) = std::str::from_utf8(&pending_bytes[..valid_up_to]) {
                            let s = if !emitted_any {
                                valid.trim_start()
                            } else {
                                valid
                            };
                            if !s.is_empty() {
                                emitted_any = true;
                                on_chunk(s);
                            }
                        }
                        pending_bytes.drain(..valid_up_to);
                    }
                }
            }

            generated += 1;
            if pos as u32 >= rt.n_ctx && !grow(rt, pos as u32 + 1)? {
                break;
            }
            let ctx = rt.ctx.as_mut().ok_or("Inference context missing")?;
            batch.clear();
            batch
                .add(token, pos, &[0], true)
                .map_err(|e| format!("Decode batch add failed: {e}"))?;
            ctx.decode(&mut batch)
                .map_err(|e| format!("Token decode failed: {e}"))?;
            rt.cached_tokens.push(token);
            pos += 1;
        }

        if !pending_bytes.is_empty() {
            let tail = String::from_utf8_lossy(&pending_bytes);
            if !tail.is_empty() {
                on_chunk(&tail);
            }
        }

        let elapsed = started.elapsed().as_secs_f32().max(0.01);
        Ok(GenerationStats {
            model_name: self.label.clone(),
            tokens: generated,
            tok_per_sec: generated as f32 / elapsed,
            truncated: !finished,
        })
    }
}
