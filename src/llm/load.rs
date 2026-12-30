use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::sync::{Mutex, Once};

use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_sys_2::{GGML_LOG_LEVEL_ERROR, ggml_log_level, llama_log_set};

use super::graphics::Place;

const MAX_LINES: usize = 40;
const MAX_DETAIL: usize = 200;
const REASON: &str = "error loading model: ";

static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LISTEN: Once = Once::new();

unsafe extern "C" fn keep_error(level: ggml_log_level, text: *const c_char, _: *mut c_void) {
    if level != GGML_LOG_LEVEL_ERROR || text.is_null() {
        return;
    }
    let line = unsafe { CStr::from_ptr(text) }.to_string_lossy();
    if let Ok(mut errors) = ERRORS.lock()
        && errors.len() < MAX_LINES
    {
        errors.push(line.trim().to_string());
    }
}

pub fn open(backend: &LlamaBackend, path: &Path, place: Place) -> Result<LlamaModel, String> {
    if path.file_name().is_some_and(|name| {
        name.to_string_lossy()
            .to_ascii_lowercase()
            .contains("patch")
    }) {
        return Err("This file is a patch for another model, not a full model, so it can't run on its own. Delete it and choose a different model.".into());
    }
    LISTEN.call_once(|| unsafe { llama_log_set(Some(keep_error), std::ptr::null_mut()) });
    let size = std::fs::metadata(path)
        .map_err(|_| "The model file is missing. Download the model again.".to_string())?
        .len();
    let attempt = |params: LlamaModelParams| {
        if let Ok(mut errors) = ERRORS.lock() {
            errors.clear();
        }
        LlamaModel::load_from_file(backend, path, &params).map_err(|error| {
            let lines = ERRORS
                .lock()
                .map(|mut errors| std::mem::take(&mut *errors))
                .unwrap_or_default();
            if lines.is_empty() {
                vec![error.to_string()]
            } else {
                lines
            }
        })
    };
    let lines = match attempt(place.params()) {
        Ok(model) => return Ok(model),
        Err(lines) => lines,
    };
    if !lines.iter().any(|line| line.contains("mmap failed")) {
        return Err(explain(&lines, size));
    }
    attempt(place.params().with_use_mmap(false)).map_err(|lines| explain(&lines, size))
}

fn explain(lines: &[String], size: u64) -> String {
    let all = lines.join("\n");
    let has = |parts: &[&str]| parts.iter().any(|part| all.contains(part));
    let advice = if has(&["unknown model architecture", "unknown pre-tokenizer"]) {
        "Orryn can't run this type of model yet. Choose a different model.".to_string()
    } else if has(&["allocate", "mmap failed", "bad_alloc"]) {
        crate::nudges::cue(crate::nudges::Nudge::Cloud);
        format!(
            "There isn't enough free memory for this {} model. Close other apps or choose a smaller model.",
            crate::device::human_bytes(size)
        )
    } else if has(&[
        "file bounds",
        "corrupted",
        "invalid magic",
        "failed to read",
        "remaining file size",
        "invalid data",
    ]) {
        "This model file is damaged or incomplete. Delete it and download it again.".to_string()
    } else {
        "This model file couldn't be opened. Delete it and download it again, or choose a different model.".to_string()
    };
    match detail(lines) {
        Some(detail) => format!("{advice}\n\nDetails: {detail}"),
        None => advice,
    }
}

fn detail(lines: &[String]) -> Option<String> {
    let reason = lines
        .iter()
        .find_map(|line| line.split_once(REASON).map(|(_, reason)| reason))
        .filter(|reason| !reason.contains("failed to load model from"))
        .or_else(|| lines.first().map(String::as_str))?;
    (!reason.is_empty() && !reason.contains('/')).then(|| reason.chars().take(MAX_DETAIL).collect())
}
