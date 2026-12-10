use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use hf_chat_template::{ChatTemplate, Content, Message, RenderInput};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use serde_json::{Map, Value, json};

use super::{ChatMsg, GenerationStats, InferenceEngine, ResponseFormat};

const N_CTX: u32 = 4096;
const N_BATCH: usize = 512;
const N_UBATCH: u32 = 256;

const A2UI_GBNF: &str = r#"root ::= "{\"summary\":" string ",\"blocks\":[" block ("," block)* "]}"
block ::= insight | chart | todo | table | plan | progress | metrics | comparison | recommendation | choice | suggestions | code | tabs | keyvalue
insight ::= "{\"type\":\"insight\",\"title\":" string ",\"body\":" string ",\"metrics\":[" mitem ("," mitem)* "],\"points\":[" bar ("," bar)* "]}"
chart ::= "{\"type\":\"chart\",\"title\":" string ",\"unit\":" string ",\"bars\":[" bar ("," bar)* "]}"
bar ::= "{\"label\":" string ",\"value\":" number "}"
todo ::= "{\"type\":\"todo\",\"title\":" string ",\"items\":[" string ("," string)* "]}"
table ::= "{\"type\":\"table\",\"title\":" string ",\"headers\":[" string ("," string)* "],\"rows\":[" strrow ("," strrow)* "]}"
strrow ::= "[" string ("," string)* "]"
plan ::= "{\"type\":\"plan\",\"title\":" string ",\"steps\":[" tstep ("," tstep)* "]}"
tstep ::= "{\"title\":" string ",\"detail\":" string ",\"status\":" ("\"done\"" | "\"active\"" | "\"pending\"") "}"
progress ::= "{\"type\":\"progress\",\"title\":" string ",\"items\":[" pitem ("," pitem)* "]}"
pitem ::= "{\"label\":" string ",\"percent\":" number ",\"note\":" string "}"
metrics ::= "{\"type\":\"metrics\",\"title\":" string ",\"items\":[" mitem ("," mitem)* "]}"
mitem ::= "{\"label\":" string ",\"value\":" string ",\"hint\":" string "}"
comparison ::= "{\"type\":\"comparison\",\"title\":" string ",\"columns\":[" col ("," col)* "]}"
col ::= "{\"title\":" string ",\"badge\":" string ",\"points\":[" string ("," string)* "]}"
recommendation ::= "{\"type\":\"recommendation\",\"title\":" string ",\"description\":" string ",\"primary_label\":" string ",\"prompt\":" string "}"
choice ::= "{\"type\":\"choice\",\"label\":" string ",\"options\":[" string ("," string)* "]}"
suggestions ::= "{\"type\":\"suggestions\",\"items\":[" string ("," string)* "]}"
code ::= "{\"type\":\"code\",\"language\":" string ",\"code\":" string "}"
tabs ::= "{\"type\":\"tabs\",\"title\":" string ",\"tabs\":[" tabitem ("," tabitem)* "]}"
tabitem ::= "{\"label\":" string ",\"body\":" string ",\"bullets\":[" string ("," string)* "]}"
keyvalue ::= "{\"type\":\"keyvalue\",\"title\":" string ",\"rows\":[" kvrow ("," kvrow)* "]}"
kvrow ::= "{\"key\":" string ",\"value\":" string "}"
string ::= "\"" [^"\\\x00-\x1F\x7F]{1,400} "\""
number ::= "-"? ([0-9] | [1-9] [0-9]{0,9}) ("." [0-9]{1,4})?
"#;

struct CachedRuntime {
    path: PathBuf,
    ctx: Option<LlamaContext<'static>>,
    model: *mut LlamaModel,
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
        .get_or_init(|| LlamaBackend::init().map_err(|e| format!("llama backend init: {e}")))
        .as_ref()
        .map_err(Clone::clone)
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

fn ensure_runtime<'a>(
    guard: &'a mut Option<CachedRuntime>,
    path: &Path,
) -> Result<&'a mut CachedRuntime, String> {
    let need_load = match guard.as_ref() {
        Some(rt) => rt.path != path,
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
        let n_threads = std::thread::available_parallelism()
            .map(|n| (n.get().min(4).max(2)) as i32)
            .unwrap_or(4);
        let model_ref: &'static LlamaModel = unsafe { &*model_ptr };
        let ctx_params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(N_CTX))
            .with_n_batch(N_BATCH as u32)
            .with_n_ubatch(N_UBATCH)
            .with_n_threads(n_threads)
            .with_n_threads_batch(n_threads)
            .with_type_k(KvCacheType::Q8_0)
            .with_type_v(KvCacheType::Q8_0)
            .with_flash_attention_policy(1);
        let ctx = match model_ref.new_context(be, ctx_params) {
            Ok(c) => c,
            Err(_) => {
                let fallback_params = LlamaContextParams::default()
                    .with_n_ctx(NonZeroU32::new(N_CTX))
                    .with_n_batch(N_BATCH as u32)
                    .with_n_ubatch(N_UBATCH)
                    .with_n_threads(n_threads)
                    .with_n_threads_batch(n_threads);
                match model_ref.new_context(be, fallback_params) {
                    Ok(c) => c,
                    Err(e) => {
                        unsafe {
                            drop(Box::from_raw(model_ptr));
                        }
                        return Err(format!("Failed to create inference context: {e}"));
                    }
                }
            }
        };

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

pub struct LlamaEngine {
    label: String,
    path: PathBuf,
}

impl LlamaEngine {
    pub fn load(path: &Path, name: &str) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("Missing model file: {}", path.display()));
        }
        let mut guard = runtime_slot()
            .lock()
            .map_err(|_| "Inference lock poisoned".to_string())?;
        let _ = ensure_runtime(&mut guard, path)?;
        Ok(Self {
            label: name.to_string(),
            path: path.to_path_buf(),
        })
    }

    fn render_prompt(
        rt: &CachedRuntime,
        model: &LlamaModel,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        format: ResponseFormat,
    ) -> (String, bool) {
        let mut system_parts: Vec<String> = Vec::new();
        if format == ResponseFormat::StructuredA2ui {
            system_parts.push(
                "Output a JSON object {\"summary\":\"...\",\"blocks\":[...]} using these block types: insight, chart, table, todo, plan, progress, metrics, comparison, recommendation, choice, suggestions, code, tabs, keyvalue."
                    .to_string(),
            );
        }
        if !memory_context.trim().is_empty() {
            system_parts.push(format!("Context:\n{}", memory_context.trim()));
        }
        if !tools.is_empty() && !rt.tmpl_supports_tools {
            if let Ok(tools_json) = serde_json::to_string(tools) {
                system_parts.push(format!(
                    "<tools>\n{}\n</tools>\nCall any tool with <tool_call>{{\"name\":\"...\",\"arguments\":{{...}}}}</tool_call>.",
                    tools_json
                ));
            }
        }
        let system_text = system_parts.join("\n\n");

        let start = messages.len().saturating_sub(14);
        let slice = &messages[start..];

        if let Some(ref tmpl) = rt.jinja_tmpl {
            let mut hf_msgs: Vec<Message> = Vec::with_capacity(slice.len() + 1);
            if !system_text.is_empty() {
                hf_msgs.push(Message::system(system_text.clone()));
            }
            for m in slice {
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
            if !rt.bos_str.is_empty() {
                extra.insert("bos_token".to_string(), Value::String(rt.bos_str.clone()));
            }
            if !rt.eos_str.is_empty() {
                extra.insert("eos_token".to_string(), Value::String(rt.eos_str.clone()));
            }
            let input = RenderInput {
                messages: hf_msgs,
                tools: if rt.tmpl_supports_tools {
                    tools.to_vec()
                } else {
                    Vec::new()
                },
                documents: Vec::new(),
                add_generation_prompt: true,
                extra,
            };
            if let Ok(rendered) = tmpl.render(&input) {
                if !rendered.trim().is_empty() {
                    let has_bos = !rt.bos_str.is_empty() && rendered.starts_with(&rt.bos_str);
                    return (rendered, !has_bos);
                }
            }
        }

        let mut msgs = Vec::new();
        if !system_text.is_empty() {
            if let Ok(m) = LlamaChatMessage::new("system".into(), system_text.clone()) {
                msgs.push(m);
            }
        }
        for m in slice {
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
        for m in slice {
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

impl InferenceEngine for LlamaEngine {
    fn label(&self) -> &str {
        &self.label
    }

    fn ready(&self) -> bool {
        true
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        format: ResponseFormat,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<GenerationStats, String> {
        let mut guard = runtime_slot()
            .lock()
            .map_err(|_| "Inference lock poisoned".to_string())?;
        let rt = ensure_runtime(&mut guard, &self.path)?;
        let model: &LlamaModel = unsafe { &*rt.model };

        let (prompt, add_bos) =
            Self::render_prompt(rt, model, messages, tools, memory_context, format);
        let ctx = rt
            .ctx
            .as_mut()
            .ok_or_else(|| "Inference context missing".to_string())?;
        let vocab = model.vocab();
        let mut tokens = vocab.tokenize(prompt.as_bytes(), add_bos, true);
        if tokens.is_empty() {
            return Err("Prompt tokenized to 0 tokens".into());
        }

        let max_prompt = (N_CTX as usize).saturating_sub(512).max(256);
        if tokens.len() > max_prompt {
            let keep_from = tokens.len() - max_prompt;
            tokens = tokens.split_off(keep_from);
        }

        let mut lcp = 0usize;
        let max_cmp = rt.cached_tokens.len().min(tokens.len().saturating_sub(1));
        while lcp < max_cmp && rt.cached_tokens[lcp] == tokens[lcp] {
            lcp += 1;
        }

        if lcp == 0 {
            ctx.clear_kv_cache();
        } else if lcp < rt.cached_tokens.len() {
            let _ = ctx.clear_kv_cache_seq(Some(0), Some(lcp as u32), None);
        }
        rt.cached_tokens.truncate(lcp);

        let mut batch = LlamaBatch::new(N_BATCH, 1);
        let mut pos: i32 = lcp as i32;
        let total_prompt = tokens.len();
        for chunk in tokens[lcp..].chunks(N_BATCH) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(GenerationStats {
                    model_name: self.label.clone(),
                    tokens: 0,
                    tok_per_sec: 0.0,
                });
            }
            batch.clear();
            for (i, &tok) in chunk.iter().enumerate() {
                let is_last_overall = (pos as usize) + i + 1 == total_prompt;
                batch
                    .add(tok, pos + i as i32, &[0], is_last_overall)
                    .map_err(|e| format!("Batch add failed: {e}"))?;
            }
            ctx.decode(&mut batch)
                .map_err(|e| format!("Prompt decode failed: {e}"))?;
            rt.cached_tokens.extend_from_slice(chunk);
            pos += chunk.len() as i32;
        }

        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(42);

        let n_vocab = model.n_vocab();
        let mut chain: Vec<LlamaSampler> = Vec::new();
        if format == ResponseFormat::StructuredA2ui {
            if let Ok(g) = LlamaSampler::grammar(model, A2UI_GBNF, "root") {
                chain.push(g);
            }
            chain.push(LlamaSampler::penalties(n_vocab, 64, 1.15, 0.0, 0.0));
            chain.push(LlamaSampler::top_k(40));
            chain.push(LlamaSampler::temp(0.35));
            chain.push(LlamaSampler::top_p(0.9, 1));
            chain.push(LlamaSampler::dist(seed));
        } else {
            chain.push(LlamaSampler::penalties(n_vocab, 64, 1.1, 0.0, 0.0));
            chain.push(LlamaSampler::top_k(40));
            chain.push(LlamaSampler::temp(0.6));
            chain.push(LlamaSampler::top_p(0.9, 1));
            chain.push(LlamaSampler::dist(seed));
        }
        let mut sampler = LlamaSampler::chain_simple(chain);

        let max_gen: usize = 1024;
        let mut generated = 0usize;
        let mut pending_bytes: Vec<u8> = Vec::new();
        let mut emitted_any = false;
        let mut json_depth: i32 = 0;
        let mut json_in_str = false;
        let mut json_escape = false;
        let mut json_started = false;
        let started = Instant::now();

        for _ in 0..max_gen {
            if cancel.load(Ordering::Relaxed) || pos as u32 >= N_CTX {
                break;
            }
            let last_idx = batch.n_tokens() - 1;
            let token = sampler.sample(ctx, last_idx);

            if vocab.is_eog(token) {
                break;
            }

            let piece = vocab.token_to_piece(token, false, None);
            pending_bytes.extend_from_slice(&piece);

            let mut json_closed = false;
            match std::str::from_utf8(&pending_bytes) {
                Ok(valid) => {
                    let s = if !emitted_any {
                        valid.trim_start()
                    } else {
                        valid
                    };
                    if !s.is_empty() {
                        emitted_any = true;
                        if format == ResponseFormat::StructuredA2ui {
                            for ch in s.chars() {
                                if json_in_str {
                                    if json_escape {
                                        json_escape = false;
                                    } else if ch == '\\' {
                                        json_escape = true;
                                    } else if ch == '"' {
                                        json_in_str = false;
                                    }
                                } else {
                                    match ch {
                                        '"' => json_in_str = true,
                                        '{' => {
                                            json_started = true;
                                            json_depth += 1;
                                        }
                                        '}' => {
                                            json_depth -= 1;
                                            if json_started && json_depth <= 0 {
                                                json_closed = true;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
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
            if json_closed {
                rt.cached_tokens.push(token);
                break;
            }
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
        })
    }
}
