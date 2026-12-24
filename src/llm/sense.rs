use std::num::NonZeroU32;
use std::path::Path;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::token::LlamaToken;

const LONGEST: usize = 512;
const TOGETHER: usize = 8;
const ROOM: usize = 2048;

pub struct Sense<'m> {
    model: &'m LlamaModel,
    ctx: LlamaContext<'m>,
}

pub fn with<R>(path: &Path, work: impl FnOnce(&mut Sense) -> R) -> Result<R, String> {
    let backend = super::llama::backend()?;
    let threads = if cfg!(target_os = "android") { 2 } else { 4 };
    let model = LlamaModel::load_from_file(backend, path, &LlamaModelParams::default())
        .map_err(|e| format!("The search helper could not be opened: {e}"))?;
    let settings = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(ROOM as u32))
        .with_n_batch(ROOM as u32)
        .with_n_ubatch(ROOM as u32)
        .with_n_seq_max(TOGETHER as u32)
        .with_kv_unified(true)
        .with_n_threads(threads)
        .with_n_threads_batch(threads)
        .with_embeddings(true);
    let ctx = model.new_context(backend, settings).map_err(|e| format!("The search helper could not start: {e}"))?;
    Ok(work(&mut Sense { model: &model, ctx }))
}

impl Sense<'_> {
    fn tokens(&self, text: &str) -> Vec<LlamaToken> {
        let mut tokens = self.model.vocab().tokenize(text.as_bytes(), true, false);
        if tokens.len() > LONGEST {
            let end = tokens.last().copied();
            tokens.truncate(LONGEST - 1);
            tokens.extend(end);
        }
        tokens
    }

    pub fn read(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        let mut found = Vec::with_capacity(texts.len());
        let mut waiting: Vec<Vec<LlamaToken>> = Vec::new();
        for text in texts {
            let next = self.tokens(text);
            let held: usize = waiting.iter().map(Vec::len).sum();
            if waiting.len() == TOGETHER || held + next.len() > ROOM {
                self.settle(&mut waiting, &mut found)?;
            }
            waiting.push(next);
        }
        self.settle(&mut waiting, &mut found)?;
        Ok(found)
    }

    fn settle(&mut self, waiting: &mut Vec<Vec<LlamaToken>>, found: &mut Vec<Vec<f32>>) -> Result<(), String> {
        if waiting.is_empty() {
            return Ok(());
        }
        let mut batch = LlamaBatch::new(ROOM, TOGETHER as i32);
        for (at, tokens) in waiting.iter().enumerate() {
            batch.add_sequence(tokens, at as i32, true).map_err(|e| e.to_string())?;
        }
        self.ctx.encode(&mut batch).map_err(|e| e.to_string())?;
        for at in 0..waiting.len() {
            found.push(self.ctx.embeddings_seq_ith(at as i32).map_err(|e| e.to_string())?.to_vec());
        }
        waiting.clear();
        Ok(())
    }
}
