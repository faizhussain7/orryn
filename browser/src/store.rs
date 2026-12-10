use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

const HISTORY_LIMIT: usize = 500;

pub const TRACKERS: &[&str] = &[
    "adnxs.com",
    "adservice.google.com",
    "ads-twitter.com",
    "adsrvr.org",
    "amazon-adsystem.com",
    "analytics.tiktok.com",
    "clarity.ms",
    "connect.facebook.net",
    "criteo.com",
    "criteo.net",
    "doubleclick.net",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "googletagservices.com",
    "hotjar.com",
    "mixpanel.com",
    "moatads.com",
    "outbrain.com",
    "pubmatic.com",
    "quantserve.com",
    "rubiconproject.com",
    "scorecardresearch.com",
    "segment.io",
    "taboola.com",
];

#[derive(Clone, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    pub url: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub search: String,
    pub home: String,
    pub zoom: u32,
    pub theme: String,
    pub desktop_site: bool,
    pub save_history: bool,
    pub block_trackers: bool,
    pub restore_tabs: bool,
    pub clear_on_exit: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            search: "duckduckgo".into(),
            home: String::new(),
            zoom: 100,
            theme: "system".into(),
            desktop_site: false,
            save_history: true,
            block_trackers: true,
            restore_tabs: true,
            clear_on_exit: false,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub settings: Settings,
    pub bookmarks: Vec<Page>,
    pub history: Vec<Page>,
    pub tabs: Vec<String>,
}

pub struct Store {
    pub data: Data,
    file: PathBuf,
    private: bool,
}

impl Store {
    pub fn open(folder: &Path, private: bool) -> Self {
        let file = folder.join("browser.json");
        let mut data: Data = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if private {
            data.history.clear();
            data.tabs.clear();
        }
        Self {
            data,
            file,
            private,
        }
    }

    pub fn save(&self) {
        if self.private {
            return;
        }
        if let Ok(bytes) = serde_json::to_vec(&self.data) {
            let draft = self.file.with_extension("new");
            if std::fs::write(&draft, bytes).is_ok() {
                let _ = std::fs::rename(draft, &self.file);
            }
        }
    }

    pub fn visit(&mut self, page: Page) {
        if self.private || !self.data.settings.save_history || !web(&page.url) {
            return;
        }
        self.data.history.retain(|old| old.url != page.url);
        self.data.history.insert(0, page);
        self.data.history.truncate(HISTORY_LIMIT);
        self.save();
    }

    pub fn unvisit(&mut self, url: &str) {
        self.data.history.retain(|old| old.url != url);
        self.save();
    }

    pub fn bookmarked(&self, url: &str) -> bool {
        self.data.bookmarks.iter().any(|page| page.url == url)
    }

    pub fn toggle_bookmark(&mut self, page: Page) {
        if self.bookmarked(&page.url) {
            self.data.bookmarks.retain(|old| old.url != page.url);
        } else if web(&page.url) {
            self.data.bookmarks.insert(0, page);
        }
        self.save();
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let settings = &mut self.data.settings;
        match key {
            "search" => settings.search = value.to_string(),
            "home" => settings.home = value.trim().to_string(),
            "zoom" => {
                settings.zoom = value.parse().unwrap_or(100).clamp(50, 250);
            }
            "theme" => settings.theme = value.to_string(),
            "desktop_site" => settings.desktop_site = value == "true",
            "save_history" => settings.save_history = value == "true",
            "block_trackers" => settings.block_trackers = value == "true",
            "restore_tabs" => settings.restore_tabs = value == "true",
            "clear_on_exit" => settings.clear_on_exit = value == "true",
            _ => return,
        }
        self.save();
    }

    pub fn address(&self, typed: &str) -> Url {
        let typed = typed.trim();
        if (web(typed) || typed.starts_with("about:") || typed.starts_with("data:"))
            && let Ok(url) = Url::parse(typed)
        {
            return url;
        }
        let host = typed.split('/').next().unwrap_or_default();
        if !typed.contains(char::is_whitespace)
            && (host.contains('.') || host.starts_with("localhost"))
            && let Ok(url) = Url::parse(&format!("https://{typed}"))
        {
            return url;
        }
        let engine = match self.data.settings.search.as_str() {
            "google" => "https://www.google.com/search",
            "bing" => "https://www.bing.com/search",
            "brave" => "https://search.brave.com/search",
            _ => "https://duckduckgo.com/",
        };
        let mut url = Url::parse(engine).expect("search address");
        url.query_pairs_mut().append_pair("q", typed);
        url
    }
}

pub fn web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}
