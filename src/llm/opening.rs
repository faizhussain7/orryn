use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::session::LlamaStateSeqFlags;
use llama_cpp_2::token::LlamaToken;

pub const SAVED: bool = !cfg!(target_os = "macos");
const WORTH: usize = 256;
const LARGEST: u64 = 600 * 1024 * 1024;
const SPARE: u64 = 1536 * 1024 * 1024;

fn folder() -> PathBuf {
    crate::paths::data_dir().join("opening")
}

fn file(model: &Path, tokens: &[LlamaToken]) -> Option<PathBuf> {
    if !SAVED || tokens.len() < WORTH {
        return None;
    }
    let about = std::fs::metadata(model).ok()?;
    let changed = about
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    model.hash(&mut hasher);
    (about.len(), changed).hash(&mut hasher);
    for token in tokens {
        token.0.hash(&mut hasher);
    }
    Some(folder().join(format!("{:016x}.state", hasher.finish())))
}

pub fn restore(ctx: &mut LlamaContext, model: &Path, tokens: &[LlamaToken]) -> bool {
    let Some(file) = file(model, tokens).filter(|file| file.is_file()) else {
        return false;
    };
    match ctx.state_seq_load_file(&file, 0, tokens.len()) {
        Ok((read, _)) if read == tokens => true,
        _ => {
            ctx.clear_kv_cache();
            let _ = std::fs::remove_file(file);
            false
        }
    }
}

pub fn save(ctx: &LlamaContext, model: &Path, tokens: &[LlamaToken]) {
    let Some(file) = file(model, tokens) else {
        return;
    };
    forget();
    let folder = folder();
    let size = ctx.state_seq_get_size_ext(0, LlamaStateSeqFlags::empty()) as u64;
    if size > LARGEST || std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    if crate::device::free_space(&folder).is_none_or(|free| free < size + SPARE) {
        return;
    }
    let unfinished = file.with_extension("partial");
    let saved = ctx.state_seq_save_file(&unfinished, 0, tokens).is_ok()
        && std::fs::rename(&unfinished, &file).is_ok();
    if !saved {
        let _ = std::fs::remove_file(unfinished);
    }
}

pub fn forget() {
    let _ = std::fs::remove_dir_all(folder());
}
