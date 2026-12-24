use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
use llama_cpp_2::context::session::{LlamaStateSeqFlags, SeqState};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::token::logit_bias::LlamaLogitBias;
use serde_json::{Value, json};

use crate::care::Pace;

use super::eyes::{self, Eyes, Look, SIGHT};
use super::graphics::{self, Place};
use super::template::{Calls, Template};
use super::thoughts::Follow;
use super::loops;
use super::{ChatMsg, GenerationStats, InferenceEngine, Photo, Shape, Wish};

const START_CTX: u32 = if cfg!(target_os = "android") {
    6144
} else {
    8192
};
const SMALLEST_CTX: u32 = 1024;
const RUNTIME_MEMORY: u64 = if cfg!(target_os = "macos") {
    450 * 1024 * 1024
} else {
    300 * 1024 * 1024
};
const SETTLED_THOUGHT: usize = 64;
const REPLY_RESERVE: usize = 1024;
const N_BATCH: usize = 512;
const WARM_STEP: usize = 64;
const MARKS: usize = if cfg!(target_os = "android") { 2 } else { 4 };
const MARK_GAP: usize = 16;
const OPENING: usize = 256;
const REST: Duration = Duration::from_secs(if cfg!(target_os = "android") { 5 * 60 } else { 15 * 60 });
const STEADY_TEMP: f32 = 0.4;
const N_UBATCH: u32 = if cfg!(target_os = "macos") { 512 } else { 256 };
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
const BLIND: &str = "\n\n(A photo is attached here, but this model cannot see photos. Say so if it matters.)";

struct Mark {
    at: usize,
    state: SeqState,
}

struct Shot {
    at: usize,
    look: Arc<Look>,
}

impl Shot {
    fn end(&self) -> usize {
        self.at + self.look.places
    }
}

#[derive(Default)]
struct Prompt {
    tokens: Vec<LlamaToken>,
    shots: Vec<Shot>,
}

impl Prompt {
    fn words(tokens: &[LlamaToken]) -> Self {
        Self { tokens: tokens.to_vec(), shots: Vec::new() }
    }

    fn extra(&self) -> usize {
        self.shots.iter().map(|shot| shot.look.cells.saturating_sub(shot.look.places)).sum()
    }

    fn size(&self) -> usize {
        self.tokens.len() + self.extra()
    }

    fn outside_photos(&self, at: usize) -> usize {
        self.shots.iter().find(|shot| shot.at < at && at < shot.end()).map_or(at, |shot| shot.at)
    }

    fn next_stop(&self, from: usize, until: usize) -> usize {
        self.shots.iter().map(|shot| shot.at).find(|at| *at > from).map_or(until, |at| at.min(until))
    }

    fn shorten(&mut self, over: usize) -> bool {
        let starts = std::iter::once(0).chain(self.shots.iter().map(Shot::end));
        let ends = self.shots.iter().map(|shot| shot.at).chain([self.tokens.len()]);
        let Some((start, end)) = starts.zip(ends).max_by_key(|(start, end)| end - start) else {
            return false;
        };
        let Some(kept) = (end - start).checked_sub(over).filter(|kept| *kept > 0) else {
            return false;
        };
        let cut = start + kept / 3;
        self.tokens.drain(cut..cut + over);
        for shot in self.shots.iter_mut().filter(|shot| shot.at >= end) {
            shot.at -= over;
        }
        true
    }
}

struct CachedRuntime {
    path: PathBuf,
    ctx: Option<LlamaContext<'static>>,
    eyes: Option<Eyes>,
    wide: bool,
    model: *mut LlamaModel,
    place: Place,
    changes: u32,
    n_ctx: u32,
    ctx_limit: u32,
    cached_tokens: Vec<LlamaToken>,
    marks: Vec<Mark>,
    opening: Vec<LlamaToken>,
    saved: usize,
    rewinds: bool,
    window: Option<usize>,
    template: Template,
    thinks: bool,
    pace: Pace,
}

unsafe impl Send for CachedRuntime {}

impl Drop for CachedRuntime {
    fn drop(&mut self) {
        self.eyes = None;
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

pub(super) fn backend() -> Result<&'static LlamaBackend, String> {
    BACKEND
        .get_or_init(|| {
            check_cpu()?;
            graphics::prepare();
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

#[cfg(all(not(target_os = "android"), target_arch = "x86_64"))]
fn check_cpu() -> Result<(), String> {
    let able = is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    if able {
        Ok(())
    } else {
        Err("This computer's processor is too old to run local models.".into())
    }
}

#[cfg(not(any(target_os = "android", target_arch = "x86_64")))]
fn check_cpu() -> Result<(), String> {
    Ok(())
}

fn runtime_slot() -> &'static Mutex<Option<CachedRuntime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

pub fn working() -> bool {
    matches!(runtime_slot().try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

fn rest_later() {
    static USED: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
    if used.replace(now).is_some() {
        return;
    }
    let watch = move || {
        loop {
            let quiet = USED.lock().unwrap_or_else(PoisonError::into_inner).map_or(REST, |at| at.elapsed());
            if quiet < REST {
                std::thread::sleep(REST - quiet);
                continue;
            }
            let Ok(mut guard) = runtime_slot().try_lock() else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            *USED.lock().unwrap_or_else(PoisonError::into_inner) = None;
            *guard = None;
            return;
        }
    };
    if std::thread::Builder::new().name("orryn-rest".into()).spawn(watch).is_err() {
        *used = None;
    }
}

pub fn unload_cached_model(path: Option<&Path>) {
    let mut guard = match runtime_slot().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    super::opening::forget();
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

fn attention_window(model: &LlamaModel) -> Option<usize> {
    let arch = model.meta_val_str("general.architecture").ok()?;
    model
        .meta_val_str(&format!("{arch}.attention.sliding_window"))
        .ok()?
        .parse()
        .ok()
}

fn context_limit(model: &LlamaModel, place: Place) -> u32 {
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
    let spare = crate::device::model_memory()
        .saturating_sub(weights + weights / 10 + RUNTIME_MEMORY)
        .min(place.chat_room(weights).unwrap_or(u64::MAX));
    let fits = u32::try_from(spare / per_token).unwrap_or(u32::MAX) / 256 * 256;
    trained.min(fits.max(START_CTX))
}

#[cfg(target_os = "android")]
use super::cores::{settle, threads};

#[cfg(not(target_os = "android"))]
fn settle() {}

#[cfg(not(target_os = "android"))]
fn threads() -> i32 {
    std::thread::available_parallelism().map_or(4, |n| match n.get() {
        n if cfg!(target_os = "macos") => n.clamp(2, 4),
        n => (n / 2).clamp(n.min(4), 8),
    }) as i32
}

fn open_context(
    model: &'static LlamaModel,
    size: u32,
    wide: bool,
) -> Result<(LlamaContext<'static>, bool), String> {
    let be = backend()?;
    let n_threads = threads();
    let (batch, step) = if wide { (SIGHT, SIGHT) } else { (N_BATCH as u32, N_UBATCH) };
    let base = || {
        LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(size))
            .with_n_batch(batch)
            .with_n_ubatch(step)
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
    let mut opened = open_context(model, roomy, rt.wide);
    if opened.is_err() && needed < roomy {
        opened = open_context(model, needed, rt.wide);
    }
    let grown = opened.is_ok();
    let mut ctx = match opened {
        Ok((ctx, _)) => ctx,
        Err(_) => {
            rt.ctx_limit = old;
            open_context(model, old, rt.wide)?.0
        }
    };
    rt.n_ctx = ctx.n_ctx();
    let restored = state.is_some_and(|state| ctx.state_seq_set(&state, 0).is_ok());
    if !restored && rt.cached_tokens.iter().any(|token| token.0 < 0) {
        ctx.clear_kv_cache();
        rt.cached_tokens.clear();
        rt.marks.clear();
    } else if !restored {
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
                rt.marks.clear();
                rt.ctx = Some(ctx);
                return Err(format!("Prompt decode failed: {e}"));
            }
            pos += chunk.len() as i32;
        }
    }
    rt.ctx = Some(ctx);
    Ok(grown)
}

fn open_eyes(rt: &mut CachedRuntime, path: &Path) -> Result<(), String> {
    if rt.eyes.as_ref().is_some_and(|eyes| eyes.path == path) {
        return Ok(());
    }
    rt.eyes = None;
    let model: &'static LlamaModel = unsafe { &*rt.model };
    if !rt.wide {
        rt.ctx = None;
        rt.cached_tokens.clear();
        rt.marks.clear();
        let wide = open_context(model, rt.n_ctx, true);
        rt.wide = wide.is_ok();
        let (ctx, _) = wide.or_else(|_| open_context(model, rt.n_ctx, false))?;
        rt.n_ctx = ctx.n_ctx();
        rt.ctx = Some(ctx);
        if !rt.wide {
            return Err("There isn't enough free memory to look at photos. Close other apps or choose a smaller model.".into());
        }
    }
    rt.eyes = Some(Eyes::open(path, model, threads(), rt.place)?);
    Ok(())
}

fn without_photos(messages: &[ChatMsg]) -> Vec<ChatMsg> {
    messages
        .iter()
        .map(|message| match message {
            ChatMsg::User { text, photos } if !photos.is_empty() => ChatMsg::user(format!("{text}{BLIND}")),
            other => other.clone(),
        })
        .collect()
}

fn measure(
    rt: &mut CachedRuntime,
    model: &LlamaModel,
    text: &str,
    add_bos: bool,
    photos: &[&Photo],
) -> Result<Prompt, String> {
    let vocab = model.vocab();
    let mut prompt = Prompt::default();
    let mut photos = photos.iter();
    for (index, words) in text.split(eyes::marker()).enumerate() {
        if index > 0 {
            let photo = photos.next().ok_or("A photo went missing from the conversation")?;
            let look = rt.eyes.as_mut().ok_or("The photo part of the model is not open")?.look(photo)?;
            let at = prompt.tokens.len();
            prompt.tokens.resize(at + look.places, look.mark);
            prompt.shots.push(Shot { at, look });
        }
        if index == 0 || !words.is_empty() {
            prompt.tokens.extend(vocab.tokenize(words.as_bytes(), add_bos && index == 0, true));
        }
    }
    Ok(prompt)
}

struct Opened {
    model: Box<LlamaModel>,
    ctx: LlamaContext<'static>,
    ctx_limit: u32,
}

fn open_on(path: &Path, place: Place) -> Result<Opened, String> {
    let _busy = place.busy();
    let model = Box::new(super::load::open(backend()?, path, place)?);
    let lasting: &'static LlamaModel = unsafe { &*std::ptr::from_ref(model.as_ref()) };
    let mut ctx_limit = context_limit(lasting, place);
    let mut size = START_CTX.min(ctx_limit);
    let (ctx, compact) = loop {
        match open_context(lasting, size, false) {
            Ok(opened) => break opened,
            Err(_) if size / 2 >= SMALLEST_CTX => {
                size /= 2;
                ctx_limit = size;
            }
            Err(e) => return Err(e),
        }
    };
    if !compact {
        ctx_limit = (ctx_limit / 2).max(size);
    }
    Ok(Opened { model, ctx, ctx_limit })
}

fn ensure_runtime<'a>(
    guard: &'a mut Option<CachedRuntime>,
    path: &Path,
) -> Result<&'a mut CachedRuntime, String> {
    settle();
    let need_load = match guard.as_ref() {
        Some(rt) => rt.path != path || rt.ctx.is_none() || rt.changes != graphics::changes(),
        None => true,
    };
    if !need_load {
        super::warm::hint(path);
    }
    if need_load {
        *guard = None;
        backend()?;
        let changes = graphics::changes();
        let mut place = Place::choose(path);
        super::warm::read_through(path);
        let opened = open_on(path, place).or_else(|error| {
            if !place.on_card() {
                return Err(error);
            }
            place = Place::Processor;
            open_on(path, place)
        })?;
        let Opened { model, ctx, ctx_limit } = opened;
        let model_ptr = Box::into_raw(model);
        let model_ref: &'static LlamaModel = unsafe { &*model_ptr };

        let raw_tmpl = model_ref
            .chat_template(None)
            .ok()
            .and_then(|t| t.to_string().ok())
            .filter(|s| !s.trim().is_empty());
        let vocab = model_ref.vocab();
        let template = Template::new(
            raw_tmpl.as_deref(),
            special_token_text(model_ref, vocab.bos()),
            special_token_text(model_ref, vocab.eos()),
        );

        *guard = Some(CachedRuntime {
            path: path.to_path_buf(),
            n_ctx: ctx.n_ctx(),
            ctx_limit,
            ctx: Some(ctx),
            eyes: None,
            wide: false,
            model: model_ptr,
            place,
            changes,
            cached_tokens: Vec::new(),
            marks: Vec::new(),
            opening: Vec::new(),
            saved: 0,
            rewinds: !model_ref.is_hybrid() && !model_ref.is_recurrent(),
            window: attention_window(model_ref),
            template,
            thinks: false,
            pace: Pace::new(false),
        });
    }
    guard
        .as_mut()
        .ok_or_else(|| "Model runtime unavailable".to_string())
}

fn sampler(
    model: &LlamaModel,
    seed: u32,
    page: bool,
    steady: bool,
    calls: Option<LlamaSampler>,
) -> LlamaSampler {
    let read = |key: &str, fallback: f32| {
        model
            .meta_val_str(&format!("general.sampling.{key}"))
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(fallback)
    };
    let temp = match read("temp", 0.8) {
        temp if steady => temp.min(STEADY_TEMP),
        temp => temp,
    };
    let mut chain: Vec<LlamaSampler> = calls.into_iter().collect();
    chain.extend([
        LlamaSampler::penalties(
            model.n_vocab(),
            read("penalty_last_n", 64.0) as i32,
            if page || steady {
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
    ]);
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
    wish: Wish,
    eyes: Option<PathBuf>,
}

impl LlamaEngine {
    pub fn load(path: &Path, name: &str, wish: Wish, eyes: Option<PathBuf>) -> Result<Self, String> {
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
            wish,
            eyes,
        })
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
        let template = &rt.template;
        let whole = |prompt: String| {
            let add_bos = !template.starts_with_bos(&prompt);
            (prompt, add_bos)
        };
        if template.profile.tools || !used {
            if let Some(prompt) = template.render(messages, tools, &system_text, think) {
                return whole(prompt);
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
            if let Some(prompt) = template.render(messages, &[], &system_text, think) {
                return whole(prompt);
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
                ChatMsg::User { text, photos } => {
                    if let Ok(lm) = LlamaChatMessage::new("user".into(), eyes::placed(text, photos)) {
                        msgs.push(lm);
                    }
                }
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                    ..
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
                ChatMsg::User { text, photos } => {
                    out.push_str("<|im_start|>user\n");
                    out.push_str(&eyes::placed(text, photos));
                    out.push_str("<|im_end|>\n");
                }
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                    ..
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
            ChatMsg::User { .. } => plain.push(message.clone()),
            ChatMsg::Assistant {
                thought,
                content,
                tool_calls,
            } => {
                let mut body = content.clone();
                for call in tool_calls {
                    let payload = json!({"name": call.name, "arguments": call.arguments});
                    body.push_str(&format!("\n<tool_call>\n{payload}\n</tool_call>"));
                }
                plain.push(ChatMsg::Assistant {
                    thought: thought.clone(),
                    content: body.trim().to_string(),
                    tool_calls: Vec::new(),
                });
            }
            ChatMsg::Tool { content, .. } => {
                let wrapped = format!("<tool_response>\n{content}\n</tool_response>");
                match plain.last_mut() {
                    Some(ChatMsg::User { text, .. }) if results => {
                        text.push('\n');
                        text.push_str(&wrapped);
                    }
                    _ => plain.push(ChatMsg::user(wrapped)),
                }
            }
        }
        results = matches!(message, ChatMsg::Tool { .. });
    }
    plain
}

fn mark(rt: &mut CachedRuntime) {
    let at = rt.cached_tokens.len();
    if rt.rewinds || at == 0 || rt.marks.iter().any(|mark| mark.at == at) {
        return;
    }
    let Some(ctx) = rt.ctx.as_ref() else {
        return;
    };
    if let Ok(state) = ctx.state_seq_get(0, LlamaStateSeqFlags::PARTIAL_ONLY) {
        if rt.marks.len() >= MARKS {
            rt.marks.remove(1);
        }
        rt.marks.push(Mark { at, state });
    }
}

fn remembers(oldest: i32, at: usize, window: Option<usize>) -> bool {
    let needed = window.map_or(0, |window| (at + 1).saturating_sub(window));
    usize::try_from(oldest).is_ok_and(|oldest| oldest <= needed)
}

fn shared_start(rt: &CachedRuntime, prompt: &Prompt) -> usize {
    let tokens = &prompt.tokens;
    let same = rt
        .cached_tokens
        .iter()
        .zip(&tokens[..tokens.len().saturating_sub(1)])
        .take_while(|(old, new)| old == new)
        .count();
    prompt.outside_photos(same)
}

fn rewind(rt: &mut CachedRuntime, shared: usize) -> Result<usize, String> {
    let ctx = rt.ctx.as_mut().ok_or("Inference context missing")?;
    if shared == rt.cached_tokens.len() {
        return Ok(shared);
    }
    let whole = remembers(ctx.kv_cache_seq_pos_min(0), shared, rt.window);
    let cut = |ctx: &mut LlamaContext, at: usize| {
        matches!(
            ctx.clear_kv_cache_seq(Some(0), Some(at as u32), None),
            Ok(true)
        )
    };
    let mut kept = 0;
    if shared > 0 {
        if whole && cut(ctx, shared) {
            kept = shared;
        } else {
            rt.rewinds = false;
            rt.marks.retain(|mark| mark.at <= shared);
            if let Some(mark) = rt.marks.last()
                && ctx.state_seq_set(&mark.state, 0).is_ok()
                && cut(ctx, mark.at)
            {
                kept = mark.at;
            }
        }
    }
    if kept == 0 {
        ctx.clear_kv_cache();
        rt.marks.clear();
    }
    rt.cached_tokens.truncate(kept);
    Ok(kept)
}

fn reset(rt: &mut CachedRuntime) {
    if let Some(ctx) = rt.ctx.as_mut() {
        ctx.clear_kv_cache();
    }
    rt.cached_tokens.clear();
    rt.marks.clear();
}

pub struct Aside {
    path: PathBuf,
    tokens: Vec<LlamaToken>,
    marks: Vec<Mark>,
    opening: Vec<LlamaToken>,
    saved: usize,
    rewinds: bool,
    thinks: bool,
    state: SeqState,
}

pub fn set_aside() -> Option<Aside> {
    let mut guard = runtime_slot().lock().ok()?;
    let rt = guard.as_mut().filter(|rt| !rt.cached_tokens.is_empty())?;
    let ctx = rt.ctx.as_ref()?;
    let size = ctx.state_seq_get_size_ext(0, LlamaStateSeqFlags::empty()) as u64;
    let weights = unsafe { &*rt.model }.size();
    let held = weights + weights / 10 + RUNTIME_MEMORY + size;
    if held + size > crate::device::model_memory() {
        return None;
    }
    let state = ctx.state_seq_get(0, LlamaStateSeqFlags::empty()).ok()?;
    let aside = Aside {
        path: rt.path.clone(),
        tokens: std::mem::take(&mut rt.cached_tokens),
        marks: std::mem::take(&mut rt.marks),
        opening: std::mem::take(&mut rt.opening),
        saved: std::mem::take(&mut rt.saved),
        rewinds: rt.rewinds,
        thinks: rt.thinks,
        state,
    };
    reset(rt);
    Some(aside)
}

impl Aside {
    pub fn back(self, reload: bool) {
        let Ok(mut guard) = runtime_slot().lock() else {
            return;
        };
        if !reload && guard.as_ref().is_none_or(|rt| rt.path != self.path) {
            return;
        }
        let Ok(rt) = ensure_runtime(&mut guard, &self.path) else {
            return;
        };
        reset(rt);
        rt.opening = self.opening;
        rt.saved = self.saved;
        let needed = (self.tokens.len() + REPLY_RESERVE) as u32;
        let restored = grow(rt, needed).is_ok()
            && rt.ctx.as_mut().is_some_and(|ctx| ctx.state_seq_set(&self.state, 0).is_ok());
        if restored {
            rt.cached_tokens = self.tokens;
            rt.marks = self.marks;
            rt.rewinds &= self.rewinds;
            rt.thinks = self.thinks;
        } else {
            reset(rt);
        }
        super::note_context(rt.cached_tokens.len() as u32, rt.ctx_limit);
    }
}

fn learn_opening(rt: &mut CachedRuntime, prompt: &Prompt, shared: usize) -> usize {
    let tokens = &prompt.tokens;
    if rt.opening.is_empty() || !tokens.starts_with(&rt.opening) {
        if shared < OPENING {
            return 0;
        }
        if !tokens.starts_with(&rt.opening[..rt.saved]) {
            rt.saved = 0;
        }
        rt.opening = tokens[..shared].to_vec();
        rt.saved = rt.saved.min(shared);
    }
    rt.opening.len().min(tokens.len() - 1)
}

fn recall_opening(rt: &mut CachedRuntime) -> bool {
    if rt.saved == 0 {
        return false;
    }
    reset(rt);
    let saved = &rt.opening[..rt.saved];
    let restored = rt
        .ctx
        .as_mut()
        .is_some_and(|ctx| super::opening::restore(ctx, &rt.path, saved));
    if restored {
        rt.cached_tokens = saved.to_vec();
    }
    restored
}

fn read_in(
    rt: &mut CachedRuntime,
    prompt: &Prompt,
    until: usize,
    batch: &mut LlamaBatch,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    read_steps(rt, prompt, until, batch, cancel, N_BATCH, &|| false)
}

fn read_photo(rt: &mut CachedRuntime, shot: &Shot) -> Result<(), String> {
    let ctx = rt.ctx.as_mut().ok_or("Inference context missing")?;
    let eyes = rt.eyes.as_mut().ok_or("The photo part of the model is not open")?;
    if let Err(problem) = eyes.read(&shot.look, ctx, shot.at) {
        reset(rt);
        return Err(problem);
    }
    rt.cached_tokens.resize(shot.end(), shot.look.mark);
    Ok(())
}

fn read_steps(
    rt: &mut CachedRuntime,
    prompt: &Prompt,
    until: usize,
    batch: &mut LlamaBatch,
    cancel: &AtomicBool,
    step: usize,
    yield_now: &dyn Fn() -> bool,
) -> Result<bool, String> {
    while rt.cached_tokens.len() < until {
        if cancel.load(Ordering::Relaxed) || yield_now() {
            return Ok(false);
        }
        let from = rt.cached_tokens.len();
        if let Some(shot) = prompt.shots.iter().find(|shot| shot.at == from) {
            read_photo(rt, shot)?;
            rt.pace.beat();
            continue;
        }
        let to = prompt.next_stop(from, until).min(from + step);
        batch.clear();
        for (at, &token) in prompt.tokens.iter().enumerate().take(to).skip(from) {
            batch
                .add(token, at as i32, &[0], at + 1 == until)
                .map_err(|e| format!("Batch add failed: {e}"))?;
        }
        rt.ctx
            .as_mut()
            .ok_or("Inference context missing")?
            .decode(batch)
            .map_err(|e| format!("Prompt decode failed: {e}"))?;
        rt.cached_tokens.extend_from_slice(&prompt.tokens[from..to]);
        rt.pace.beat();
    }
    Ok(true)
}

fn feed(
    rt: &mut CachedRuntime,
    prompt: &Prompt,
    batch: &mut LlamaBatch,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let shared = shared_start(rt, prompt);
    let mut kept = rewind(rt, shared)?;
    let open = learn_opening(rt, prompt, shared);
    if open > 0 && kept < rt.saved && recall_opening(rt) {
        kept = rt.saved;
    }
    let whole = prompt.tokens.len();
    let pause = prompt.outside_photos(whole.saturating_sub(MARK_GAP));
    let mut run = |rt: &mut CachedRuntime| {
        for stop in [open, pause] {
            if !rt.rewinds && stop > rt.cached_tokens.len() {
                if !read_in(rt, prompt, stop, batch, cancel)? {
                    return Ok(false);
                }
                mark(rt);
            }
        }
        read_in(rt, prompt, whole, batch, cancel)
    };
    match run(rt) {
        Err(_) if kept > 0 => {
            reset(rt);
            run(rt)
        }
        done => done,
    }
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

    fn sees(&self) -> bool {
        self.eyes.is_some()
    }

    fn warm(&self, tools: &[Value], context: &str, common: &str) {
        if super::asked() {
            return;
        }
        let Ok(mut guard) = runtime_slot().lock() else {
            return;
        };
        if super::asked() {
            return;
        }
        let Ok(rt) = ensure_runtime(&mut guard, &self.path) else {
            return;
        };
        rest_later();
        let model: &LlamaModel = unsafe { &*rt.model };
        let talking = !rt.cached_tokens.is_empty() && rt.template.profile.switch_moves_start;
        let think = self.wish.think.is_some() || talking && rt.thinks;
        let [one, two, open] =
            [("a", context), ("1", context), ("1", common)].map(|(text, context)| {
                let messages = [ChatMsg::user(text)];
                let (prompt, add_bos) =
                    Self::render_prompt(rt, model, &messages, tools, context, think);
                model.vocab().tokenize(prompt.as_bytes(), add_bos, true)
            });
        let same = |other: &[LlamaToken]| one.iter().zip(other).take_while(|(a, b)| a == b).count();
        let shared = same(&two);
        let open = same(&open).min(shared);
        let known = same(&rt.cached_tokens).min(shared);
        if shared == 0 || known == shared {
            return;
        }
        let Ok(kept) = rewind(rt, known) else {
            return;
        };
        if grow(rt, (shared + REPLY_RESERVE) as u32).is_err() {
            return;
        }
        rt.opening = one[..shared].to_vec();
        rt.saved = if super::opening::SAVED { open } else { 0 };
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        let go = AtomicBool::new(false);
        let step = |rt: &mut CachedRuntime, tokens: &[LlamaToken], batch: &mut LlamaBatch| {
            read_steps(rt, &Prompt::words(tokens), tokens.len(), batch, &go, WARM_STEP, &super::asked)
        };
        if kept < rt.saved && !recall_opening(rt) {
            let open = &one[..open];
            match step(rt, open, &mut batch) {
                Ok(true) => {
                    if let Some(ctx) = rt.ctx.as_ref() {
                        super::opening::save(ctx, &self.path, open);
                    }
                }
                Ok(false) => return,
                Err(_) => {
                    reset(rt);
                    return;
                }
            }
        }
        match step(rt, &one[..shared], &mut batch) {
            Ok(true) => mark(rt),
            Ok(false) => {}
            Err(_) => reset(rt),
        }
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        let slot = runtime_slot();
        let mut guard = slot.lock().unwrap_or_else(|broken| {
            let mut guard = broken.into_inner();
            *guard = None;
            slot.clear_poison();
            guard
        });
        let rt = ensure_runtime(&mut guard, &self.path)?;
        let _busy = rt.place.busy();
        let model: &LlamaModel = unsafe { &*rt.model };

        let mut unseen = Vec::new();
        let messages = match self.eyes.as_deref() {
            _ if messages.iter().all(|message| message.photos().is_empty()) => {
                rt.eyes = None;
                messages
            }
            Some(path) => {
                open_eyes(rt, path)?;
                messages
            }
            None => {
                unseen.extend(without_photos(messages));
                &unseen[..]
            }
        };
        let (messages, opening) = match messages.split_last() {
            Some((
                ChatMsg::Assistant {
                    content,
                    tool_calls,
                    ..
                },
                earlier,
            )) if tool_calls.is_empty() => (earlier, content.as_str()),
            _ => (messages, ""),
        };
        let vocab = model.vocab();
        let Wish { shape, think, page, steady, settled, gentle } = self.wish;
        let hushed = (shape == Shape::Words && !tools.is_empty())
            .then(|| {
                let calls = rt.template.profile.calls.clone().unwrap_or_else(Calls::plain);
                <[LlamaToken; 1]>::try_from(vocab.tokenize(calls.open.as_bytes(), false, true)).ok()
            })
            .flatten();
        let tools = if shape == Shape::Words && hushed.is_none() { &[] } else { tools };
        let kept = settled && rt.thinks && rt.template.profile.switch_moves_start;
        let brief = if shape == Shape::Verdict { 1 } else { SETTLED_THOUGHT };
        let budget = think.unwrap_or(brief);
        let think = think.is_some() || kept;
        rt.thinks = think;
        rt.pace = Pace::new(gentle);
        let reserve = REPLY_RESERVE.min(rt.ctx_limit as usize / 4);
        let mut first = 0;
        let (prompt, thought_opened) = loop {
            let (mut text, add_bos) = Self::render_prompt(
                rt,
                model,
                &messages[first..],
                tools,
                memory_context,
                think,
            );
            let opened = rt.template.begin_reply(&mut text, think);
            match opening.strip_prefix("<think>") {
                Some(rest) if opened => text.push_str(rest.trim_start_matches('\n')),
                _ => text.push_str(opening),
            }
            let photos: Vec<&Photo> = messages[first..].iter().flat_map(ChatMsg::photos).collect();
            let mut prompt = measure(rt, model, &text, add_bos, &photos)?;
            let needed = (prompt.size() + reserve) as u32;
            if needed.min(rt.ctx_limit) > rt.n_ctx {
                rewind(rt, shared_start(rt, &prompt))?;
                grow(rt, needed)?;
            }
            let max_prompt = (rt.n_ctx as usize).saturating_sub(reserve);
            let over = prompt.size().saturating_sub(max_prompt);
            if over == 0 {
                break (prompt, opened);
            }
            let later = messages
                .iter()
                .enumerate()
                .skip(first + 1)
                .find(|(_, m)| matches!(m, ChatMsg::User { .. }));
            match later {
                Some((index, _)) => first = index,
                None if prompt.shorten(over) => break (prompt, opened),
                None => {
                    return Err("The photos are too large for this model's memory on this device. Attach fewer photos.".into());
                }
            }
        };
        if prompt.tokens.is_empty() {
            return Err("Prompt tokenized to 0 tokens".into());
        }
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        if !feed(rt, &prompt, &mut batch, cancel)? {
            return Ok(GenerationStats {
                model_name: self.label.clone(),
                tokens: 0,
                tok_per_sec: 0.0,
                truncated: false,
                looped: false,
            });
        }
        let mut pos = prompt.tokens.len() as i32;
        let extra = prompt.extra() as u32;

        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(42);

        let profile = &rt.template.profile;
        let calls = profile.calls.as_ref().filter(|_| profile.tools && !tools.is_empty() && !page);
        let grammar = match shape {
            Shape::Verdict => LlamaSampler::grammar(model, super::grammar::VERDICT, "root").ok(),
            Shape::Call => {
                let own = calls.cloned().unwrap_or_else(Calls::plain);
                super::grammar::tool_calls(&own, tools)
                    .and_then(|text| LlamaSampler::grammar(model, &text, "root").ok())
            }
            Shape::Words => hushed.map(|[open]| {
                let never = LlamaLogitBias::new(open, f32::NEG_INFINITY);
                LlamaSampler::logit_bias(model.n_vocab(), &[never])
            }),
            Shape::Free => calls.and_then(|calls| {
                let &[open] = &vocab.tokenize(calls.open.as_bytes(), false, true)[..] else {
                    return None;
                };
                let text = super::grammar::tool_calls(calls, tools)?;
                LlamaSampler::grammar_lazy_patterns(model, &text, "root", &[], &[open]).ok()
            }),
        };
        let mut musing = sampler(model, seed, page, steady, None);
        let mut answering = sampler(model, seed, page, steady, grammar);
        let marks = profile.thoughts.clone();
        let leave: VecDeque<LlamaToken> =
            vocab.tokenize(marks.leave.as_bytes(), false, true).into();
        let shown: Vec<String> = [&marks.open, &marks.leave]
            .into_iter()
            .chain(profile.calls.iter().flat_map(|c| [&c.open, &c.close, &c.between, &c.quote]))
            .cloned()
            .collect();

        let mut generated = 0usize;
        let mut pending_bytes: Vec<u8> = Vec::new();
        let mut emitted_any = false;
        let mut finished = false;
        let mut wanted = true;
        let strays = [&marks.open, &marks.close]
            .into_iter()
            .flat_map(|mark| vocab.tokenize(mark.as_bytes(), false, true))
            .filter(|token| vocab.token_to_piece(*token, false, None).is_empty())
            .map(|token| special_token_text(model, token))
            .collect();
        let mut follow = Follow::new(&marks, strays);
        if thought_opened && !opening.contains("</think>") {
            let mark = follow.begin_thinking();
            if opening.is_empty() {
                on_chunk(mark);
            }
            emitted_any = true;
        }
        let mut thought = 0usize;
        let mut thought_log = String::new();
        let mut stuck = false;
        let mut answer = String::new();
        let mut looped = false;
        let mut closing: VecDeque<LlamaToken> = VecDeque::new();
        let started = Instant::now();

        loop {
            super::note_context(pos as u32 + extra, rt.ctx_limit);
            if cancel.load(Ordering::Relaxed) {
                finished = true;
                break;
            }
            let last_idx = batch.n_tokens() - 1;
            let ctx = rt.ctx.as_mut().ok_or("Inference context missing")?;
            let token = match closing.pop_front() {
                Some(token) => token,
                None if follow.thinking() => musing.sample(ctx, last_idx),
                None => answering.sample(ctx, last_idx),
            };

            if vocab.is_eog(token) {
                finished = true;
                break;
            }

            let mut piece = vocab.token_to_piece(token, false, None);
            if piece.is_empty() {
                let marker = vocab.token_to_piece(token, true, None);
                let calling = CALL_TOKENS.iter().filter(|_| !tools.is_empty());
                let known = std::str::from_utf8(&marker).is_ok_and(|marker| {
                    !marker.is_empty() && shown.iter().any(|mark| mark.contains(marker))
                });
                if known || calling.into_iter().any(|m| m.as_bytes() == &marker[..]) {
                    piece = marker;
                }
            }
            if follow.thinking() {
                thought += 1;
                thought_log.push_str(&String::from_utf8_lossy(&piece));
                if thought_log.len() > 6000 {
                    let cut = (thought_log.len() - 4000..thought_log.len())
                        .find(|at| thought_log.is_char_boundary(*at))
                        .unwrap_or(0);
                    thought_log.drain(..cut);
                }
                let spent = budget > 0 && thought == budget;
                if spent || !stuck && thought % 32 == 0 && loops::wandering(&thought_log) {
                    stuck = true;
                    closing = leave.clone();
                }
            }
            pending_bytes.extend_from_slice(&piece);

            let whole = match std::str::from_utf8(&pending_bytes) {
                Ok(text) => text.len(),
                Err(err) => err.valid_up_to(),
            };
            let ready: Vec<u8> = pending_bytes.drain(..whole).collect();
            let text = follow.push(&String::from_utf8_lossy(&ready));
            let text = if emitted_any { &text[..] } else { text.trim_start() };
            if !text.is_empty() {
                emitted_any = true;
                wanted &= on_chunk(text);
            }
            if !follow.thinking() {
                answer.push_str(text);
                looped = generated % 32 == 0 && loops::stuck(&answer, page);
            }

            generated += 1;
            if !wanted || looped {
                finished = true;
                break;
            }
            let used = pos as u32 + extra;
            if used >= rt.n_ctx && (!grow(rt, used + 1)? || rt.cached_tokens.is_empty()) {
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
            rt.pace.beat();
            pos += 1;
        }

        let mut tail = follow.push(&String::from_utf8_lossy(&pending_bytes));
        tail.push_str(&follow.finish());
        if !tail.is_empty() {
            on_chunk(&tail);
        }

        rest_later();
        let elapsed = started.elapsed().as_secs_f32().max(0.01);
        Ok(GenerationStats {
            model_name: self.label.clone(),
            tokens: generated,
            tok_per_sec: generated as f32 / elapsed,
            truncated: !finished,
            looped,
        })
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    const FAR: f32 = 6.0;

    fn next(rt: &mut CachedRuntime, tokens: &[LlamaToken]) -> Vec<f32> {
        let mut batch = LlamaBatch::new(N_BATCH, 1);
        assert!(feed(rt, &Prompt::words(tokens), &mut batch, &AtomicBool::new(false)).unwrap());
        let last = batch.n_tokens() - 1;
        rt.ctx.as_ref().unwrap().get_logits_ith(last).to_vec()
    }

    fn best(scores: &[f32]) -> usize {
        (0..scores.len()).max_by(|a, b| scores[*a].total_cmp(&scores[*b])).unwrap()
    }

    #[test]
    fn a_memory_with_a_missing_start_is_never_read_as_whole() {
        assert!(remembers(0, 900, None));
        assert!(!remembers(5, 900, None));
        assert!(!remembers(-1, 900, None));
        assert!(remembers(0, 900, Some(512)));
        assert!(remembers(389, 900, Some(512)));
        assert!(!remembers(390, 900, Some(512)));
        assert!(!remembers(400, 40, Some(512)));
    }

    #[test]
    #[ignore = "needs ORRYN_MODEL, the path of a model file"]
    fn the_opening_is_kept_after_a_different_question() {
        let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
        let mut slot = None;
        let rt = ensure_runtime(&mut slot, &path).unwrap();
        let model: &LlamaModel = unsafe { &*rt.model };
        let words = |system: &str, ask: &str| {
            let messages = [ChatMsg::user(ask)];
            let (prompt, bos) = LlamaEngine::render_prompt(rt, model, &messages, &[], system, false);
            model.vocab().tokenize(prompt.as_bytes(), bos, true)
        };
        let long = "Answer the person in plain words and keep every reply short and kind. ".repeat(40);
        let [one, two, three] = ["Hi there", "What is a photo?", "Tell me a joke"].map(|ask| words(&long, ask));
        let other = words("You are a translator.", "Good morning");
        next(rt, &one);
        next(rt, &two);
        let open = rt.opening.len();
        assert!(open > OPENING && three.starts_with(&rt.opening));
        next(rt, &other);
        next(rt, &one);
        assert_eq!(rt.opening.len(), open);
        let shared = shared_start(rt, &Prompt::words(&three));
        assert_eq!(rewind(rt, shared).unwrap(), open);
    }

    #[test]
    #[ignore = "needs ORRYN_MODEL, the path of a model file"]
    fn a_restored_conversation_reads_like_a_fresh_one() {
        let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
        let mut slot = None;
        let rt = ensure_runtime(&mut slot, &path).unwrap();
        let model: &LlamaModel = unsafe { &*rt.model };
        let words = |system: &str, ask: &str| {
            let messages = [ChatMsg::user(ask)];
            let (prompt, bos) = LlamaEngine::render_prompt(rt, model, &messages, &[], system, false);
            model.vocab().tokenize(prompt.as_bytes(), bos, true)
        };
        let long = "Answer the person in plain words and keep every reply short and kind. ".repeat(120);
        let first = words(&long, "Hi, how are you?");
        let second = words("You are a helpful assistant.", "Good, tell me what you can do for me!");
        let third = words(&long, "What are photo sizes?");
        let say = |rt: &mut CachedRuntime, tokens: &[LlamaToken]| {
            let mut tokens = tokens.to_vec();
            let from = tokens.len();
            let scores = next(rt, &tokens);
            tokens.push(LlamaToken(best(&scores) as i32));
            while tokens.len() < from + 40 && !model.vocab().is_eog(tokens[tokens.len() - 1]) {
                let token = best(&next(rt, &tokens));
                tokens.push(LlamaToken(token as i32));
            }
            let text: String = tokens[from..].iter().map(|t| special_token_text(model, *t)).collect();
            (scores, text)
        };
        for restore in [false, true] {
            for tokens in [&second, &third] {
                reset(rt);
                let (fresh, wanted) = say(rt, tokens);
                reset(rt);
                next(rt, &first);
                if restore {
                    let ctx = rt.ctx.as_mut().unwrap();
                    let state = ctx.state_seq_get(0, LlamaStateSeqFlags::empty()).unwrap();
                    ctx.clear_kv_cache();
                    ctx.state_seq_set(&state, 0).unwrap();
                }
                let (kept, got) = say(rt, tokens);
                let far = kept.iter().zip(&fresh).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(far < FAR, "restored {restore}, off by {far}\nfresh {wanted:?}\nkept {got:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs ORRYN_MODEL, the path of a model file"]
    fn a_conversation_set_aside_for_a_helper_comes_back_as_it_was() {
        let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
        let long = "Answer the person in plain words and keep every reply short and kind. ".repeat(60);
        let read = |system: &str, ask: &str| {
            let mut guard = runtime_slot().lock().unwrap();
            let rt = ensure_runtime(&mut guard, &path).unwrap();
            let model: &LlamaModel = unsafe { &*rt.model };
            let (prompt, bos) = LlamaEngine::render_prompt(rt, model, &[ChatMsg::user(ask)], &[], system, false);
            let tokens = model.vocab().tokenize(prompt.as_bytes(), bos, true);
            (next(rt, &tokens), tokens)
        };
        let ask = "What are photo sizes, and which one should I print for a small frame?";
        for unloaded in [false, true] {
            let (fresh, chat) = read(&long, ask);
            let aside = set_aside().expect("room for the conversation");
            assert!(runtime_slot().lock().unwrap().as_ref().unwrap().cached_tokens.is_empty());
            read("You take notes.", "Write down the time of the meeting: it is at nine.");
            if unloaded {
                *runtime_slot().lock().unwrap() = None;
            }
            let started = Instant::now();
            aside.back(true);
            eprintln!("back in {:.2}s, unloaded {unloaded}", started.elapsed().as_secs_f32());
            let mut guard = runtime_slot().lock().unwrap();
            let rt = guard.as_mut().unwrap();
            assert_eq!(rt.cached_tokens, chat);
            let model: &LlamaModel = unsafe { &*rt.model };
            let mut longer = chat.clone();
            longer.push(LlamaToken(best(&fresh) as i32));
            longer.extend(model.vocab().tokenize(b" and then", false, true));
            assert_eq!(shared_start(rt, &Prompt::words(&longer)), chat.len());
            let kept = next(rt, &longer);
            reset(rt);
            let wanted = next(rt, &longer);
            let far = kept.iter().zip(&wanted).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(far < FAR && best(&kept) == best(&wanted), "unloaded {unloaded}, off by {far}");
            *guard = None;
        }
    }

    #[test]
    #[ignore = "needs a PC with a graphics card and ORRYN_MODEL, the path of a model file"]
    fn the_graphics_card_answers_like_the_processor() {
        let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
        let mut slot = None;
        let mut answer = |on: bool| {
            graphics::allow(on);
            let rt = ensure_runtime(&mut slot, &path).unwrap();
            let model: &LlamaModel = unsafe { &*rt.model };
            let words = model.vocab().tokenize(b"Once upon a time, there was a little", true, true);
            (rt.place, best(&next(rt, &words)))
        };
        let (card, first) = answer(true);
        let (processor, second) = answer(false);
        let (again, third) = answer(true);
        assert!(card.on_card() && again.on_card(), "{card:?} {:?}", graphics::card());
        assert_eq!(processor, Place::Processor);
        assert_eq!((first, first), (second, third));
    }

    fn sample(path: &str) -> Photo {
        let bytes = crate::photo::prepare(&std::fs::read(path).unwrap()).unwrap();
        Photo { id: path.into(), bytes }
    }

    #[test]
    fn a_long_message_is_cut_between_photos_and_never_through_one() {
        let words = |count: i32| (1..=count).map(LlamaToken).collect::<Vec<_>>();
        let mut plain = Prompt::words(&words(90));
        assert!(plain.shorten(30));
        assert_eq!(plain.tokens.len(), 60);
        assert_eq!((plain.tokens[19], plain.tokens[20]), (LlamaToken(20), LlamaToken(51)));
        assert!(!plain.shorten(60));
        assert_eq!(plain.next_stop(10, 40), 40);
        assert_eq!(plain.outside_photos(12), 12);
    }

    #[test]
    #[ignore = "needs ORRYN_MODEL, ORRYN_EYES and ORRYN_PHOTOS, two pictures split by a colon"]
    fn a_photo_kept_in_memory_reads_like_a_fresh_one() {
        let path = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
        let shown = path("ORRYN_PHOTOS");
        let (one, two) = shown.split_once(':').expect("two pictures");
        let photos = [sample(one), sample(two)];
        let (model, eyes) = (PathBuf::from(path("ORRYN_MODEL")), PathBuf::from(path("ORRYN_EYES")));
        let engine = LlamaEngine::load(&model, "Test", Wish::default(), Some(eyes)).unwrap();
        let ask = |messages: &[ChatMsg]| {
            let (mut said, started) = (String::new(), Instant::now());
            let go = AtomicBool::new(false);
            engine
                .generate_stream(messages, &[], "Answer in one short sentence.", &go, &mut |piece| {
                    said.push_str(piece);
                    said.len() < 400
                })
                .unwrap();
            println!("{:>5.1}s  {}", started.elapsed().as_secs_f32(), said.trim().replace('\n', " "));
            said
        };
        let show = |text: &str, photos: &[Photo]| ChatMsg::User { text: text.into(), photos: photos.to_vec() };
        let told = |text: &str| ChatMsg::Assistant { thought: String::new(), content: text.into(), tool_calls: Vec::new() };
        let first = show("What is in this photo? Name the main things and any words in it.", &photos[..1]);
        let answer = ask(&[first.clone()]);
        assert!(!answer.trim().is_empty());
        let mut talk = vec![first, told(answer.trim()), ChatMsg::user("Which colours do you see in it?")];
        let kept = ask(&talk);
        assert!(!kept.trim().is_empty());
        talk.extend([told(kept.trim()), show("Now this one. What is different?", &photos[1..])]);
        assert!(!ask(&talk).trim().is_empty());
        assert!(!ask(&[ChatMsg::user("Say hello.")]).trim().is_empty());
        let mut guard = runtime_slot().lock().unwrap();
        let rt = guard.as_mut().unwrap();
        assert!(rt.eyes.is_none(), "the photo part should close once no photo is left");
        open_eyes(rt, engine.eyes.as_deref().unwrap()).unwrap();
        let llama: &LlamaModel = unsafe { &*rt.model };
        let build = |rt: &mut CachedRuntime, messages: &[ChatMsg]| {
            let (text, bos) = LlamaEngine::render_prompt(rt, llama, messages, &[], "Be brief.", false);
            let all: Vec<&Photo> = messages.iter().flat_map(ChatMsg::photos).collect();
            let prompt = measure(rt, llama, &text, bos, &all).unwrap();
            grow(rt, (prompt.size() + 64) as u32).unwrap();
            prompt
        };
        let scores = |rt: &mut CachedRuntime, prompt: &Prompt| {
            let mut batch = LlamaBatch::new(N_BATCH, 1);
            assert!(feed(rt, prompt, &mut batch, &AtomicBool::new(false)).unwrap());
            assert_eq!(rt.cached_tokens, prompt.tokens);
            rt.ctx.as_ref().unwrap().get_logits_ith(batch.n_tokens() - 1).to_vec()
        };
        let early = build(rt, &talk[..1]);
        let late = build(rt, &talk[..3]);
        reset(rt);
        let fresh = scores(rt, &late);
        reset(rt);
        scores(rt, &early);
        let reused = shared_start(rt, &late);
        assert!(reused >= late.shots[0].end(), "the photo was read twice");
        let again = scores(rt, &late);
        let far = again.iter().zip(&fresh).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        println!("reused {reused} of {}, off by {far:.2}, photo {} places {} cells", late.tokens.len(), late.shots[0].look.places, late.shots[0].look.cells);
        assert!(far < FAR, "off by {far}");
        assert_eq!(best(&again), best(&fresh));
    }
}
