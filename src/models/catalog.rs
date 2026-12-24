use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::device::{DeviceProfile, human_bytes};
use crate::models::{Fit, ModelId, ModelInfo, ModelStatus, dedupe_key, explain, fit, make_id};

const HF_API: &str = "https://huggingface.co/api/models";

#[derive(Debug, Deserialize)]
struct HfModel {
    id: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    likes: u64,
    #[serde(default)]
    gated: serde_json::Value,
    #[serde(default)]
    siblings: Vec<HfSibling>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    pipeline_tag: Option<String>,
    #[serde(default)]
    gguf: Option<HfGguf>,
}

#[derive(Debug, Deserialize)]
struct HfGguf {
    #[serde(default)]
    total: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct HfSibling {
    rfilename: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    lfs: Option<HfLfs>,
}

#[derive(Debug, Deserialize)]
struct HfLfs {
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct HfTreeEntry {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    lfs: Option<HfLfs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogSort {
    Downloads,
    Trending,
    Likes,
    Newest,
}

impl CatalogSort {
    pub const ALL: [Self; 4] = [Self::Downloads, Self::Trending, Self::Likes, Self::Newest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Downloads => "Popular",
            Self::Trending => "Trending",
            Self::Likes => "Most liked",
            Self::Newest => "Newest",
        }
    }

    fn api_value(self) -> &'static str {
        match self {
            Self::Downloads => "downloads",
            Self::Trending => "trendingScore",
            Self::Likes => "likes",
            Self::Newest => "lastModified",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogPage {
    pub models: Vec<ModelInfo>,
    pub next_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ModelVariant {
    pub info: ModelInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogFilter {
    Compatible,
    PhoneFriendly,
    All,
}

impl CatalogFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compatible => "Can run",
            Self::PhoneFriendly => "Runs well",
            Self::All => "All sizes",
        }
    }

    pub const ALL: [CatalogFilter; 3] = [Self::Compatible, Self::PhoneFriendly, Self::All];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSeries {
    All,
    SmolLM2,
    TinyLlama,
    Qwen,
    Llama,
    Phi,
    Gemma,
    Other,
}

impl ModelSeries {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All series",
            Self::SmolLM2 => "SmolLM2",
            Self::TinyLlama => "TinyLlama",
            Self::Qwen => "Qwen",
            Self::Llama => "Llama",
            Self::Phi => "Phi",
            Self::Gemma => "Gemma",
            Self::Other => "Other",
        }
    }

    pub const CHIPS: [ModelSeries; 8] = [
        Self::All,
        Self::SmolLM2,
        Self::TinyLlama,
        Self::Qwen,
        Self::Llama,
        Self::Phi,
        Self::Gemma,
        Self::Other,
    ];

    pub fn matches(self, series: &str) -> bool {
        match self {
            Self::All => true,
            other => series.eq_ignore_ascii_case(other.label()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCategory {
    All,
    Instruct,
    Chat,
    Base,
    Companion,
    Code,
    Photos,
}

impl ModelCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Any kind",
            Self::Instruct => "Instruct",
            Self::Chat => "Chat",
            Self::Base => "Base",
            Self::Companion => "Companion",
            Self::Code => "Code",
            Self::Photos => "Sees photos",
        }
    }

    pub const CHIPS: [ModelCategory; 7] = [
        Self::All,
        Self::Photos,
        Self::Instruct,
        Self::Chat,
        Self::Base,
        Self::Companion,
        Self::Code,
    ];

    pub fn matches(self, model: &ModelInfo) -> bool {
        match self {
            Self::All => true,
            Self::Photos => model.sees,
            other => model.category.eq_ignore_ascii_case(other.label()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogQuery {
    pub fit: CatalogFilter,
    pub series: ModelSeries,
    pub category: ModelCategory,
    pub saved_only: bool,
}

impl CatalogQuery {
    pub fn active_filter_count(self) -> usize {
        let mut count = 0;
        if self.fit != CatalogFilter::Compatible {
            count += 1;
        }
        if self.series != ModelSeries::All {
            count += 1;
        }
        if self.category != ModelCategory::All {
            count += 1;
        }
        count
    }

    pub fn matches(self, model: &ModelInfo, status: ModelStatus) -> bool {
        if self.saved_only {
            return status == ModelStatus::Downloaded;
        }
        let saved = status == ModelStatus::Downloaded;
        let fit_ok = match self.fit {
            CatalogFilter::All => true,
            CatalogFilter::Compatible => model.compatible,
            CatalogFilter::PhoneFriendly => model.recommended,
        };
        (fit_ok || saved)
            && self.series.matches(&model.series)
            && self.category.matches(model)
    }
}

pub fn query_catalog(
    models: &[ModelInfo],
    statuses: &HashMap<ModelId, ModelStatus>,
    query: CatalogQuery,
) -> Vec<ModelInfo> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in models {
        let status = statuses
            .get(&m.id)
            .copied()
            .unwrap_or(ModelStatus::Available);
        if query.matches(m, status) && seen.insert(dedupe_key(m)) {
            out.push(m.clone());
        }
    }
    out
}

pub fn is_runnable_gguf(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    if !lower.ends_with(".gguf") || lower.contains("-of-") {
        return false;
    }
    let blocked_tokens = [
        "mmproj",
        "dflash",
        "mtp-",
        "/mtp",
        "mtp/",
        "eagle",
        "draft",
        "imatrix",
        "patch",
        "projector",
        "lora",
        "adapter",
        "engram",
    ];
    if blocked_tokens.iter().any(|tok| lower.contains(tok)) {
        return false;
    }
    let upper = filename.to_ascii_uppercase();
    !["BF16", "F16", "F32", "IQ1_", "IQ2_"]
        .iter()
        .any(|q| upper.contains(q))
}

fn build_agent() -> ureq::Agent {
    crate::net::shared(10, 25)
}

pub fn fetch_catalog(device: &DeviceProfile) -> Result<Vec<ModelInfo>, String> {
    fetch_catalog_page(device, "", CatalogSort::Downloads, None).map(|p| p.models)
}

pub fn fetch_catalog_page(
    device: &DeviceProfile,
    search: &str,
    sort: CatalogSort,
    page_url: Option<&str>,
) -> Result<CatalogPage, String> {
    let agent = build_agent();
    let trimmed_search = search.trim();
    let is_first_default = page_url.is_none() && trimmed_search.is_empty();

    let url = if let Some(next) = page_url {
        next.to_string()
    } else if !trimmed_search.is_empty() {
        format!(
            "{HF_API}?filter=gguf&search={}&sort={}&direction=-1&limit=36&full=true",
            encode_query_value(trimmed_search),
            sort.api_value()
        )
    } else {
        format!(
            "{HF_API}?filter=gguf&pipeline_tag=text-generation&sort={}&direction=-1&limit=36&full=true",
            sort.api_value()
        )
    };

    let (mut hf_models, next_url) = fetch_page_with_link(&agent, &url)?;

    if is_first_default && sort == CatalogSort::Downloads {
        let extras = [
            format!(
                "{HF_API}?filter=gguf&pipeline_tag=image-text-to-text&sort=downloads&direction=-1&limit=30&full=true"
            ),
            format!(
                "{HF_API}?search=smollm2&filter=gguf&sort=downloads&direction=-1&limit=12&full=true"
            ),
            format!(
                "{HF_API}?search=qwen2.5&filter=gguf&sort=downloads&direction=-1&limit=12&full=true"
            ),
            format!(
                "{HF_API}?search=gemma&filter=gguf&sort=downloads&direction=-1&limit=10&full=true"
            ),
        ];
        std::thread::scope(|scope| {
            let asked: Vec<_> = extras
                .iter()
                .map(|url| scope.spawn(|| fetch_page_with_link(&agent, url)))
                .collect();
            for answer in asked {
                if let Ok(Ok((extra, _))) = answer.join() {
                    hf_models.extend(extra);
                }
            }
        });
    }

    let mut by_file: HashMap<String, ModelInfo> = HashMap::new();
    if is_first_default {
        for seed in fallback_catalog(device) {
            by_file.insert(dedupe_key(&seed), seed);
        }
    }

    for hf in hf_models {
        if is_gated(&hf.gated) {
            continue;
        }
        let Some(file) = pick_gguf(&hf.siblings, device) else {
            continue;
        };
        let info = build_model_info(&hf, &file.name, &file.quant, file.size_bytes, device);
        let key = dedupe_key(&info);
        match by_file.get(&key) {
            Some(existing)
                if existing.downloads >= info.downloads && existing.likes >= info.likes =>
            {
                continue;
            }
            _ => {
                by_file.insert(key, info);
            }
        }
    }

    let mut out: Vec<ModelInfo> = by_file.into_values().collect();
    if out.is_empty() && page_url.is_none() && trimmed_search.is_empty() {
        return Err("Could not reach Hugging Face model list".into());
    }

    out.sort_by(|a, b| match sort {
        CatalogSort::Likes => b.likes.cmp(&a.likes).then(b.downloads.cmp(&a.downloads)),
        _ => b.downloads.cmp(&a.downloads),
    });

    enrich_sizes(&agent, &mut out, 30);
    for m in &mut out {
        refresh_compat(m, device);
    }

    if trimmed_search.is_empty() && sort == CatalogSort::Downloads {
        out.sort_by(|a, b| {
            b.recommended
                .cmp(&a.recommended)
                .then(b.compatible.cmp(&a.compatible))
                .then(b.downloads.cmp(&a.downloads))
                .then(a.series.cmp(&b.series))
        });
    }

    Ok(CatalogPage {
        models: out,
        next_url,
    })
}

pub fn fetch_repo_variants(
    repo: &str,
    base: &ModelInfo,
    device: &DeviceProfile,
) -> Result<Vec<ModelVariant>, String> {
    let agent = build_agent();
    let url = format!("{HF_API}/{repo}/tree/main?recursive=true");
    let resp = crate::net::call(agent.get(&url).set("Accept", "application/json"))
        .map_err(|e| e.to_string())?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let entries: Vec<HfTreeEntry> = serde_json::from_str(&body).map_err(|e| e.to_string())?;

    let mut variants = Vec::new();
    for entry in entries {
        if entry.kind != "file" || !is_runnable_gguf(&entry.path) {
            continue;
        }
        let quant = detect_quant(&entry.path);
        let size_bytes = entry
            .lfs
            .as_ref()
            .and_then(|l| l.size)
            .or(entry.size)
            .filter(|&b| b > 0);
        let params_b = base
            .params_b
            .or_else(|| parse_params_from_text(&format!("{repo} {}", entry.path)));
        let mut info = ModelInfo {
            id: make_id(repo, &entry.path),
            repo: repo.to_string(),
            name: display_title(repo, &quant, params_b),
            filename: entry.path.clone(),
            url: resolve_url(repo, &entry.path),
            size_bytes: size_bytes.or_else(|| estimate_size_bytes(params_b, &quant)),
            size_label: String::new(),
            quant,
            params_b,
            downloads: base.downloads,
            likes: base.likes,
            compatible: false,
            recommended: false,
            description: String::new(),
            series: base.series.clone(),
            category: base.category.clone(),
            author: base.author.clone(),
            tags_label: base.tags_label.clone(),
            sees: base.sees,
        };
        refresh_compat(&mut info, device);
        variants.push(ModelVariant { info });
    }

    variants.sort_by(|a, b| {
        b.info
            .recommended
            .cmp(&a.info.recommended)
            .then(b.info.compatible.cmp(&a.info.compatible))
            .then(quant_rank(&a.info.quant).cmp(&quant_rank(&b.info.quant)))
            .then(
                a.info
                    .size_bytes
                    .unwrap_or(u64::MAX)
                    .cmp(&b.info.size_bytes.unwrap_or(u64::MAX)),
            )
    });

    Ok(variants)
}

fn build_model_info(
    hf: &HfModel,
    filename: &str,
    quant: &str,
    known_size: Option<u64>,
    device: &DeviceProfile,
) -> ModelInfo {
    let params_b = hf
        .gguf
        .as_ref()
        .and_then(|g| g.total)
        .filter(|&n| n > 10_000_000)
        .map(|n| n as f32 / 1_000_000_000.0)
        .or_else(|| estimate_params_b(&hf.id, filename, &hf.tags));
    let size_bytes = known_size.or_else(|| estimate_size_bytes(params_b, quant));
    let series = detect_series(&hf.id, filename);
    let category = detect_category(&hf.id, filename, &hf.tags);
    let author = hf
        .id
        .split('/')
        .next()
        .unwrap_or("Hugging Face")
        .to_string();
    let tags_label = summarize_tags(&hf.tags, hf.pipeline_tag.as_deref());

    let mut info = ModelInfo {
        id: make_id(&hf.id, filename),
        repo: hf.id.clone(),
        name: display_title(&hf.id, quant, params_b),
        filename: filename.to_string(),
        url: resolve_url(&hf.id, filename),
        size_bytes,
        size_label: size_bytes
            .map(human_bytes)
            .unwrap_or_else(|| "Size unknown".into()),
        quant: quant.to_string(),
        params_b,
        downloads: hf.downloads,
        likes: hf.likes,
        compatible: false,
        recommended: false,
        description: String::new(),
        series: series.to_string(),
        category: category.to_string(),
        author,
        tags_label,
        sees: hf.siblings.iter().any(|file| super::sight::is_eyes(&file.rfilename)),
    };
    refresh_compat(&mut info, device);
    info
}

pub fn sanitize_model(info: &mut ModelInfo, device: &DeviceProfile) {
    if info.params_b.is_none() {
        info.params_b = estimate_params_b(&info.repo, &info.filename, &[]);
    }
    if info.params_b.is_none() && info.size_bytes == Some(1_687_500_000) {
        info.size_bytes = None;
    }
    info.name = if info.repo.is_empty() {
        local_title(&info.filename, &info.quant)
    } else {
        display_title(&info.repo, &info.quant, info.params_b)
    };
    refresh_compat(info, device);
}

fn local_title(filename: &str, quant: &str) -> String {
    let stem = filename
        .strip_suffix(".gguf")
        .or_else(|| filename.strip_suffix(".GGUF"))
        .unwrap_or(filename);
    let clean = stem
        .strip_suffix(quant)
        .map_or(stem, |s| s.trim_end_matches(['.', '-', '_']));
    format!("{clean} · {quant}")
}

pub fn local_model(repo: &str, filename: &str, size: u64, device: &DeviceProfile) -> ModelInfo {
    let quant = detect_quant(filename);
    let mut info = ModelInfo {
        id: make_id(repo, filename),
        repo: repo.to_string(),
        name: String::new(),
        filename: filename.to_string(),
        url: if repo.is_empty() {
            String::new()
        } else {
            resolve_url(repo, filename)
        },
        size_bytes: Some(size),
        size_label: String::new(),
        quant,
        params_b: None,
        downloads: 0,
        likes: 0,
        compatible: false,
        recommended: false,
        description: String::new(),
        series: detect_series(repo, filename).to_string(),
        category: detect_category(repo, filename, &[]).to_string(),
        author: repo.split('/').next().unwrap_or_default().to_string(),
        tags_label: "gguf".into(),
        sees: false,
    };
    sanitize_model(&mut info, device);
    info
}

pub fn fallback_catalog(device: &DeviceProfile) -> Vec<ModelInfo> {
    let seeded = [
        (
            "Segilmez06/SmolLM2-135M-Instruct-Q4_K_M-GGUF",
            "smollm2-135m-instruct-q4_k_m.gguf",
            "Q4_K_M",
            0.135_f32,
            105_454_144_u64,
            "SmolLM2",
            "Instruct",
        ),
        (
            "TheBloke/TinyLlama-1.1B-Chat-v1.0-GGUF",
            "tinyllama-1.1b-chat-v1.0.Q4_K_M.gguf",
            "Q4_K_M",
            1.1,
            668_788_096,
            "TinyLlama",
            "Chat",
        ),
        (
            "Qwen/Qwen2.5-0.5B-Instruct-GGUF",
            "qwen2.5-0.5b-instruct-q4_k_m.gguf",
            "Q4_K_M",
            0.5,
            400_000_000,
            "Qwen",
            "Instruct",
        ),
        (
            "bartowski/Qwen2.5-1.5B-Instruct-GGUF",
            "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf",
            "Q4_K_M",
            1.5,
            1_100_000_000,
            "Qwen",
            "Instruct",
        ),
    ];

    seeded
        .into_iter()
        .map(|(repo, file, quant, params, size, series, category)| {
            let author = repo.split('/').next().unwrap_or("seed").to_string();
            let mut info = ModelInfo {
                id: make_id(repo, file),
                repo: repo.into(),
                name: display_title(repo, quant, Some(params)),
                filename: file.into(),
                url: resolve_url(repo, file),
                size_bytes: Some(size),
                size_label: human_bytes(size),
                quant: quant.into(),
                params_b: Some(params),
                downloads: 0,
                likes: 0,
                compatible: false,
                recommended: false,
                description: "Curated offline seed".into(),
                series: series.into(),
                category: category.into(),
                author,
                tags_label: "gguf · text-generation".into(),
                sees: false,
            };
            refresh_compat(&mut info, device);
            info
        })
        .collect()
}

pub fn refresh_compat(info: &mut ModelInfo, device: &DeviceProfile) {
    let known = info.size_bytes.filter(|&b| b > 0 && b < u64::MAX);
    let verdict = fit(device, known, info.params_b, &info.quant);
    info.compatible = verdict.runs();
    info.recommended = verdict == Fit::Smooth;
    info.size_label = known
        .map(human_bytes)
        .unwrap_or_else(|| "Size unknown".into());
    info.description = explain(device, known, info.params_b, &info.quant);
}

fn fetch_page_with_link(
    agent: &ureq::Agent,
    url: &str,
) -> Result<(Vec<HfModel>, Option<String>), String> {
    let resp = crate::net::call(agent.get(url).set("Accept", "application/json"))
        .map_err(|e| e.to_string())?;
    let next_url = resp.header("Link").and_then(parse_next_link);
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let models = serde_json::from_str::<Vec<HfModel>>(&body).map_err(|e| e.to_string())?;
    Ok((models, next_url))
}

fn parse_next_link(header: &str) -> Option<String> {
    for part in header.split(',') {
        let trimmed = part.trim();
        if trimmed.contains("rel=\"next\"") || trimmed.contains("rel=next") {
            let start = trimmed.find('<')? + 1;
            let end = trimmed[start..].find('>')?;
            return Some(trimmed[start..start + end].to_string());
        }
    }
    None
}

fn encode_query_value(input: &str) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn is_gated(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::String(s) => !s.is_empty() && s != "false",
        _ => false,
    }
}

struct PickedFile {
    name: String,
    quant: String,
    size_bytes: Option<u64>,
}

fn pick_gguf(siblings: &[HfSibling], device: &DeviceProfile) -> Option<PickedFile> {
    let mut candidates: Vec<_> = siblings
        .iter()
        .filter(|s| is_runnable_gguf(&s.rfilename))
        .map(|s| {
            let quant = detect_quant(&s.rfilename);
            let known_size = s
                .lfs
                .as_ref()
                .and_then(|l| l.size)
                .or(s.size)
                .filter(|&b| b > 0);
            let params = parse_params_from_text(&s.rfilename);
            let est = known_size
                .or_else(|| estimate_size_bytes(params, &quant))
                .unwrap_or(u64::MAX);
            let fits = est <= device.max_model_bytes;
            (
                fits,
                quant_rank(&quant),
                est,
                s.rfilename.clone(),
                quant,
                known_size,
            )
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }

    candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
            .then(a.3.len().cmp(&b.3.len()))
    });

    let (fits, _, est, name, quant, known_size) = candidates.into_iter().next()?;
    let _ = (fits, est);
    Some(PickedFile {
        name,
        quant,
        size_bytes: known_size,
    })
}

fn detect_quant(name: &str) -> String {
    let u = name.to_uppercase();
    for q in [
        "Q4_K_M", "Q4_K_S", "Q5_K_M", "Q5_K_S", "Q5_0", "Q4_0", "Q4_1", "IQ4_XS", "IQ4_NL",
        "IQ3_XS", "IQ3_M", "IQ3_S", "Q3_K_L", "Q3_K_M", "Q3_K_S", "Q2_K", "Q6_K", "Q8_0",
    ] {
        if u.contains(q) {
            return q.into();
        }
    }
    "GGUF".into()
}

fn quant_rank(q: &str) -> u8 {
    match q {
        "Q4_K_M" => 0,
        "Q4_K_S" => 1,
        "IQ4_XS" | "IQ4_NL" => 2,
        "Q4_0" | "Q4_1" => 3,
        "Q5_K_M" | "Q5_0" => 4,
        "Q3_K_M" | "Q3_K_S" => 5,
        "Q6_K" => 6,
        "Q8_0" => 7,
        _ => 8,
    }
}

fn detect_series(repo: &str, file: &str) -> &'static str {
    let t = format!("{repo} {file}").to_lowercase();
    if t.contains("smollm") {
        "SmolLM2"
    } else if t.contains("tinyllama") {
        "TinyLlama"
    } else if t.contains("qwen") {
        "Qwen"
    } else if t.contains("llama") {
        "Llama"
    } else if t.contains("phi") {
        "Phi"
    } else if t.contains("gemma") {
        "Gemma"
    } else {
        "Other"
    }
}

fn detect_category(repo: &str, file: &str, tags: &[String]) -> &'static str {
    let filtered_tags: Vec<&str> = tags
        .iter()
        .map(String::as_str)
        .filter(|t| !t.to_lowercase().starts_with("base_model:"))
        .collect();
    let t = format!("{repo} {file} {}", filtered_tags.join(" ")).to_lowercase();
    if t.contains("companion") || t.contains("kids") || t.contains("roleplay") {
        "Companion"
    } else if t.contains("code") || t.contains("coder") {
        "Code"
    } else if t.contains("instruct") || t.contains("-it-") || t.contains("-it.") {
        "Instruct"
    } else if t.contains("chat") || t.contains("conversational") {
        "Chat"
    } else if t.contains("base") {
        "Base"
    } else {
        "Instruct"
    }
}

fn summarize_tags(tags: &[String], pipeline: Option<&str>) -> String {
    let mut parts = Vec::new();
    if let Some(p) = pipeline {
        parts.push(p.to_string());
    }
    for key in ["gguf", "conversational", "text-generation"] {
        if tags.iter().any(|t| t.eq_ignore_ascii_case(key)) && !parts.iter().any(|p| p == key) {
            parts.push(key.into());
        }
    }
    for tag in tags.iter().take(8) {
        if tag.starts_with("license:") {
            parts.push(tag.trim_start_matches("license:").to_string());
        }
    }
    if parts.is_empty() {
        "gguf".into()
    } else {
        parts.join(" · ")
    }
}

fn estimate_params_b(repo: &str, file: &str, tags: &[String]) -> Option<f32> {
    for tag in tags {
        if let Some(v) = tag.strip_prefix("params:")
            && let Ok(n) = v.replace(['B', 'b'], "").parse::<f32>()
        {
            return Some(n);
        }
    }
    parse_params_from_text(&format!("{repo} {file}"))
}

fn parse_params_from_text(text: &str) -> Option<f32> {
    let lower = text.to_lowercase().replace('_', "-");
    let mut best: Option<f32> = None;
    for v in scan_all_numbers_before(&lower, 'b') {
        if (0.01..1000.0).contains(&v) {
            best = Some(best.map_or(v, |b| b.max(v)));
        }
    }
    if best.is_some() {
        return best;
    }
    for v in scan_all_numbers_before(&lower, 'm') {
        if (10.0..2000.0).contains(&v) {
            let as_b = v / 1000.0;
            best = Some(best.map_or(as_b, |b| b.max(as_b)));
        }
    }
    best
}

fn scan_all_numbers_before(text: &str, unit: char) -> Vec<f32> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] as char == unit {
            let next_is_letter = bytes
                .get(i + 1)
                .map(|b| b.is_ascii_alphabetic())
                .unwrap_or(false);
            if !next_is_letter {
                let mut start = i;
                while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
                    start -= 1;
                }
                if start < i
                    && let Ok(v) = text[start..i].parse::<f32>()
                {
                    out.push(v);
                }
            }
        }
        i += 1;
    }
    out
}

fn estimate_size_bytes(params_b: Option<f32>, quant: &str) -> Option<u64> {
    let p = params_b?;
    let bpw = match quant {
        "Q8_0" => 8.5,
        "Q6_K" => 6.5,
        "Q5_K_M" | "Q5_0" => 5.5,
        "Q4_K_M" | "Q4_K_S" | "Q4_0" | "Q4_1" | "IQ4_XS" | "IQ4_NL" => 4.5,
        "Q3_K_M" | "Q3_K_S" => 3.5,
        _ => 4.5,
    };
    Some(((p as f64) * 1_000_000_000.0 * (bpw / 8.0)) as u64)
}

fn display_title(repo: &str, quant: &str, params: Option<f32>) -> String {
    let short = repo.split('/').next_back().unwrap_or(repo);
    let clean = short
        .trim_end_matches("-GGUF")
        .trim_end_matches("-gguf")
        .trim_end_matches("_GGUF");
    match params {
        Some(p) => {
            let params_s = if p < 1.0 {
                format!("{:.0}M", p * 1000.0)
            } else {
                format!("{p:.1}B")
            };
            if quant == "GGUF" {
                format!("{clean} · {params_s}")
            } else {
                format!("{clean} · {params_s} · {quant}")
            }
        }
        None => format!("{clean} · {quant}"),
    }
}

pub(super) fn resolve_url(repo: &str, filename: &str) -> String {
    let encoded = filename
        .split('/')
        .map(|part| {
            let mut out = String::new();
            for b in part.bytes() {
                match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                        out.push(b as char)
                    }
                    _ => out.push_str(&format!("%{b:02X}")),
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("/");
    format!("https://huggingface.co/{repo}/resolve/main/{encoded}")
}

fn enrich_sizes(agent: &ureq::Agent, models: &mut [ModelInfo], limit: usize) {
    let n = models.len().min(limit);
    let chunk: Vec<(usize, String)> = models
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, m)| (i, m.url.clone()))
        .collect();

    let mut results = Vec::new();
    for batch in chunk.chunks(16) {
        let found: Vec<(usize, Option<u64>)> = std::thread::scope(|scope| {
            batch
                .iter()
                .map(|(i, url)| scope.spawn(move || (*i, linked_size(agent, url))))
                .collect::<Vec<_>>()
                .into_iter()
                .filter_map(|t| t.join().ok())
                .collect()
        });
        let unreachable = found.iter().all(|(_, size)| size.is_none());
        results.extend(found);
        if unreachable {
            break;
        }
    }

    for (i, size) in results {
        if let Some(bytes) = size
            && let Some(m) = models.get_mut(i)
        {
            m.size_bytes = Some(bytes);
            m.size_label = human_bytes(bytes);
        }
    }
}

fn linked_size(agent: &ureq::Agent, url: &str) -> Option<u64> {
    if let Ok(resp) = agent.head(url).call()
        && let Some(v) = resp
            .header("X-Linked-Size")
            .or_else(|| resp.header("Content-Length"))
            .and_then(|v| v.parse().ok())
        && v > 0
    {
        return Some(v);
    }
    if let Ok(resp) = agent.get(url).set("Range", "bytes=0-0").call() {
        if let Some(v) = resp.header("X-Linked-Size").and_then(|v| v.parse().ok())
            && v > 0
        {
            return Some(v);
        }
        if let Some(cr) = resp.header("Content-Range")
            && let Some(total) = cr.split('/').nth(1)
        {
            return total.parse().ok();
        }
    }
    None
}

pub fn find_in(list: &[ModelInfo], id: &ModelId) -> Option<ModelInfo> {
    list.iter().find(|m| &m.id == id).cloned()
}
