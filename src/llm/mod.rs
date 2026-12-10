mod echo;

#[cfg(feature = "llm")]
mod llama;

use std::sync::atomic::AtomicBool;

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

pub trait InferenceEngine: Send + Sync {
    fn label(&self) -> &str;
    fn ready(&self) -> bool;
    fn supports_tools(&self) -> bool {
        false
    }
    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        memory_context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str),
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

pub fn build_engine(state: &SharedState) -> Box<dyn InferenceEngine> {
    let think = state.read().settings.think;
    engine(state, think)
}

pub fn build_quiet_engine(state: &SharedState) -> Box<dyn InferenceEngine> {
    engine(state, false)
}

fn engine(state: &SharedState, think: bool) -> Box<dyn InferenceEngine> {
    let guard = state.read();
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
        match llama::LlamaEngine::load(&path, &info.name, think) {
            Ok(engine) => return Box::new(engine),
            Err(err) => {
                return Box::new(EchoEngine::download_only(&info.name, &err));
            }
        }
    }

    #[cfg(not(feature = "llm"))]
    {
        let _ = (path, think);
        Box::new(EchoEngine::download_only(
            &info.name,
            "Model file is on disk, but this build was compiled without the `llm` feature.",
        ))
    }
}
