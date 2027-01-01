use crate::genui::{Picture, UiBlock};
use crate::thinking::Thinking;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::cloud::{self, Account, Service, Spent};
use crate::crypto::VaultKey;
use crate::device::DeviceProfile;
use crate::models::{
    CatalogFilter, DownloadProgress, ModelId, ModelInfo, ModelStatus, fallback_catalog,
    is_runnable_gguf, local_path,
};
use crate::link::Device;
use crate::link::things::{Grave, Key, Kind, Tie};
use crate::mcp::Server;
use crate::paths;
use crate::personal::Personal;
use crate::notes::Meeting;
use crate::projects::Project;
use crate::screen::{learned::Task, steps::Step, ways::Way};
use crate::skills::limits::{Limits, Power};
use crate::skills::{Origin, Skill, served};
use crate::storage;
use crate::ahead::Ahead;
use crate::nudges::Nudges;
use crate::suggest::Starters;

mod personal;
mod reach;
mod together;

pub use reach::Reach;

pub use personal::Joined;
pub use together::Brought;

const TASKS: usize = 60;
const WAYS: usize = 120;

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
    #[serde(default = "enabled")]
    pub learn_tasks: bool,
    #[serde(default = "enabled")]
    pub helpers: bool,
    #[serde(default)]
    pub plan_first: bool,
    #[serde(default)]
    pub house: crate::house::House,
    #[serde(default = "enabled")]
    pub lock_commands: bool,
    #[serde(default)]
    pub command_memory: crate::bounds::Memory,
    #[serde(default)]
    pub helper_model: Option<ModelId>,
    #[serde(default)]
    pub local_model: Option<ModelId>,
    #[serde(default)]
    pub cloud: cloud::Rules,
    #[serde(default = "enabled")]
    pub cloud_fallback: bool,
    #[serde(default)]
    pub cloud_backup: Option<ModelId>,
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
    #[serde(default = "enabled")]
    pub auto_update: bool,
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
    #[serde(default = "enabled")]
    pub second_search: bool,
    #[serde(default)]
    pub tool_ratings: HashMap<ModelId, bool>,
    #[serde(default)]
    pub hey_orryn: bool,
    #[serde(default)]
    pub voice_reminders: bool,
    #[serde(default = "enabled")]
    pub speak_answers: bool,
    #[serde(default)]
    pub place: Option<crate::screen::spot::Share>,
    #[serde(default)]
    pub voice_number: u8,
    #[serde(default)]
    pub voice_pace: u8,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub routines: Vec<crate::routines::Routine>,
    #[serde(default = "enabled")]
    pub run_closed: bool,
    #[serde(default)]
    pub skills: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_limits: BTreeMap<String, Limits>,
    #[serde(default)]
    pub set_up: bool,
    #[serde(default = "full_size")]
    pub size: u16,
    #[serde(default = "enabled")]
    pub go_easy: bool,
    #[serde(default = "enabled")]
    pub graphics: bool,
    #[serde(default = "enabled")]
    pub look_ahead: bool,
    #[serde(default = "enabled")]
    pub use_personal: bool,
    #[serde(default = "enabled")]
    pub reminders: bool,
    #[serde(default = "enabled")]
    pub expiry_alerts: bool,
    #[serde(default)]
    pub pointer: crate::screen::show::Pace,
    #[serde(default)]
    pub share: bool,
    #[serde(default)]
    pub own_id: String,
}

pub const SIZES: [(u16, &str); 5] = [(90, "Small"), (100, "Standard"), (112, "Large"), (125, "Larger"), (140, "Largest")];

fn full_size() -> u16 {
    100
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
            learn_tasks: true,
            helpers: true,
            plan_first: false,
            house: Default::default(),
            lock_commands: true,
            command_memory: Default::default(),
            helper_model: None,
            local_model: None,
            cloud: cloud::Rules::default(),
            cloud_fallback: true,
            cloud_backup: None,
            thinking: Thinking::Auto,
            thinking_limit: 0,
            show_usage: true,
            follow_ups: false,
            check_updates: true,
            auto_update: true,
            download_connections: 0,
            download_limit_mb: 0,
            download_parallel: 2,
            download_resume: false,
            slim_sidebar: false,
            keep_logins: false,
            second_search: true,
            tool_ratings: HashMap::new(),
            hey_orryn: false,
            voice_reminders: false,
            speak_answers: true,
            place: None,
            voice_number: 0,
            voice_pace: 0,
            languages: Vec::new(),
            routines: Vec::new(),
            run_closed: true,
            skills: BTreeMap::new(),
            skill_limits: BTreeMap::new(),
            set_up: false,
            size: full_size(),
            go_easy: true,
            graphics: true,
            look_ahead: true,
            use_personal: true,
            reminders: true,
            expiry_alerts: true,
            pointer: crate::screen::show::Pace::default(),
            share: false,
            own_id: String::new(),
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

    pub fn take_from(&mut self, backup: AppSettings) {
        let mine = std::mem::replace(self, backup);
        for routine in mine.routines {
            if !self.routines.iter().any(|known| known.id == routine.id) {
                self.routines.push(routine);
            }
        }
        self.active_model = mine.active_model;
        self.helper_model = mine.helper_model;
        self.local_model = mine.local_model;
        self.cloud = mine.cloud;
        self.cloud_fallback = mine.cloud_fallback;
        self.cloud_backup = mine.cloud_backup;
        self.tool_ratings = mine.tool_ratings;
        self.access = mine.access;
        self.skills = mine.skills;
        self.skill_limits = mine.skill_limits;
        self.graphics = mine.graphics;
        self.share = mine.share;
        self.own_id = mine.own_id;
        self.set_up = mine.set_up;
        self.slim_sidebar = mine.slim_sidebar;
        self.download_connections = mine.download_connections;
        self.download_limit_mb = mine.download_limit_mb;
        self.download_parallel = mine.download_parallel;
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub learned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recap: Option<crate::agent::Recap>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Aside {
    pub after: u64,
    pub message: SavedMessage,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aside: Vec<Aside>,
    #[serde(default)]
    pub named: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub off: BTreeSet<Reach>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parted: Option<Parted>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Parted {
    pub chat: String,
    pub title: String,
    pub at: u64,
}

const KEPT_CHATS: usize = 200;
const LONGEST_NAME: usize = 60;

fn name(text: &str) -> Option<String> {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = words.chars().take(LONGEST_NAME).collect();
    (!short.is_empty()).then_some(short)
}

impl ChatSession {
    pub fn newest(&self) -> u64 {
        self.every_message().map(|message| message.id).max().unwrap_or(0)
    }

    pub fn every_message(&self) -> impl Iterator<Item = &SavedMessage> {
        self.messages.iter().chain(self.aside.iter().map(|aside| &aside.message))
    }

    fn kept(&self) -> bool {
        self.pinned || self.folder.is_some()
    }
}

pub struct OrrynState {
    pub settings: AppSettings,
    pub memories: Vec<MemoryItem>,
    pub personal: Personal,
    pub sessions: Vec<ChatSession>,
    pub starters: Vec<Starters>,
    pub ahead: Ahead,
    pub nudges: Nudges,
    pub tasks: Vec<Task>,
    pub ways: Vec<Way>,
    pub servers: Vec<Server>,
    pub clouds: Vec<Account>,
    pub spent: Vec<Spent>,
    pub devices: Vec<Device>,
    pub projects: Vec<Project>,
    pub left: Option<Meeting>,
    pub ties: Vec<Tie>,
    pub graves: Vec<Grave>,
    pub brought: Vec<String>,
    pub skills: Vec<Skill>,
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
    servers_locked: bool,
    clouds_locked: bool,
    devices_locked: bool,
    projects_locked: bool,
    pub storage_warning: Option<String>,
    pub graphics_failed: bool,
    ephemeral: bool,
}

impl OrrynState {
    pub fn load() -> Self {
        let _ = crate::models::cleanup_orphan_partials();
        let device = DeviceProfile::detect();
        let mut settings: AppSettings = load_json("settings.json").unwrap_or_default();
        settings.apply_downloads();
        let graphics_failed = settings.graphics && crate::llm::graphics::stopped_working();
        settings.graphics &= !graphics_failed;
        crate::llm::graphics::allow(settings.graphics);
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

        let ahead = storage::load_vault::<Ahead>(&dir, storage::AHEAD_ENC, storage::AHEAD_PLAIN, &key);
        let nudges = storage::load_vault::<Nudges>(&dir, storage::NUDGES_ENC, storage::NUDGES_PLAIN, &key);
        let tasks = storage::load_vault::<Task>(&dir, storage::TASKS_ENC, storage::TASKS_PLAIN, &key);
        let ways = storage::load_vault::<Way>(&dir, storage::WAYS_ENC, storage::WAYS_PLAIN, &key);
        let servers = storage::load_vault::<Server>(&dir, storage::SERVERS_ENC, storage::SERVERS_PLAIN, &key);
        let clouds = storage::load_vault::<Account>(&dir, storage::CLOUDS_ENC, storage::CLOUDS_PLAIN, &key);
        let spent = storage::load_vault::<Spent>(&dir, storage::SPENT_ENC, storage::SPENT_PLAIN, &key);
        let devices = storage::load_vault::<Device>(&dir, storage::DEVICES_ENC, storage::DEVICES_PLAIN, &key);
        let projects = storage::load_vault::<Project>(&dir, storage::PROJECTS_ENC, storage::PROJECTS_PLAIN, &key);
        let taking = storage::load_vault::<Meeting>(&dir, storage::TAKING_ENC, storage::TAKING_PLAIN, &key);
        let ties = storage::load_vault::<Tie>(&dir, storage::TIES_ENC, storage::TIES_PLAIN, &key);
        let graves = storage::load_vault::<Grave>(&dir, storage::GRAVES_ENC, storage::GRAVES_PLAIN, &key);

        let (personal, personal_warning) = Personal::load(&dir, &key);

        let mut state = Self {
            personal,
            starters: starters.items,
            ahead: ahead.items.into_iter().next().unwrap_or_default(),
            nudges: nudges.items.into_iter().next().unwrap_or_default(),
            tasks: tasks.items,
            ways: ways.items,
            servers_locked: servers.locked,
            servers: servers.items,
            clouds_locked: clouds.locked,
            clouds: clouds.items,
            spent: spent.items,
            devices_locked: devices.locked,
            devices: devices.items,
            projects_locked: projects.locked,
            projects: projects.items,
            left: taking.items.into_iter().next(),
            ties: ties.items,
            graves: graves.items,
            brought: Vec::new(),
            skills: crate::skills::all(),
            settings,
            storage_warning: memories.warning.or(sessions.warning).or(projects.warning).or(personal_warning),
            graphics_failed,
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
            personal: Personal::default(),
            sessions: Vec::new(),
            starters: Vec::new(),
            ahead: Ahead::default(),
            nudges: Nudges::default(),
            tasks: Vec::new(),
            ways: Vec::new(),
            servers: Vec::new(),
            clouds: Vec::new(),
            spent: Vec::new(),
            devices: Vec::new(),
            projects: Vec::new(),
            left: None,
            ties: Vec::new(),
            graves: Vec::new(),
            brought: Vec::new(),
            skills: Vec::new(),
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
            servers_locked: false,
            clouds_locked: false,
            devices_locked: false,
            projects_locked: false,
            storage_warning: None,
            graphics_failed: false,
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

    pub fn saved_model(&self, id: &ModelId) -> bool {
        self.model_status.get(id) == Some(&ModelStatus::Downloaded)
    }

    pub fn saved_models(&self) -> impl Iterator<Item = &ModelInfo> {
        let mut seen = HashSet::new();
        self.catalog.iter().filter(|model| self.saved_model(&model.id)).filter(move |model| seen.insert(crate::models::dedupe_key(model)))
    }

    pub fn local_model(&self) -> Option<&ModelInfo> {
        let chosen = [&self.settings.active_model, &self.settings.local_model];
        let chosen = chosen.into_iter().flatten().find(|id| self.saved_model(id));
        self.catalog.iter().find(|model| match chosen {
            Some(id) => model.id == *id,
            None => self.saved_model(&model.id),
        })
    }

    pub fn use_model(&mut self, id: ModelId) {
        if !cloud::is_cloud(&id) {
            self.settings.local_model = Some(id.clone());
        }
        self.settings.active_model = Some(id);
        self.sync_engine_label();
        self.save_settings();
    }

    pub fn sync_engine_label(&mut self) {
        if let Some((account, model)) = self.in_cloud() {
            let (ready, label) = (account.open(), format!("{} ready", account.tag(model)));
            self.engine_ready = ready;
            self.engine_label = label;
            return;
        }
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
        if let Some(first) = self.local_model().cloned() {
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

    pub fn forget_memory(&mut self, id: &str) -> Result<(), String> {
        self.lose(&Key::new(Kind::Memory, id));
        self.save_memories()
    }

    pub fn add_memories(&mut self, found: Vec<MemoryItem>) -> Result<usize, String> {
        let before = self.memories.clone();
        for one in found {
            if !self.memories.iter().any(|known| known.id == one.id || known.text == one.text) {
                self.memories.push(one);
            }
        }
        let added = self.memories.len() - before.len();
        if added > 0 {
            self.memories.sort_by_key(|one| std::cmp::Reverse(one.created_at));
            if let Err(problem) = self.save_memories() {
                self.memories = before;
                return Err(problem);
            }
        }
        Ok(added)
    }

    pub fn add_sessions(
        &mut self,
        found: Vec<ChatSession>,
        pictures: &[(String, Vec<u8>)],
    ) -> Result<usize, String> {
        let mut added = 0;
        for one in found {
            match self.sessions.iter_mut().find(|known| known.id == one.id) {
                Some(known) if known.updated_at >= one.updated_at => continue,
                Some(known) => *known = one,
                None => self.sessions.push(one),
            }
            added += 1;
        }
        if added == 0 || self.ephemeral {
            self.sessions.sort_by_key(|one| std::cmp::Reverse(one.updated_at));
            return Ok(added);
        }
        let (dir, key) = (paths::data_dir(), VaultKey::load_or_create()?);
        for (id, bytes) in pictures {
            if !storage::picture_path(&dir, id).exists() {
                storage::save_picture(&dir, id, bytes, &key)?;
            }
        }
        self.sessions.sort_by_key(|one| std::cmp::Reverse(one.updated_at));
        self.drop_oldest();
        self.save_sessions();
        Ok(added)
    }

    pub fn practised(&self, request: &str) -> Option<Vec<Step>> {
        let known = self.settings.learn_tasks.then(|| self.tasks.iter().find(|task| task.fits(request)))??;
        Some(known.steps.clone())
    }

    pub fn learn_task(&mut self, mut task: Task) {
        if !self.settings.learn_tasks {
            return;
        }
        let known = self.tasks.iter().position(|known| known.fits(&task.asked));
        task.used = known.map_or(0, |at| self.tasks.remove(at).used) + 1;
        self.tasks.insert(0, task);
        self.tasks.truncate(TASKS);
        self.write_tasks();
    }

    pub fn forget_task(&mut self, request: &str) {
        self.tasks.retain(|task| !task.fits(request));
        self.write_tasks();
    }

    pub fn forget_tasks(&mut self) {
        self.tasks.clear();
        self.write_tasks();
    }

    fn write_tasks(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::TASKS_ENC, &self.tasks);
            self.note_save(&result);
        }
    }

    pub fn known_ways(&self) -> Vec<Way> {
        if self.settings.learn_tasks { self.ways.clone() } else { Vec::new() }
    }

    pub fn learn_ways(&mut self, new: Vec<Way>) {
        if !self.settings.learn_tasks || new.is_empty() {
            return;
        }
        for mut way in new {
            way.used += self.ways.iter().filter(|old| way.replaces(old)).map(|old| old.used).max().unwrap_or(0);
            self.ways.retain(|old| !way.replaces(old));
            self.ways.insert(0, way);
        }
        self.ways.truncate(WAYS);
        self.write_ways();
    }

    pub fn forget_way(&mut self, gone: &Way) {
        self.ways.retain(|way| way != gone);
        self.write_ways();
    }

    pub fn forget_ways(&mut self) {
        self.ways.clear();
        self.write_ways();
    }

    fn write_ways(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::WAYS_ENC, &self.ways);
            self.note_save(&result);
        }
    }

    pub fn skill_on(&self, skill: &Skill) -> bool {
        match &skill.from {
            Some(from) => self.server(&from.server).is_some_and(|server| server.trusts(&from.skill)),
            None => self.settings.skills.get(&skill.name).copied().unwrap_or(skill.origin != Origin::Other),
        }
    }

    pub fn switch_skill(&mut self, skill: &Skill, on: bool) {
        match &skill.from {
            Some(from) => self.change_server(&from.server, |server| server.trust(&from.skill, on)),
            None => self.turn_skill(&skill.name, on),
        }
    }

    pub fn turn_skill(&mut self, name: &str, on: bool) {
        self.settings.skills.insert(name.to_string(), on);
        self.save_settings();
    }

    pub fn limit_skill(&mut self, name: &str, power: Power, may: bool) {
        let limits = self.settings.skill_limits.entry(name.to_string()).or_default();
        let changed = if may { limits.remove(&power) } else { limits.insert(power) };
        if limits.is_empty() {
            self.settings.skill_limits.remove(name);
        }
        if changed {
            self.save_settings();
        }
    }

    pub fn move_limits(&mut self, from: &str, to: Option<&str>) {
        let Some(limits) = self.settings.skill_limits.remove(from) else {
            return;
        };
        if let Some(to) = to {
            self.settings.skill_limits.insert(to.to_string(), limits);
        }
        self.save_settings();
    }

    pub fn server(&self, id: &str) -> Option<&Server> {
        self.servers.iter().find(|server| server.id == id)
    }

    pub fn change_server(&mut self, id: &str, change: impl FnOnce(&mut Server)) {
        let Some(server) = self.servers.iter_mut().find(|server| server.id == id) else {
            return;
        };
        let before = server.clone();
        change(server);
        if *server != before {
            self.write_servers();
        }
    }

    pub fn add_server(&mut self, server: Server) -> String {
        if let Some(known) = self.servers.iter().find(|known| known.way == server.way) {
            return known.id.clone();
        }
        let id = server.id.clone();
        let name = self.free_name(&server);
        self.servers.push(Server { name, ..server });
        self.write_servers();
        id
    }

    pub fn remake_server(&mut self, id: &str, given: Server) {
        let given = Server { id: id.to_string(), ..given };
        let name = self.free_name(&given);
        self.change_server(id, |server| server.remake(Server { name, ..given }));
    }

    fn free_name(&self, server: &Server) -> String {
        let taken = |name: &str| self.servers.iter().any(|known| known.id != server.id && known.name.eq_ignore_ascii_case(name));
        std::iter::once(server.name.clone())
            .chain((2..).map(|turn| format!("{} {turn}", server.name)))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    pub fn drop_server(&mut self, id: &str) {
        self.servers.retain(|server| server.id != id);
        self.write_servers();
    }

    fn write_servers(&mut self) {
        served::join(&mut self.skills, &self.servers);
        if !self.ephemeral {
            let result = write_vault(self.servers_locked, storage::SERVERS_ENC, &self.servers);
            self.note_save(&result);
        }
    }

    pub fn add_cloud(&mut self, account: Account) -> String {
        let same = |known: &Account| {
            known.service == account.service
                && if account.service == Service::Computer { known.id == account.id } else { known.base == account.base }
        };
        if let Some(known) = self.clouds.iter_mut().find(|known| same(known)) {
            let fresh = Account {
                id: known.id.clone(),
                picked: std::mem::take(&mut known.picked),
                any_rules: known.any_rules,
                levels: std::mem::take(&mut known.levels),
                sync: known.sync && !account.base.is_empty(),
                own: if account.base.is_empty() { Default::default() } else { known.own },
                personal: account.personal || known.personal,
                ..account
            };
            *known = fresh;
            let id = known.id.clone();
            self.write_clouds();
            return id;
        }
        let id = account.id.clone();
        self.clouds.push(account);
        self.write_clouds();
        id
    }

    pub fn change_cloud(&mut self, id: &str, change: impl FnOnce(&mut Account)) {
        let Some(account) = self.clouds.iter_mut().find(|account| account.id == id) else {
            return;
        };
        let before = account.clone();
        change(account);
        let changed = *account != before;
        let left = !before.shares().is_subset(&account.shares());
        if changed {
            self.write_clouds();
        }
        if left {
            self.out_of_step();
        }
    }

    pub fn drop_cloud(&mut self, id: &str) {
        self.clouds.retain(|account| account.id != id);
        self.spent.retain(|one| one.account != id);
        self.write_clouds();
        self.write_spent();
        self.out_of_step();
    }

    fn write_clouds(&mut self) {
        if !self.ephemeral {
            let result = write_vault(self.clouds_locked, storage::CLOUDS_ENC, &self.clouds);
            self.note_save(&result);
        }
    }

    pub fn write_spent(&mut self) {
        if !self.ephemeral {
            let result = write_vault(false, storage::SPENT_ENC, &self.spent);
            self.note_save(&result);
        }
    }

    pub fn own_id(&mut self) -> String {
        if self.settings.own_id.is_empty() {
            self.settings.own_id = uuid::Uuid::new_v4().to_string();
            self.save_settings();
        }
        self.settings.own_id.clone()
    }

    pub fn add_device(&mut self, device: Device) {
        self.devices.retain(|known| known.id != device.id);
        self.devices.push(device);
        self.write_devices();
    }

    pub fn change_device(&mut self, id: &str, change: impl FnOnce(&mut Device)) {
        let Some(device) = self.devices.iter_mut().find(|device| device.id == id) else {
            return;
        };
        let before = device.clone();
        change(device);
        let changed = *device != before;
        let left = !before.shares().is_subset(&device.shares());
        if changed {
            self.write_devices();
        }
        if left {
            self.out_of_step();
        }
    }

    pub fn drop_device(&mut self, id: &str) {
        self.devices.retain(|device| device.id != id);
        self.write_devices();
        self.out_of_step();
    }

    fn write_devices(&mut self) {
        if !self.ephemeral {
            let result = write_vault(self.devices_locked, storage::DEVICES_ENC, &self.devices);
            self.note_save(&result);
        }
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

    pub fn change_nudges(&mut self, change: impl FnOnce(&mut Nudges)) {
        let before = self.nudges.clone();
        change(&mut self.nudges);
        if self.nudges != before && !self.ephemeral {
            let result = write_vault(false, storage::NUDGES_ENC, std::slice::from_ref(&self.nudges));
            self.note_save(&result);
        }
    }

    pub fn change_ahead(&mut self, change: impl FnOnce(&mut Ahead)) {
        let before = self.ahead.clone();
        change(&mut self.ahead);
        if self.ahead != before && !self.ephemeral {
            let result = write_vault(false, storage::AHEAD_ENC, std::slice::from_ref(&self.ahead));
            self.note_save(&result);
        }
    }

    pub fn save_memories(&mut self) -> Result<(), String> {
        self.change_ahead(Ahead::forget_ideas);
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

    pub fn upsert_session(&mut self, mut session: ChatSession) {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == session.id) {
            let known = self.sessions.remove(pos);
            session.pinned = known.pinned;
            session.folder = known.folder;
            session.off = known.off;
            session.named = known.named;
            if known.named {
                session.title = known.title;
            }
        }
        self.sessions.insert(0, session);
        self.drop_oldest();
        self.save_sessions();
    }

    fn drop_oldest(&mut self) {
        let mut loose = 0;
        self.sessions.retain(|session| {
            loose += usize::from(!session.kept());
            session.kept() || loose <= KEPT_CHATS
        });
    }

    fn change_session(&mut self, id: &str, change: impl FnOnce(&mut ChatSession)) {
        if let Some(session) = self.sessions.iter_mut().find(|session| session.id == id) {
            change(session);
            self.save_sessions();
        }
    }

    pub fn rename_session(&mut self, id: &str, text: &str) {
        if let Some(name) = name(text) {
            self.change_session(id, |session| {
                session.title = name;
                session.named = true;
            });
        }
    }

    pub fn pin_session(&mut self, id: &str, pinned: bool) {
        self.change_session(id, |session| session.pinned = pinned);
    }

    pub fn file_session(&mut self, id: &str, folder: Option<&str>) {
        let folder = folder.and_then(name);
        let folder = folder.map(|wanted| self.known_folder(wanted, None));
        self.change_session(id, |session| session.folder = folder);
    }

    pub fn folders(&self) -> Vec<String> {
        let filed = self.sessions.iter().filter_map(|session| session.folder.clone());
        let mut found: Vec<String> = filed.chain(self.projects.iter().map(|project| project.name.clone())).collect();
        found.sort_by_key(|folder| folder.to_lowercase());
        found.dedup();
        found
    }

    fn known_folder(&self, wanted: String, except: Option<&str>) -> String {
        let known = self.folders().into_iter().filter(|known| Some(known.as_str()) != except);
        known.into_iter().find(|known| known.to_lowercase() == wanted.to_lowercase()).unwrap_or(wanted)
    }

    pub fn project(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|project| project.name == name)
    }

    pub fn add_project(&mut self, wanted: &str) -> Option<String> {
        let name = self.known_folder(name(wanted)?, None);
        if self.project(&name).is_none() {
            self.change_project(&name, |_| ());
        }
        Some(name)
    }

    pub fn change_project<T>(&mut self, name: &str, change: impl FnOnce(&mut Project) -> T) -> T {
        let known = self.projects.iter().position(|project| project.name == name);
        let at = known.unwrap_or_else(|| {
            self.projects.push(Project::new(name));
            self.projects.len() - 1
        });
        let before = known.map(|at| self.projects[at].clone());
        let outcome = change(&mut self.projects[at]);
        if before.as_ref() != Some(&self.projects[at]) {
            self.projects[at].updated_at = chrono::Utc::now().timestamp();
            self.write_projects();
        }
        outcome
    }

    pub fn add_projects(&mut self, found: Vec<Project>) -> usize {
        let mut added = 0;
        for one in found {
            let same = |known: &Project| known.id == one.id || known.name.to_lowercase() == one.name.to_lowercase();
            match self.projects.iter_mut().find(|known| same(known)) {
                Some(known) => {
                    let before = known.clone();
                    known.absorb(one);
                    added += usize::from(*known != before);
                }
                None => {
                    self.projects.push(one);
                    added += 1;
                }
            }
        }
        if added > 0 {
            self.write_projects();
        }
        added
    }

    pub fn keep_meeting(&mut self, meeting: Option<Meeting>) {
        if !self.ephemeral {
            let result = write_vault(false, storage::TAKING_ENC, meeting.as_slice());
            self.note_save(&result);
        }
    }

    fn write_projects(&mut self) {
        if !self.ephemeral {
            let result = write_vault(self.projects_locked, storage::PROJECTS_ENC, &self.projects);
            self.note_save(&result);
        }
    }

    pub fn change_folder(&mut self, from: &str, to: Option<&str>) -> Option<String> {
        let to = to.and_then(name).map(|wanted| self.known_folder(wanted, Some(from)));
        if to.as_deref() == Some(from) {
            return to;
        }
        if let Some(at) = self.projects.iter().position(|project| project.name == from) {
            let moved = self.projects.remove(at);
            let id = moved.id.clone();
            if let Some(to) = &to {
                match self.projects.iter_mut().find(|project| project.name == *to) {
                    Some(known) => known.absorb(moved),
                    None => self.projects.push(Project { name: to.clone(), updated_at: chrono::Utc::now().timestamp(), ..moved }),
                }
            }
            if self.projects.iter().all(|project| project.id != id) {
                self.bury(Kind::Project, &id);
            }
            self.write_projects();
        }
        for session in &mut self.sessions {
            if session.folder.as_deref() == Some(from) {
                session.folder.clone_from(&to);
            }
        }
        self.save_sessions();
        to
    }

    pub fn amend_reply(&mut self, session: &str, id: u64, amend: impl FnOnce(&mut SavedMessage)) {
        let found = self.sessions.iter_mut().find(|s| s.id == session).and_then(|s| {
            let aside = s.aside.iter_mut().map(|aside| &mut aside.message);
            s.messages.iter_mut().chain(aside).find(|m| m.id == id && !m.user)
        });
        if let Some(message) = found {
            amend(message);
            self.save_sessions();
        }
    }

    pub fn delete_session(&mut self, id: &str) {
        self.take_session(id);
        self.clear_bench(id);
    }

    pub fn clear_bench(&self, id: &str) {
        if !self.ephemeral {
            let chat = id.to_string();
            std::thread::spawn(move || crate::bench::clear(&chat));
        }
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

    pub fn helper_model(&self) -> Option<ModelInfo> {
        let id = self.settings.helper_model.as_ref()?;
        let ready = self.model_status.get(id) == Some(&ModelStatus::Downloaded);
        (ready && self.settings.active_model.as_ref() != Some(id)).then(|| self.find_model(id))?
    }

    pub fn find_model(&self, id: &ModelId) -> Option<ModelInfo> {
        self.catalog.iter().find(|m| &m.id == id).cloned().or_else(|| self.cloud_info(id))
    }
}

pub type SharedState = Arc<RwLock<OrrynState>>;

pub fn shared_state() -> SharedState {
    static SHARED: std::sync::OnceLock<SharedState> = std::sync::OnceLock::new();
    SHARED
        .get_or_init(|| Arc::new(RwLock::new(OrrynState::load())))
        .clone()
}

pub fn saved_settings() -> Option<AppSettings> {
    load_json("settings.json")
}

pub(crate) fn load_json<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    let path = paths::data_dir().join(name);
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn save_json<T: Serialize>(name: &str, value: &T) -> Result<(), String> {
    let path = paths::data_dir().join(name);
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    storage::write_atomic(&path, &bytes).map_err(|e| e.to_string())
}

pub fn pictures(session: &ChatSession) -> impl Iterator<Item = &Picture> {
    session
        .every_message()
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

pub fn refresh_skills(state: &SharedState) {
    if state.read().ephemeral {
        return;
    }
    let mut found = crate::skills::all();
    served::join(&mut found, &state.read().servers);
    if state.read().skills != found {
        state.write().skills = found;
    }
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
