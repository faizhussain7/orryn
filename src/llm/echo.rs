use std::sync::atomic::AtomicBool;

use serde_json::Value;

use super::{ChatMsg, GenerationStats, InferenceEngine, ResponseFormat};

pub struct EchoEngine {
    label: String,
    ready: bool,
    note: String,
}

impl EchoEngine {
    pub fn unavailable(downloading: Option<String>) -> Self {
        let note = if let Some(name) = downloading {
            format!(
                "{name} is still downloading. As soon as it finishes, Orryn will activate it automatically so you can chat offline."
            )
        } else {
            "No local model is downloaded yet. Tap the model pill at the top or open Models to download a compact GGUF (such as Qwen2.5-1.5B or Qwen2.5-3B).".into()
        };
        Self {
            label: "No model loaded".into(),
            ready: false,
            note,
        }
    }

    pub fn download_only(name: &str, note: &str) -> Self {
        Self {
            label: name.into(),
            ready: true,
            note: note.into(),
        }
    }
}

impl InferenceEngine for EchoEngine {
    fn label(&self) -> &str {
        &self.label
    }

    fn ready(&self) -> bool {
        self.ready
    }

    fn generate_stream(
        &self,
        _messages: &[ChatMsg],
        _tools: &[Value],
        _memory_context: &str,
        _format: ResponseFormat,
        _cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<GenerationStats, String> {
        on_chunk(&self.note);
        Ok(GenerationStats {
            model_name: self.label.clone(),
            tokens: 0,
            tok_per_sec: 0.0,
        })
    }
}
