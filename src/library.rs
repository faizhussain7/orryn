use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crate::agent::Wake;
use crate::device::human_bytes;
use crate::models::{
    CatalogPage, CatalogQuery, CatalogSort, DownloadProgress, ModelCategory, ModelId, ModelInfo,
    ModelSeries, ModelStatus, ModelVariant, dedupe_key, download_model, fetch_catalog_page,
    fetch_repo_variants, local_path, query_catalog, remove_local_files,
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
}

struct Download {
    info: ModelInfo,
    downloaded: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
    started: Instant,
    last_report: Instant,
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
    download: Option<Download>,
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
            download: None,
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
        self.download.as_ref().map(|d| &d.info.id)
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
        if self.download.is_some() {
            self.status = "Another download is running".into();
            return;
        }
        if !info.compatible {
            self.status = format!("Too large · needs {}", info.size_label);
            return;
        }
        let download = Download {
            info: info.clone(),
            downloaded: Arc::default(),
            total: Arc::default(),
            cancel: Arc::default(),
            waiting: Arc::default(),
            started: Instant::now(),
            last_report: Instant::now(),
        };
        {
            let mut guard = state.write();
            guard.upsert_model(info.clone());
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

        let (downloaded, total, cancel) = (
            download.downloaded.clone(),
            download.total.clone(),
            download.cancel.clone(),
        );
        let tx = self.tx.clone();
        let waiting = download.waiting.clone();
        spawn("orryn-dl", move || {
            let result = download_model(&info, downloaded, total, cancel, &waiting).map(|_| ());
            let _ = tx.send(Event::Downloaded {
                id: info.id,
                result,
            });
            wake();
        });
        self.download = Some(download);
    }

    pub fn cancel_download(&mut self) {
        if let Some(download) = &self.download {
            download.cancel.store(true, Ordering::Relaxed);
            self.status = "Stopping…".into();
            notify::clear_progress();
        }
    }

    pub fn activate(&mut self, id: ModelId, state: &SharedState) {
        let mut guard = state.write();
        guard.settings.active_model = Some(id);
        guard.sync_engine_label();
        guard.save_settings();
        self.status = guard.engine_label.clone();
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
        }
    }

    fn finish_download(&mut self, id: ModelId, result: Result<(), String>, state: &SharedState) {
        let Some(download) = self.download.take_if(|d| d.info.id == id) else {
            return;
        };
        let name = download.info.name.clone();
        notify::clear_progress();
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
                let cancelled = err == "Cancelled" || download.cancel.load(Ordering::Relaxed);
                let status = if cancelled {
                    ModelStatus::Available
                } else {
                    ModelStatus::Failed
                };
                guard.model_status.insert(id.clone(), status);
                guard.downloads.remove(&id);
                if cancelled {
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
        let Some(download) = &mut self.download else {
            return false;
        };
        let done = download.downloaded.load(Ordering::Relaxed);
        let total = download.total.load(Ordering::Relaxed);
        let speed = (done as f64 / download.started.elapsed().as_secs_f64().max(0.2)) as u64;
        let waiting = download.waiting.load(Ordering::Relaxed);
        let mut current = progress(&download.info.id, done, total, speed);
        current.waiting = waiting;
        state
            .write()
            .downloads
            .insert(download.info.id.clone(), current);

        if download.last_report.elapsed() >= Duration::from_millis(450) {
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
        true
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
    }
}
