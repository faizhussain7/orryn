mod catalog;
mod download;
mod fit;
pub(crate) mod gguf;
mod hub;
pub mod parts;
pub mod sight;

pub use catalog::{
    CatalogFilter, CatalogPage, CatalogQuery, CatalogSort, ModelCategory, ModelSeries,
    ModelVariant, fallback_catalog, fetch_catalog, fetch_catalog_page, fetch_repo_variants,
    find_in, is_runnable_gguf, local_model, query_catalog, refresh_compat, sanitize_model,
};
pub use download::{DownloadProgress, Handle, configure, download_file, download_model, resumable};
pub use fit::{Fit, explain, fit, memory_needed};
pub use gguf::{supports_tools, template_calls_tools};
pub use hub::{Hub, RepoCard, RepoFacts, check_supported, owner};

use serde::{Deserialize, Serialize};

pub type ModelId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelStatus {
    Available,
    Queued,
    Downloading,
    Paused,
    Downloaded,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: ModelId,
    pub repo: String,
    pub name: String,
    pub filename: String,
    pub url: String,
    pub size_bytes: Option<u64>,
    pub size_label: String,
    pub quant: String,
    pub params_b: Option<f32>,
    pub downloads: u64,
    pub likes: u64,
    pub compatible: bool,
    pub recommended: bool,
    pub description: String,
    #[serde(default)]
    pub series: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub tags_label: String,
    #[serde(default)]
    pub sees: bool,
}

pub fn make_id(repo: &str, filename: &str) -> ModelId {
    format!("{repo}::{filename}")
}

pub fn safe_filename(name: &str) -> String {
    let base: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .chars()
        .map(|c| match c {
            ' ' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    if base.chars().all(|c| c == '.') {
        return "model.gguf".into();
    }
    base
}

pub fn local_path(info: &ModelInfo) -> std::path::PathBuf {
    let dir = crate::paths::models_dir();
    let safe = dir.join(safe_filename(&info.filename));
    if safe.exists() {
        return safe;
    }
    let raw = dir.join(&info.filename);
    if raw.exists() {
        return raw;
    }
    safe
}

pub fn is_model_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".gguf")
        && !["mmproj", "imatrix", "-of-"]
            .iter()
            .any(|part| lower.contains(part))
}

pub fn local_files() -> Vec<(String, u64)> {
    let Ok(entries) = std::fs::read_dir(crate::paths::models_dir()) else {
        return Vec::new();
    };
    let mut files: Vec<(String, u64)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let size = std::fs::metadata(entry.path())
                .ok()
                .filter(|m| m.is_file() && m.len() > 0)?
                .len();
            is_model_file(&name).then_some((name, size))
        })
        .collect();
    files.sort();
    files
}

pub fn import_file(source: &std::path::Path) -> Result<String, String> {
    use std::io::Read;

    let name = source
        .file_name()
        .map(|n| safe_filename(&n.to_string_lossy()))
        .unwrap_or_default();
    if !is_model_file(&name) {
        return Err("Choose a single-file GGUF model".into());
    }
    if name.to_ascii_lowercase().contains("patch") {
        return Err(format!(
            "{name} is a patch for another model, not a full model"
        ));
    }
    let mut magic = [0u8; 4];
    std::fs::File::open(source)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|e| format!("Could not read {name}: {e}"))?;
    if &magic != b"GGUF" {
        return Err(format!("{name} is not a GGUF model"));
    }
    let dir = crate::paths::models_dir();
    let dest = dir.join(&name);
    if dest.exists() {
        return Ok(name);
    }
    let partial = dir.join(format!("{name}.import.tmp"));
    std::fs::copy(source, &partial)
        .and_then(|_| std::fs::rename(&partial, &dest))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            format!("Could not add {name}: {e}")
        })?;
    Ok(name)
}

pub fn dedupe_key(info: &ModelInfo) -> String {
    info.filename
        .rsplit('/')
        .next()
        .unwrap_or(&info.filename)
        .to_lowercase()
        .replace([' ', '-'], "_")
}

pub fn remove_local_files(info: &ModelInfo) -> (usize, u64) {
    let dir = crate::paths::models_dir();
    let target_key = dedupe_key(info);
    let safe = safe_filename(&info.filename);
    let candidates = [
        local_path(info),
        dir.join(&safe),
        dir.join(&info.filename),
        dir.join(format!("{safe}.partial")),
        dir.join(format!("{}.partial", info.filename)),
        dir.join(format!("{safe}.partial.json")),
    ];

    let mut removed = 0usize;
    let mut freed = 0u64;

    for path in candidates {
        if path.is_file() {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
                freed = freed.saturating_add(size);
            }
        }
    }

    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let normalized = fname
                .trim_end_matches(".partial")
                .to_lowercase()
                .replace([' ', '-'], "_");
            if normalized == target_key {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if std::fs::remove_file(&path).is_ok() {
                    removed += 1;
                    freed = freed.saturating_add(size);
                }
            }
        }
    }

    (removed, freed)
}

pub fn cleanup_orphan_partials() -> (usize, u64) {
    let dir = crate::paths::models_dir();
    remove_matching(&dir, |name| {
        if name.ends_with(".partial") {
            !dir.join(format!("{name}.json")).exists()
        } else if let Some(partial) = name.strip_suffix(".json") {
            partial.ends_with(".partial") && !dir.join(partial).exists()
        } else {
            name.ends_with(".tmp")
        }
    })
}

pub fn cleanup_all_partials() -> (usize, u64) {
    remove_matching(&crate::paths::models_dir(), is_unfinished)
}

fn is_unfinished(name: &str) -> bool {
    name.ends_with(".partial") || name.ends_with(".partial.json") || name.ends_with(".tmp")
}

fn remove_matching(dir: &std::path::Path, doomed: impl Fn(&str) -> bool) -> (usize, u64) {
    let mut removed = 0usize;
    let mut freed = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let matches = path.is_file()
                && path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(&doomed);
            if matches {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if std::fs::remove_file(&path).is_ok() {
                    removed += 1;
                    freed = freed.saturating_add(size);
                }
            }
        }
    }
    (removed, freed)
}

pub fn models_disk_usage() -> (u64, u64) {
    let dir = crate::paths::models_dir();
    let mut gguf_bytes = 0u64;
    let mut partial_bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let is_partial = path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(is_unfinished);
            if is_partial {
                partial_bytes = partial_bytes.saturating_add(size);
            } else {
                gguf_bytes = gguf_bytes.saturating_add(size);
            }
        }
    }
    (gguf_bytes.saturating_add(sight::kept()), partial_bytes)
}
