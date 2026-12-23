use crate::genui::{Picture, UiBlock};
use crate::thinking::Thinking;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::crypto::VaultKey;
use crate::device::DeviceProfile;
use crate::models::{
    CatalogFilter, DownloadProgress, ModelId, ModelInfo, ModelStatus, fallback_catalog,
    is_runnable_gguf, local_path,
};
use crate::paths;
use crate::storage;
use crate::suggest::Starters;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub dark_mode: bool,
    #[serde(default)]
    pub follow_system: bool,
    pub haptics: bool,
    pub stream_replies: bool,
    pub notify_on_model_ready: bool,
    pub active_model: Option<ModelId>,
    #[serde(default = "default_filter")]
    pub catalog_filter: String,
    #[serde(default)]
    pub web_search: bool,
    #[serde(default = "enabled")]
    pub use_memory: bool,
    #[serde(default = "enabled")]
    pub use_tools: bool,
    #[serde(default)]
    pub access: crate::access::Access,
    #[serde(default = "enabled")]
    pub show_cards: bool,
    #[serde(default)]
    pub thinking: Thinking,
    #[serde(default)]
    pub thinking_limit: usize,
    #[serde(default = "enabled")]
    pub show_usage: bool,
    #[serde(default)]
    pub follow_ups: bool,
    #[serde(default = "enabled")]
    pub check_updates: bool,
    #[serde(default)]
    pub download_connections: usize,
    #[serde(default)]
    pub download_limit_mb: u64,
    #[serde(default = "two")]
    pub download_parallel: usize,
    #[serde(default)]
    pub download_resume: bool,
    #[serde(default)]
    pub slim_sidebar: bool,
    #[serde(default)]
    pub keep_logins: bool,
    #[serde(default)]
    pub tool_ratings: HashMap<ModelId, bool>,
    #[serde(default)]
    pub hey_orryn: bool,
    #[serde(default)]
    pub voice_reminders: bool,
    #[serde(default)]
    pub voice_number: u8,
    #[serde(default)]
    pub speak_urdu: bool,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub routines: Vec<crate::routines::Routine>,
    #[serde(default)]
    pub set_up: bool,
}

fn two() -> usize {
    2
}

fn enabled() -> bool {
    true
}

fn default_filter() -> String {
    "compatible".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            follow_system: false,
            haptics: true,
            stream_replies: true,
            notify_on_model_ready: true,
            active_model: None,
            catalog_filter: default_filter(),
            web_search: false,
            use_memory: true,
            use_tools: true,
            access: crate::access::Access::Ask,
            show_cards: true,
            thinking: Thinking::Auto,
            thinking_limit: 0,
            show_usage: true,
            follow_ups: false,
            check_updates: true,
            download_connections: 0,
            download_limit_mb: 0,
            download_parallel: 2,
            download_resume: false,
            slim_sidebar: false,
            keep_logins: false,
            tool_ratings: HashMap::new(),
            hey_orryn: false,
            voice_reminders: false,
            voice_number: 0,
            speak_urdu: false,
            languages: Vec::new(),
            routines: Vec::new(),
            set_up: false,
        }
    }
}

impl AppSettings {
    pub fn apply_downloads(&self) {
        crate::models::configure(
            self.download_connections,
            self.download_limit_mb * 1024 * 1024,
        );
    }

    pub fn filter(&self) -> CatalogFilter {
        match self.catalog_filter.as_str() {
            "all" => CatalogFilter::All,
            "smooth" => CatalogFilter::PhoneFriendly,
            _ => CatalogFilter::Compatible,
        }
    }

    pub fn set_filter(&mut self, filter: CatalogFilter) {
        self.catalog_filter = match filter {
            CatalogFilter::All => "all",
            CatalogFilter::Compatible => "compatible",
            CatalogFilter::PhoneFriendly => "smooth",
        }
        .into();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryItem {
    pub id: String,
    pub text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedMessage {
    pub id: u64,
    pub user: bool,
    pub body: String,
    pub time: String,
    #[serde(default)]
    pub model_tag: Option<String>,
    #[serde(default)]
    pub speed_tag: Option<String>,
    #[serde(default)]
    pub blocks: Vec<UiBlock>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<crate::agent::AgentStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfinished: Option<u8>,
    #[serde(default)]
    pub guarded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub model_id: Option<ModelId>,
    #[serde(default)]
    pub model_name: Option<String>,
    pub updated_at: i64,
    #[serde(default)]
    pub messages: Vec<SavedMessage>,
}

impl ChatSession {
    pub fn newest(&self) -> u64 {
        self.messages.iter().map(|message| message.id).max().unwrap_or(0)
    }
}

pub struct OrrynState {
    pub settings: AppSettings,
    pub memories: Vec<MemoryItem>,
    pub sessions: Vec<ChatSession>,
    pub starters: Vec<Starters>,
    pub model_status: HashMap<ModelId, ModelStatus>,
    pub downloads: HashMap<ModelId, DownloadProgress>,
    pub catalog: Vec<ModelInfo>,
    pub device: DeviceProfile,
    pub catalog_loading: bool,
    pub catalog_error: Option<String>,
    pub engine_ready: bool,
    pub engine_label: String,
    memories_locked: bool,
    sessions_locked: bool,
    pub storage_warning: Option<String>,
    ephemeral: bool,
}

impl OrrynState {
    pub fn load() -> Self {
        let _ = crate::models::cleanup_orphan_partials();
        let device = DeviceProfile::detect();
        let settings: AppSettings = load_json("settings.json").unwrap_or_default();
        settings.apply_downloads();
        let mut cached: Vec<ModelInfo> =
            load_json("catalog_cache.json").unwrap_or_else(|| fallback_catalog(&device));
        for m in &mut cached {
            crate::models::sanitize_model(m, &device);
        }
        cached.retain(|m| {
            crate::models::local_path(m).exists()
                || crate::models::resumable(m)
                || is_runnable_gguf(&m.filename) && (m.compatible || m.downloads == 0)
        });

        let key = VaultKey::load_or_create();
        let dir = paths::data_dir();
        let memories = storage::load_vault::<MemoryItem>(
            &dir,
            storage::MEMORIES_ENC,
            storage::MEMORIES_PLAIN,
            &key,
        );
        let sessions = storage::load_vault::<ChatSession>(
            &dir,
            storage::SESSIONS_ENC,
            storage::SESSIONS_PLAIN,
            &key,
        );

        let starters = storage::load_vault::<Starters>(
            &dir,
            storage::STARTERS_ENC,
            storage::STARTERS_PLAIN,
            &key,
        );

        let mut state = Self {
            starters: starters.items,
            settings,
            storage_warning: memories.warning.or(sessions.warning),
            memories_locked: memories.locked,
            sessions_locked: sessions.locked,
            memories: memories.items,
            sessions: sessions.items,
            model_status: HashMap::new(),
            downloads: HashMap::new(),
            catalog: if cached.is_empty() {
                fallback_catalog(&device)
            } else {
                cached
            },
            device,
            catalog_loading: false,
            catalog_error: None,
            engine_ready: false,
            engine_label: "No model loaded".into(),
            ephemeral: false,
        };

        state.reindex_local_models();
        state.sync_engine_label();
        state
    }

    pub fn ephemeral() -> Self {
        let device = DeviceProfile::sample();
        Self {
            settings: AppSettings::default(),
            memories: Vec::new(),
            sessions: Vec::new(),
            starters: Vec::new(),
            model_status: HashMap::new(),
            downloads: HashMap::new(),
            catalog: fallback_catalog(&device),
            device,
            catalog_loading: false,
            catalog_error: None,
            engine_ready: false,
            engine_label: "No model loaded".into(),
            memories_locked: false,
            sessions_locked: false,
            storage_warning: None,
            ephemeral: true,
        }
    }

    pub fn reindex_local_models(&mut self) {
        if self.ephemeral {
            return;
        }
        self.adopt_local_models();
        for model in &self.catalog {
            let exists = local_path(model).exists();
            let current = self.model_status.get(&model.id).copied();
            if exists {
                self.model_status
                    .insert(model.id.clone(), ModelStatus::Downloaded);
            } else if !matches!(
                current,
                Some(ModelStatus::Downloading | ModelStatus::Queued)
            ) {
                let status = if crate::models::resumable(model) {
                    ModelStatus::Paused
                } else {
                    ModelStatus::Available
                };
                self.model_status.insert(model.id.clone(), status);
            }
        }
    }

    fn adopt_local_models(&mut self) {
        let files = crate::models::local_files();
        let stored = |m: &ModelInfo| crate::models::safe_filename(&m.filename);
        let listed: HashMap<String, ModelId> = self
            .catalog
            .iter()
            .filter(|m| !m.repo.is_empty())
            .map(|m| (stored(m), m.id.clone()))
            .collect();
        if let Some(active) = &mut self.settings.active_model
            && let Some(name) = active.strip_prefix("::")
            && let Some(id) = listed.get(name)
        {
            *active = id.clone();
        }
        self.catalog.retain(|m| {
            !m.repo.is_empty()
                || !listed.contains_key(&m.filename)
                    && files.iter().any(|(name, _)| *name == m.filename)
        });
        for (name, size) in files {
            if self.catalog.iter().any(|m| stored(m) == name) {
                continue;
            }
            let used = self
                .settings
                .active_model
                .iter()
                .chain(self.sessions.iter().filter_map(|s| s.model_id.as_ref()));
            let repo = used
                .filter_map(|id| id.split_once("::"))
                .find(|(_, file)| crate::models::safe_filename(file) == name)
                .map_or("", |(repo, _)| repo);
            let model = crate::models::local_model(repo, &name, size, &self.device);
            self.catalog.insert(0, model);
        }
    }

    pub fn refresh_device(&mut self) {
        if self.ephemeral {
            return;
        }
        self.device = DeviceProfile::detect();
    }

    pub fn sync_engine_label(&mut self) {
        if let Some(active) = self.settings.active_model.clone()
            && self.model_status.get(&active) == Some(&ModelStatus::Downloaded)
        {
            self.engine_ready = true;
            if let Some(info) = self.catalog.iter().find(|m| m.id == active) {
                self.engine_label = format!("{} ready", info.name);
                return;
            }
            self.engine_label = "Model ready".into();
            return;
        }
        if let Some(first) = self
            .catalog
            .iter()
            .find(|m| self.model_status.get(&m.id) == Some(&ModelStatus::Downloaded))
            .cloned()
        {
            self.settings.active_model = Some(first.id);
            self.engine_ready = true;
            self.engine_label = format!("{} ready", first.name);
            return;
        }
        self.engine_ready = false;
        self.engine_label = "No model loaded".into();
    }

    pub fn save_settings(&self) {
        if self.ephemeral {
            return;
        }
        let _ = save_json("settings.json", &self.settings);
    }

    pub fn add_memory(&mut self, text: &str) -> Result<(), String> {
        self.memories.insert(
            0,
            MemoryItem {
                id: uuid::Uuid::new_v4().to_string(),
                text: text.to_string(),
                created_at: chrono::Utc::now().timestamp(),
            },
        );
        let saved = self.save_memories();
        if saved.is_err() {
            self.memories.remove(0);
        }
        saved
    }

    pub fn save_starters(&mut self, starters: Starters) {
        self.starters = vec![starters];
        self.write_starters();
    }

    fn write_starters(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::STARTERS_ENC, &self.starters);
            self.note_save(&result);
        }
    }

    pub fn save_memories(&mut self) -> Result<(), String> {
        if let Some(starters) = self.starters.first_mut() {
            starters.made_at = 0;
            starters.questions.clear();
            self.write_starters();
        }
        if self.ephemeral {
            return Ok(());
        }
        let result = write_vault(self.memories_locked, storage::MEMORIES_ENC, &self.memories);
        self.note_save(&result);
        result
    }

    pub fn save_sessions(&mut self) {
        if self.ephemeral {
            return;
        }
        let result = write_vault(self.sessions_locked, storage::SESSIONS_ENC, &self.sessions)
            .and_then(|()| keep_pictures(&self.sessions));
        self.note_save(&result);
    }

    fn note_save(&mut self, result: &Result<(), String>) {
        if let Err(err) = result {
            self.storage_warning = Some(format!("Not saved: {err}"));
        }
    }

    pub fn upsert_session(&mut self, session: ChatSession) {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == session.id) {
            self.sessions.remove(pos);
        }
        self.sessions.insert(0, session);
        if self.sessions.len() > 40 {
            self.sessions.truncate(40);
        }
        self.save_sessions();
    }

    pub fn amend_reply(&mut self, session: &str, id: u64, amend: impl FnOnce(&mut SavedMessage)) {
        let found = self
            .sessions
            .iter_mut()
            .find(|s| s.id == session)
            .and_then(|s| s.messages.iter_mut().find(|m| m.id == id && !m.user));
        if let Some(message) = found {
            amend(message);
            self.save_sessions();
        }
    }

    pub fn delete_session(&mut self, id: &str) {
        self.sessions.retain(|s| s.id != id);
        self.save_sessions();
    }

    pub fn save_catalog_cache(&self) {
        if self.ephemeral {
            return;
        }
        let _ = save_json("catalog_cache.json", &self.catalog);
    }

    pub fn set_catalog(&mut self, catalog: Vec<ModelInfo>) {
        self.catalog = catalog;
        self.reindex_local_models();
        self.sync_engine_label();
        self.save_catalog_cache();
    }

    pub fn merge_catalog_page(
        &mut self,
        incoming: Vec<ModelInfo>,
        replace_remote: bool,
        persist: bool,
    ) {
        if replace_remote {
            let mut preserved: Vec<ModelInfo> = self
                .catalog
                .iter()
                .filter(|m| {
                    matches!(
                        self.model_status.get(&m.id),
                        Some(
                            ModelStatus::Downloaded
                                | ModelStatus::Downloading
                                | ModelStatus::Queued
                                | ModelStatus::Paused
                        )
                    )
                })
                .cloned()
                .collect();
            for item in incoming {
                if !preserved.iter().any(|existing| existing.id == item.id) {
                    preserved.push(item);
                }
            }
            self.catalog = preserved;
        } else {
            for item in incoming {
                if let Some(slot) = self
                    .catalog
                    .iter_mut()
                    .find(|existing| existing.id == item.id)
                {
                    *slot = item;
                } else {
                    self.catalog.push(item);
                }
            }
        }
        self.reindex_local_models();
        self.sync_engine_label();
        if persist {
            self.save_catalog_cache();
        }
    }

    pub fn upsert_model(&mut self, model: ModelInfo) {
        if let Some(slot) = self.catalog.iter_mut().find(|m| m.id == model.id) {
            *slot = model;
        } else {
            self.catalog.push(model);
        }
        self.reindex_local_models();
    }

    pub fn visible_catalog(&self) -> Vec<ModelInfo> {
        crate::models::query_catalog(
            &self.catalog,
            &self.model_status,
            crate::models::CatalogQuery {
                fit: self.settings.filter(),
                series: crate::models::ModelSeries::All,
                category: crate::models::ModelCategory::All,
                saved_only: false,
            },
        )
    }

    pub fn find_model(&self, id: &ModelId) -> Option<ModelInfo> {
        self.catalog.iter().find(|m| &m.id == id).cloned()
    }
}

pub type SharedState = Arc<RwLock<OrrynState>>;

pub fn shared_state() -> SharedState {
    static SHARED: std::sync::OnceLock<SharedState> = std::sync::OnceLock::new();
    SHARED
        .get_or_init(|| Arc::new(RwLock::new(OrrynState::load())))
        .clone()
}

fn load_json<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let path = paths::data_dir().join(name);
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_json<T: Serialize>(name: &str, value: &T) -> Result<(), String> {
    let path = paths::data_dir().join(name);
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    storage::write_atomic(&path, &bytes).map_err(|e| e.to_string())
}

fn pictures(session: &ChatSession) -> impl Iterator<Item = &Picture> {
    session
        .messages
        .iter()
        .flat_map(|m| &m.blocks)
        .filter_map(|block| match block {
            UiBlock::Gallery { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
}

fn keep_pictures(sessions: &[ChatSession]) -> Result<(), String> {
    let dir = paths::data_dir();
    let kept: HashSet<&str> = sessions
        .iter()
        .flat_map(pictures)
        .map(|picture| picture.id.as_str())
        .collect();
    storage::prune_pictures(&dir, &kept);
    let missing: Vec<&Picture> = sessions
        .iter()
        .flat_map(pictures)
        .filter(|p| !p.bytes.is_empty() && !storage::picture_path(&dir, &p.id).exists())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let key = VaultKey::load_or_create()?;
    missing
        .iter()
        .try_for_each(|p| storage::save_picture(&dir, &p.id, &p.bytes, &key))
}

pub fn read_picture(id: &str) -> Option<std::sync::Arc<[u8]>> {
    let blob = std::fs::read(storage::picture_path(&paths::data_dir(), id)).ok()?;
    let key = VaultKey::load_or_create().ok()?;
    Some(key.decrypt(&blob).ok()?.into())
}

fn write_vault<T: Serialize>(locked: bool, name: &str, items: &[T]) -> Result<(), String> {
    if locked {
        return Err("the vault is locked".into());
    }
    let key = VaultKey::load_or_create()?;
    storage::save_vault(&paths::data_dir(), name, items, &key)
}
