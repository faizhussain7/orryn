use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::agent::Wake;
use crate::device::human_bytes;
use crate::models::{
    CatalogPage, CatalogQuery, CatalogSort, DownloadProgress, Handle, ModelCategory, ModelId,
    ModelInfo, ModelSeries, ModelStatus, ModelVariant, check_supported, dedupe_key, download_model,
    fetch_catalog_page, fetch_repo_variants, local_path, query_catalog, remove_local_files,
};
use crate::notify;
use crate::state::SharedState;

enum Event {
    Page {
        replace: bool,
        persist: bool,
        result: Result<CatalogPage, String>,
    },
    Variants {
        repo: String,
        result: Result<Vec<ModelVariant>, String>,
    },
    Downloaded {
        id: ModelId,
        result: Result<(), String>,
    },
    Imported(Result<String, String>),
}

struct Download {
    info: ModelInfo,
    handle: Handle,
    sampled: Instant,
    sampled_bytes: u64,
    speed: f64,
    last_report: Instant,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    _awake: Option<rune::KeepAwakeGuard>,
}

pub struct Library {
    pub series: ModelSeries,
    pub category: ModelCategory,
    pub sort: CatalogSort,
    pub saved_only: bool,
    pub search: String,
    pub next_page: Option<String>,
    pub loading_more: bool,
    pub variants_repo: Option<String>,
    pub variants: Vec<ModelVariant>,
    pub variants_loading: bool,
    pub variants_error: Option<String>,
    pub status: String,
    pub synced_once: bool,
    downloads: Vec<Download>,
    queue: Vec<ModelInfo>,
    wake: Option<Wake>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl Default for Library {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            series: ModelSeries::All,
            category: ModelCategory::All,
            sort: CatalogSort::Downloads,
            saved_only: false,
            search: String::new(),
            next_page: None,
            loading_more: false,
            variants_repo: None,
            variants: Vec::new(),
            variants_loading: false,
            variants_error: None,
            status: String::new(),
            synced_once: false,
            downloads: Vec::new(),
            queue: Vec::new(),
            wake: None,
            tx,
            rx,
        }
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(f);
}

impl Library {
    pub fn query(&self, state: &SharedState) -> CatalogQuery {
        CatalogQuery {
            fit: state.read().settings.filter(),
            series: self.series,
            category: self.category,
            saved_only: self.saved_only,
        }
    }

    pub fn filtered(&self, state: &SharedState) -> Vec<ModelInfo> {
        let query = self.query(state);
        let guard = state.read();
        query_catalog(&guard.catalog, &guard.model_status, query)
    }

    pub fn downloading(&self) -> Option<&ModelId> {
        self.downloads.first().map(|d| &d.info.id)
    }

    pub fn active_downloads(&self) -> usize {
        self.downloads.len()
    }

    pub fn queued_downloads(&self) -> usize {
        self.queue.len()
    }

    pub fn refresh(&mut self, state: &SharedState, wake: Wake) {
        let device = {
            let mut guard = state.write();
            if guard.catalog_loading {
                return;
            }
            guard.catalog_loading = true;
            guard.catalog_error = None;
            guard.device.clone()
        };
        self.synced_once = true;
        self.next_page = None;
        let search = self.search.clone();
        let sort = self.sort;
        self.status = if search.is_empty() {
            "Syncing…".into()
        } else {
            format!("Searching \"{search}\"…")
        };
        let persist = search.is_empty() && sort == CatalogSort::Downloads;
        let tx = self.tx.clone();
        spawn("orryn-catalog", move || {
            let result = fetch_catalog_page(&device, &search, sort, None);
            let _ = tx.send(Event::Page {
                replace: true,
                persist,
                result,
            });
            wake();
        });
    }

    pub fn load_more(&mut self, state: &SharedState, wake: Wake) {
        if self.loading_more {
            return;
        }
        let Some(url) = self.next_page.clone() else {
            return;
        };
        self.loading_more = true;
        let device = state.read().device.clone();
        let (search, sort, tx) = (self.search.clone(), self.sort, self.tx.clone());
        spawn("orryn-catalog", move || {
            let result = fetch_catalog_page(&device, &search, sort, Some(&url));
            let _ = tx.send(Event::Page {
                replace: false,
                persist: false,
                result,
            });
            wake();
        });
    }

    pub fn load_variants(&mut self, model: &ModelInfo, state: &SharedState, wake: Wake) {
        if self.variants_repo.as_deref() == Some(model.repo.as_str()) && !self.variants.is_empty() {
            return;
        }
        let device = state.read().device.clone();
        let repo = model.repo.clone();
        let base = model.clone();
        self.variants_repo = Some(repo.clone());
        self.variants.clear();
        self.variants_loading = true;
        self.variants_error = None;
        let tx = self.tx.clone();
        spawn("orryn-variants", move || {
            let result = fetch_repo_variants(&repo, &base, &device);
            let _ = tx.send(Event::Variants { repo, result });
            wake();
        });
    }

    pub fn start_download(&mut self, info: ModelInfo, state: &SharedState, wake: Wake) {
        if self.downloads.iter().any(|d| d.info.id == info.id)
            || self.queue.iter().any(|m| m.id == info.id)
        {
            return;
        }
        if !info.compatible {
            self.status = format!("Too large · needs {}", info.size_label);
            return;
        }
        self.wake = Some(wake);
        {
            let mut guard = state.write();
            guard.upsert_model(info.clone());
            guard
                .model_status
                .insert(info.id.clone(), ModelStatus::Queued);
            guard.save_catalog_cache();
        }
        self.status = format!("Queued {}", info.name);
        self.queue.push(info);
        self.pump(state);
    }

    fn pump(&mut self, state: &SharedState) {
        let slots = state.read().settings.download_parallel.max(1);
        while self.downloads.len() < slots && !self.queue.is_empty() {
            let info = self.queue.remove(0);
            self.launch(info, state);
        }
    }

    fn launch(&mut self, info: ModelInfo, state: &SharedState) {
        let Some(wake) = self.wake.clone() else {
            return;
        };
        let handle = Handle::default();
        {
            let mut guard = state.write();
            guard
                .model_status
                .insert(info.id.clone(), ModelStatus::Downloading);
            guard.downloads.insert(
                info.id.clone(),
                progress(&info.id, 0, info.size_bytes.unwrap_or(0), 0),
            );
        }
        self.status = format!("Downloading {}", info.name);
        notify::download_progress(
            &info.name,
            0,
            true,
            &format!("Connecting · {}", info.size_label),
        );
        self.downloads.push(Download {
            info: info.clone(),
            handle: handle.clone(),
            sampled: Instant::now(),
            sampled_bytes: 0,
            speed: 0.0,
            last_report: Instant::now(),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            _awake: rune::KeepAwakeGuard::system("Downloading a model").ok(),
        });
        let tx = self.tx.clone();
        spawn("orryn-dl", move || {
            let result = check_supported(&info.repo)
                .and_then(|()| download_model(&info, &handle))
                .map(|_| ());
            let _ = tx.send(Event::Downloaded {
                id: info.id,
                result,
            });
            wake();
        });
    }

    fn unqueue(&mut self, id: &ModelId, state: &SharedState) -> bool {
        let before = self.queue.len();
        self.queue.retain(|m| &m.id != id);
        let removed = self.queue.len() != before;
        if removed {
            let mut guard = state.write();
            guard
                .model_status
                .insert(id.clone(), ModelStatus::Available);
            guard.reindex_local_models();
        }
        removed
    }

    pub fn pause_download(&mut self, id: &ModelId, state: &SharedState) {
        if self.unqueue(id, state) {
            return;
        }
        if let Some(download) = self.downloads.iter().find(|d| &d.info.id == id) {
            download.handle.keep.store(true, Ordering::Relaxed);
            download.handle.stop.store(true, Ordering::Relaxed);
            self.status = "Pausing…".into();
        }
    }

    pub fn cancel_download(&mut self, id: &ModelId, state: &SharedState) {
        if let Some(download) = self.downloads.iter().find(|d| &d.info.id == id) {
            download.handle.keep.store(false, Ordering::Relaxed);
            download.handle.stop.store(true, Ordering::Relaxed);
            self.status = "Stopping…".into();
            return;
        }
        self.unqueue(id, state);
        let Some(info) = state.read().find_model(id) else {
            return;
        };
        if local_path(&info).exists() {
            return;
        }
        remove_local_files(&info);
        let mut guard = state.write();
        guard.refresh_device();
        guard.reindex_local_models();
        self.status = "Download removed".into();
    }

    pub fn resume_paused(&mut self, state: &SharedState, wake: &Wake) {
        let paused: Vec<ModelInfo> = {
            let guard = state.read();
            guard
                .catalog
                .iter()
                .filter(|m| guard.model_status.get(&m.id) == Some(&ModelStatus::Paused))
                .cloned()
                .collect()
        };
        for info in paused {
            self.start_download(info, state, wake.clone());
        }
    }

    pub fn import(&mut self, path: std::path::PathBuf, wake: Wake) {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.saved_only = true;
        self.status = format!("Adding {name}…");
        let tx = self.tx.clone();
        spawn("orryn-import", move || {
            let _ = tx.send(Event::Imported(crate::models::import_file(&path)));
            wake();
        });
    }

    pub fn activate(&mut self, id: ModelId, state: &SharedState) {
        let mut guard = state.write();
        guard.settings.active_model = Some(id);
        guard.sync_engine_label();
        guard.save_settings();
        self.status = guard.engine_label.clone();
        drop(guard);
        crate::agent::prepare(state);
    }

    pub fn delete_local(&mut self, id: &ModelId, state: &SharedState) {
        let Some(info) = state.read().find_model(id) else {
            return;
        };
        crate::llm::unload_cached_model(Some(&local_path(&info)));
        let (removed, freed) = remove_local_files(&info);
        let key = dedupe_key(&info);
        let mut guard = state.write();
        let same: Vec<ModelId> = guard
            .catalog
            .iter()
            .filter(|m| &m.id == id || dedupe_key(m) == key)
            .map(|m| m.id.clone())
            .collect();
        for other in &same {
            guard
                .model_status
                .insert(other.clone(), ModelStatus::Available);
            guard.downloads.remove(other);
            guard.settings.tool_ratings.remove(other);
            if guard.settings.active_model.as_ref() == Some(other) {
                guard.settings.active_model = None;
            }
        }
        guard.refresh_device();
        guard.reindex_local_models();
        guard.sync_engine_label();
        guard.save_settings();
        guard.save_catalog_cache();
        self.status = if freed > 0 {
            format!("Deleted {} · freed {}", info.name, human_bytes(freed))
        } else if removed > 0 {
            format!("Deleted {}", info.name)
        } else {
            format!("Removed {} from saved", info.name)
        };
    }

    pub fn sync(&mut self, state: &SharedState) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            changed = true;
            self.handle(event, state);
        }
        self.pump(state);
        changed | self.report_progress(state)
    }

    fn handle(&mut self, event: Event, state: &SharedState) {
        match event {
            Event::Page {
                replace,
                persist,
                result,
            } => {
                if !replace {
                    self.loading_more = false;
                }
                match result {
                    Ok(page) => {
                        let count = page.models.len();
                        self.next_page = page.next_url;
                        let mut guard = state.write();
                        guard.merge_catalog_page(page.models, replace, persist);
                        if replace {
                            guard.catalog_loading = false;
                            self.status = format!("{count} fetched");
                        } else {
                            self.status = format!("+{count} more loaded");
                        }
                    }
                    Err(err) if replace => {
                        let mut guard = state.write();
                        guard.catalog_loading = false;
                        guard.catalog_error = Some(err);
                        self.synced_once = false;
                        self.status = "Showing saved list".into();
                    }
                    Err(err) => self.status = format!("Couldn't load more · {err}"),
                }
            }
            Event::Variants { repo, result } => {
                if self.variants_repo.as_ref() == Some(&repo) {
                    self.variants_loading = false;
                    match result {
                        Ok(variants) => self.variants = variants,
                        Err(err) => self.variants_error = Some(err),
                    }
                }
            }
            Event::Downloaded { id, result } => self.finish_download(id, result, state),
            Event::Imported(Ok(file)) => {
                let mut guard = state.write();
                guard.reindex_local_models();
                let found = guard
                    .catalog
                    .iter()
                    .find(|m| crate::models::safe_filename(&m.filename) == file)
                    .map(|m| m.id.clone());
                if let Some(id) = found {
                    guard.settings.active_model = Some(id);
                }
                guard.refresh_device();
                guard.sync_engine_label();
                guard.save_settings();
                guard.save_catalog_cache();
                self.status = format!("Added {file}");
            }
            Event::Imported(Err(err)) => self.status = err,
        }
    }

    fn finish_download(&mut self, id: ModelId, result: Result<(), String>, state: &SharedState) {
        let Some(index) = self.downloads.iter().position(|d| d.info.id == id) else {
            return;
        };
        let download = self.downloads.remove(index);
        let name = download.info.name.clone();
        if self.downloads.is_empty() {
            notify::clear_progress();
        }
        let mut guard = state.write();
        let alerts = guard.settings.notify_on_model_ready;
        match result {
            Ok(()) => {
                guard
                    .model_status
                    .insert(id.clone(), ModelStatus::Downloaded);
                guard.downloads.remove(&id);
                guard.settings.active_model = Some(id);
                guard.refresh_device();
                guard.sync_engine_label();
                guard.save_settings();
                guard.save_catalog_cache();
                self.status = format!("{name} ready");
                if alerts {
                    notify::model_ready(
                        &name,
                        &format!(
                            "{} saved on device. Ready to chat offline.",
                            download.info.size_label
                        ),
                    );
                }
            }
            Err(err) => {
                let cancelled = err == "Cancelled" || download.handle.stop.load(Ordering::Relaxed);
                let paused = cancelled && download.handle.keep.load(Ordering::Relaxed);
                let status = if cancelled {
                    ModelStatus::Available
                } else {
                    ModelStatus::Failed
                };
                guard.model_status.insert(id.clone(), status);
                guard.downloads.remove(&id);
                guard.refresh_device();
                if paused {
                    guard.reindex_local_models();
                    self.status = format!("Paused {name}");
                } else if cancelled {
                    self.status = "Download cancelled".into();
                    if alerts {
                        notify::download_cancelled(&name);
                    }
                } else {
                    if alerts {
                        notify::download_failed(&name, &err);
                    }
                    self.status = err;
                }
            }
        }
    }

    fn report_progress(&mut self, state: &SharedState) -> bool {
        for (index, download) in self.downloads.iter_mut().enumerate() {
            download.report(state, index == 0);
        }
        !self.downloads.is_empty()
    }
}

impl Download {
    fn report(&mut self, state: &SharedState, announce: bool) {
        let download = self;
        let done = download.handle.downloaded.load(Ordering::Relaxed);
        let total = download.handle.total.load(Ordering::Relaxed);
        let elapsed = download.sampled.elapsed().as_secs_f64();
        if download.sampled_bytes == 0 {
            download.sampled_bytes = done;
            download.sampled = Instant::now();
        } else if elapsed >= 1.0 {
            let rate = done.saturating_sub(download.sampled_bytes) as f64 / elapsed;
            download.speed = if download.speed > 0.0 {
                download.speed * 0.6 + rate * 0.4
            } else {
                rate
            };
            download.sampled_bytes = done;
            download.sampled = Instant::now();
        }
        let speed = download.speed as u64;
        let waiting = download.handle.waiting.load(Ordering::Relaxed);
        let mut current = progress(&download.info.id, done, total, speed);
        current.waiting = waiting;
        current.connections = download.handle.connections.load(Ordering::Relaxed);
        state
            .write()
            .downloads
            .insert(download.info.id.clone(), current);

        if announce && download.last_report.elapsed() >= Duration::from_millis(450) {
            download.last_report = Instant::now();
            let percent = progress(&download.info.id, done, total, speed).percent();
            let rate = if speed > 0 {
                format!(" · {}/s", human_bytes(speed))
            } else {
                String::new()
            };
            let detail = if waiting {
                "Waiting for connection".to_string()
            } else if total == 0 {
                format!("{}{rate}", human_bytes(done))
            } else {
                format!("{} / {}{rate}", human_bytes(done), human_bytes(total))
            };
            notify::download_progress(&download.info.name, percent, total == 0, &detail);
        }
    }
}

fn progress(id: &ModelId, downloaded: u64, total: u64, speed_bps: u64) -> DownloadProgress {
    DownloadProgress {
        model: id.clone(),
        downloaded,
        total,
        done: false,
        error: None,
        speed_bps,
        cancelled: false,
        waiting: false,
        connections: 0,
    }
}
