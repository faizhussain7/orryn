#[cfg(all(feature = "llm", target_os = "android"))]
mod cores;
mod echo;
#[cfg(feature = "llm")]
mod grammar;
#[cfg(test)]
pub mod scripted;

#[cfg(feature = "llm")]
mod llama;
#[cfg(feature = "llm")]
mod load;
#[cfg(feature = "llm")]
mod opening;
#[cfg(feature = "llm")]
mod template;
#[cfg(feature = "llm")]
mod thoughts;
mod warm;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde_json::Value;

use crate::models::{ModelStatus, local_path};
use crate::state::SharedState;

pub use echo::EchoEngine;

#[derive(Debug, Clone)]
pub struct ToolCallRecord {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone)]
pub enum ChatMsg {
    User(String),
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

#[derive(Debug, Clone)]
pub struct GenerationStats {
    pub model_name: String,
    pub tokens: usize,
    pub tok_per_sec: f32,
    pub truncated: bool,
}

static ASKING: AtomicU32 = AtomicU32::new(0);

/// Held while a real message is waiting for or using the model, so background warm-up steps aside.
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

/// How many cores the model is allowed to keep busy, used to scale the CPU meter.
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

#[cfg_attr(not(feature = "llm"), allow(dead_code))]
fn note_context(used: u32, size: u32) {
    CONTEXT_USED.store(used, Ordering::Relaxed);
    CONTEXT_SIZE.store(size, Ordering::Relaxed);
}

pub trait InferenceEngine: Send + Sync {
    fn label(&self) -> &str;
    fn ready(&self) -> bool;
    fn supports_tools(&self) -> bool {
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

pub fn build_engine(
    state: &SharedState,
    think: Option<usize>,
    page: bool,
) -> Box<dyn InferenceEngine> {
    engine(state, think, page, false)
}

pub fn build_step_engine(state: &SharedState, think: Option<usize>) -> Box<dyn InferenceEngine> {
    engine(state, think, false, true)
}

pub fn build_quiet_engine(state: &SharedState) -> Box<dyn InferenceEngine> {
    engine(state, None, false, false)
}

fn engine(
    state: &SharedState,
    think: Option<usize>,
    page: bool,
    steady: bool,
) -> Box<dyn InferenceEngine> {
    #[cfg(test)]
    if let Some(engine) = scripted::engine(state) {
        return engine;
    }
    let guard = state.read();
    let settled = guard.settings.thinking == crate::thinking::Thinking::Auto;
    let active = guard.settings.active_model.clone();
    let info = active.as_ref().and_then(|id| guard.find_model(id));
    let ready = active
        .as_ref()
        .map(|id| guard.model_status.get(id) == Some(&ModelStatus::Downloaded))
        .unwrap_or(false);

    let info = if ready {
        info
    } else {
        guard
            .catalog
            .iter()
            .find(|m| guard.model_status.get(&m.id) == Some(&ModelStatus::Downloaded))
            .cloned()
    };

    let downloading_name = guard
        .downloads
        .iter()
        .find(|(_, d)| !d.done)
        .and_then(|(id, _)| guard.find_model(id).map(|m| m.name));
    drop(guard);

    let Some(info) = info else {
        return Box::new(EchoEngine::unavailable(downloading_name));
    };

    let path = local_path(&info);

    #[cfg(feature = "llm")]
    {
        match llama::LlamaEngine::load(&path, &info.name, think, page, steady, settled) {
            Ok(engine) => return Box::new(engine),
            Err(err) => {
                return Box::new(EchoEngine::download_only(&info.name, &err));
            }
        }
    }

    #[cfg(not(feature = "llm"))]
    {
        let _ = (path, think, page, steady, settled);
        Box::new(EchoEngine::download_only(
            &info.name,
            "Model file is on disk, but this build was compiled without the `llm` feature.",
        ))
    }
}

#[cfg(test)]
mod demand_tests {
    use super::Demand;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn warm_up_steps_aside_while_a_message_is_waiting() {
        // Its own counter, because other tests run whole turns at the same time.
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let turns = (Demand::on(&COUNT), Demand::on(&COUNT));
        assert_eq!(COUNT.load(Ordering::SeqCst), 2);
        drop(turns.0);
        assert_eq!(COUNT.load(Ordering::SeqCst), 1);
        drop(turns.1);
        assert_eq!(COUNT.load(Ordering::SeqCst), 0);
    }
}
