#[cfg(all(feature = "llm", target_os = "android"))]
mod cores;
mod echo;
#[cfg(feature = "llm")]
mod eyes;
#[cfg(feature = "llm")]
mod grammar;
#[cfg(feature = "llm")]
pub mod graphics;
#[cfg(not(feature = "llm"))]
pub mod graphics {
    pub fn allow(_: bool) {}
    pub fn settled() {}
    pub fn stopped_working() -> bool {
        false
    }
    pub fn needs_restart() -> bool {
        false
    }
    pub fn card() -> Option<String> {
        None
    }
}
#[cfg(test)]
pub mod scripted;

#[cfg(feature = "llm")]
mod llama;
#[cfg(feature = "llm")]
mod load;
pub mod loops;
#[cfg(feature = "llm")]
mod opening;
#[cfg(feature = "llm")]
pub mod sense;
#[cfg(not(feature = "llm"))]
pub mod sense {
    pub struct Sense;

    impl Sense {
        pub fn read(&mut self, _: &[String]) -> Result<Vec<Vec<f32>>, String> {
            Err("This build has no engine".into())
        }
    }

    pub fn with<R>(_: &std::path::Path, _: impl FnOnce(&mut Sense) -> R) -> Result<R, String> {
        Err("This build has no engine".into())
    }
}
#[cfg(feature = "llm")]
mod template;
#[cfg(feature = "llm")]
mod thoughts;
mod warm;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "llm")]
use crate::models::local_path;
use crate::cloud::{CloudEngine, Local};
use crate::link::guest::Borrowed;
use crate::link::loan::Loan;
use crate::models::{ModelId, ModelInfo};
use crate::state::SharedState;

pub use echo::EchoEngine;
#[cfg(feature = "llm")]
pub use llama::{Aside, set_aside};

#[cfg(not(feature = "llm"))]
pub struct Aside;

#[cfg(not(feature = "llm"))]
impl Aside {
    pub fn back(self, _: bool) {}
}

#[cfg(not(feature = "llm"))]
pub fn set_aside() -> Option<Aside> {
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRecord {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Photo {
    pub id: String,
    #[serde(with = "packed")]
    pub bytes: Arc<[u8]>,
}

mod packed {
    use std::sync::Arc;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &Arc<[u8]>, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Arc<[u8]>, D::Error> {
        let text = std::borrow::Cow::<str>::deserialize(from)?;
        STANDARD.decode(text.as_bytes()).map(Into::into).map_err(D::Error::custom)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChatMsg {
    User {
        text: String,
        photos: Vec<Photo>,
    },
    Assistant {
        thought: String,
        content: String,
        tool_calls: Vec<ToolCallRecord>,
    },
    Tool {
        call_id: String,
        name: String,
        content: String,
    },
}

impl ChatMsg {
    pub fn user(text: impl Into<String>) -> Self {
        Self::User { text: text.into(), photos: Vec::new() }
    }

    pub fn photos(&self) -> &[Photo] {
        match self {
            Self::User { photos, .. } => photos,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GenerationStats {
    pub model_name: String,
    pub tokens: usize,
    pub tok_per_sec: f32,
    pub truncated: bool,
    pub looped: bool,
    pub notice: Option<String>,
}

static ASKING: AtomicU32 = AtomicU32::new(0);

pub struct Demand(&'static AtomicU32);

impl Demand {
    pub fn new() -> Self {
        Self::on(&ASKING)
    }

    fn on(count: &'static AtomicU32) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Demand {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn asked() -> bool {
    ASKING.load(Ordering::SeqCst) > 0
}

pub fn budget() -> Option<usize> {
    #[cfg(all(feature = "llm", target_os = "android"))]
    return Some(cores::threads() as usize);
    #[cfg(not(all(feature = "llm", target_os = "android")))]
    None
}

static CONTEXT_USED: AtomicU32 = AtomicU32::new(0);
static CONTEXT_SIZE: AtomicU32 = AtomicU32::new(0);

pub fn context() -> Option<(u32, u32)> {
    let size = CONTEXT_SIZE.load(Ordering::Relaxed);
    (size > 0).then(|| (CONTEXT_USED.load(Ordering::Relaxed), size))
}

pub fn note_context(used: u32, size: u32) {
    CONTEXT_USED.store(used, Ordering::Relaxed);
    CONTEXT_SIZE.store(size, Ordering::Relaxed);
}

pub fn expect_context(size: u32) {
    if CONTEXT_SIZE.load(Ordering::Relaxed) != size {
        note_context(0, size);
    }
}

pub trait InferenceEngine: Send + Sync {
    fn label(&self) -> &str;
    fn ready(&self) -> bool;
    fn supports_tools(&self) -> bool {
        false
    }
    fn sees(&self) -> bool {
        false
    }
    fn warm(&self, _tools: &[Value], _context: &str, _common: &str) {}
    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String>;
}

pub fn working() -> bool {
    #[cfg(feature = "llm")]
    return llama::working();
    #[cfg(not(feature = "llm"))]
    false
}

pub fn unload_cached_model(path: Option<&std::path::Path>) {
    #[cfg(feature = "llm")]
    {
        llama::unload_cached_model(path);
    }
    #[cfg(not(feature = "llm"))]
    {
        let _ = path;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Free,
    Call,
    Verdict,
    Words,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(not(feature = "llm"), allow(dead_code))]
pub struct Wish {
    shape: Shape,
    think: Option<usize>,
    page: bool,
    steady: bool,
    settled: bool,
    gentle: bool,
}

#[derive(Clone)]
pub enum Route {
    Chosen(ModelId),
    Lent(Arc<Loan>),
}

pub type Cloud<'a> = Option<&'a Route>;

pub fn build_engine(state: &SharedState, cloud: Cloud, think: Option<usize>, page: bool) -> Box<dyn InferenceEngine> {
    engine(state, cloud, Wish { think, page, ..Wish::default() })
}

pub fn build_closing_engine(
    state: &SharedState,
    cloud: Cloud,
    think: Option<usize>,
    page: bool,
    steady: bool,
) -> Box<dyn InferenceEngine> {
    engine(state, cloud, Wish { shape: Shape::Words, think, page, steady, ..Wish::default() })
}

pub fn build_step_engine(state: &SharedState, cloud: Cloud, think: Option<usize>) -> Box<dyn InferenceEngine> {
    engine(state, cloud, Wish { think, steady: true, ..Wish::default() })
}

pub fn build_shaped_engine(state: &SharedState, cloud: Cloud, shape: Shape) -> Box<dyn InferenceEngine> {
    engine(state, cloud, Wish { shape, steady: true, ..Wish::default() })
}

pub fn build_helper_engine(
    state: &SharedState,
    cloud: Cloud,
    model: Option<&ModelInfo>,
    shape: Shape,
    think: Option<usize>,
) -> Result<Box<dyn InferenceEngine>, String> {
    let wish = Wish { shape, think, steady: true, ..Wish::default() };
    let Some(model) = model else {
        return Ok(engine(state, cloud, wish));
    };
    #[cfg(test)]
    if let Some(engine) = scripted::engine(state, shape, &model.name) {
        return Ok(engine);
    }
    open(state, model, wish)
}

pub fn build_quiet_engine(state: &SharedState) -> Box<dyn InferenceEngine> {
    engine(state, None, Wish::default())
}

pub(crate) fn engine(state: &SharedState, cloud: Cloud, wish: Wish) -> Box<dyn InferenceEngine> {
    if let Some(Route::Lent(loan)) = cloud {
        return loan.engine(wish);
    }
    #[cfg(test)]
    if let Some(engine) = scripted::engine(state, wish.shape, "") {
        return engine;
    }
    if let Some(Route::Chosen(id)) = cloud
        && let Some(engine) = in_cloud(state, id, wish)
    {
        return engine;
    }
    let guard = state.read();
    let info = guard.local_model().cloned();
    let downloading_name = guard
        .downloads
        .iter()
        .find(|(_, d)| !d.done)
        .and_then(|(id, _)| guard.find_model(id).map(|m| m.name));
    drop(guard);

    let Some(info) = info else {
        return Box::new(EchoEngine::unavailable(downloading_name));
    };
    open(state, &info, wish)
        .unwrap_or_else(|problem| Box::new(EchoEngine::download_only(&info.name, &problem)))
}

fn on_this_device(state: &SharedState, wish: Wish) -> Local {
    let shared = state.clone();
    Box::new(move || {
        let info = {
            let state = shared.read();
            state.local_model().filter(|_| state.settings.cloud_fallback).cloned()?
        };
        let name = crate::chat::short_model_name(&info.name);
        Some(open(&shared, &info, wish).map(|engine| (name, engine)))
    })
}

fn in_cloud(state: &SharedState, id: &ModelId, wish: Wish) -> Option<Box<dyn InferenceEngine>> {
    let (account, model) = state.read().cloud(id).map(|(account, model)| (account.clone(), model.clone()))?;
    expect_context(model.context);
    let backup = {
        let state = state.read();
        let away = !account.stays(&model);
        state.backup(id).filter(|_| away).map(|(account, model)| (account.clone(), model.clone()))
    };
    let local = on_this_device(state, wish);
    let local: Local = match backup {
        None => local,
        Some((account, model)) => {
            let shared = state.clone();
            let local = Arc::new(local);
            Box::new(move || {
                let beneath = local.clone();
                let engine = CloudEngine::new(&shared, &account, &model, wish.shape, Box::new(move || beneath()));
                Some(Ok((account.tag(&model), Box::new(engine) as Box<dyn InferenceEngine>)))
            })
        }
    };
    if account.mine() {
        let settled = settles(state);
        return Some(Box::new(Borrowed::new(state, &account, &model, Wish { settled, ..wish }, local)));
    }
    Some(Box::new(CloudEngine::new(state, &account, &model, wish.shape, local)))
}

pub fn open_engine(state: &SharedState, info: &ModelInfo) -> Result<Box<dyn InferenceEngine>, String> {
    #[cfg(test)]
    if let Some(engine) = scripted::engine(state, Shape::Free, &info.name) {
        return Ok(engine);
    }
    open(state, info, Wish::default())
}

pub fn build_lent_engine(state: &SharedState, id: Option<&ModelId>, wish: Wish) -> Option<Result<Box<dyn InferenceEngine>, String>> {
    let relayed = id.and_then(|id| state.read().cloud(id).map(|(account, model)| (account.clone(), model.clone())));
    if let Some((account, model)) = relayed.filter(|(account, _)| !account.mine()) {
        return Some(Ok(Box::new(CloudEngine::new(state, &account, &model, wish.shape, Box::new(|| None)))));
    }
    let info = {
        let state = state.read();
        id.map_or_else(|| state.local_model(), |id| state.saved_models().find(|model| model.id == *id)).cloned()
    };
    #[cfg(test)]
    if let Some(engine) = scripted::engine(state, wish.shape, "") {
        return Some(Ok(engine));
    }
    Some(open_as(state, &info?, wish))
}

fn settles(state: &SharedState) -> bool {
    state.read().settings.thinking == crate::thinking::Thinking::Auto
}

fn open(state: &SharedState, info: &ModelInfo, wish: Wish) -> Result<Box<dyn InferenceEngine>, String> {
    open_as(state, info, Wish { settled: settles(state), ..wish })
}

#[cfg(feature = "llm")]
fn open_as(state: &SharedState, info: &ModelInfo, wish: Wish) -> Result<Box<dyn InferenceEngine>, String> {
    let wish = Wish { gentle: state.read().settings.go_easy, ..wish };
    llama::LlamaEngine::load(&local_path(info), &info.name, wish, crate::models::sight::here(&info.repo))
        .map(|engine| Box::new(engine) as Box<dyn InferenceEngine>)
}

#[cfg(not(feature = "llm"))]
fn open_as(_: &SharedState, _: &ModelInfo, _: Wish) -> Result<Box<dyn InferenceEngine>, String> {
    Err("Model file is on disk, but this build was compiled without the `llm` feature.".into())
}

#[cfg(test)]
mod demand_tests {
    use super::Demand;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn warm_up_steps_aside_while_a_message_is_waiting() {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let turns = (Demand::on(&COUNT), Demand::on(&COUNT));
        assert_eq!(COUNT.load(Ordering::SeqCst), 2);
        drop(turns.0);
        assert_eq!(COUNT.load(Ordering::SeqCst), 1);
        drop(turns.1);
        assert_eq!(COUNT.load(Ordering::SeqCst), 0);
    }
}
