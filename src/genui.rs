use serde::{Deserialize, Serialize};

use crate::files::{Differs, Saved};
use crate::tools::DevicePerm;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NativeAction {
    GrantPermission(DevicePerm),
    GrantAllPermissions,
    CreateCalendarEvent {
        title: String,
        start_ms: i64,
        end_ms: i64,
        location: String,
        notes: String,
    },
    TriggerReminder {
        title: String,
        body: String,
        #[serde(default)]
        design: Option<Box<crate::notify::Design>>,
    },
    OpenUrl(String),
    ShareText(String),
    RunCommand(String),
    WriteFile {
        path: String,
        text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GenUiAction {
    ToggleCheck(String),
    SelectTab(String, usize),
    CopyText(String),
    SaveMemory(String),
    SendPrompt(String),
    Undo(Vec<Saved>),
    Redo(Vec<Saved>),
    StopCommand(String),
    KeepTrial {
        name: String,
        picked: Vec<String>,
    },
    ClearTrial {
        name: String,
        from: String,
    },
    OpenUrl(String),
    OpenFile {
        path: String,
        on: String,
    },
    OpenFolder(String),
    #[cfg(any(target_os = "android", target_os = "ios"))]
    SendFile(String),
    KeepFile {
        path: String,
    },
    ViewPictures(Vec<Picture>, usize),
    SetValue(String, String),
    DialPhone(String),
    SendSms(String, String),
    SendEmail(String, String, String),
    ShareText(String),
    GrantPermission(DevicePerm),
    GrantAllPermissions,
    RunCommand(String),
    WriteFile {
        path: String,
        text: String,
    },
    CreateCalendarEvent {
        title: String,
        start_ms: i64,
        end_ms: i64,
        location: String,
        notes: String,
    },
    TriggerReminder {
        title: String,
        body: String,
        #[serde(default)]
        design: Option<Box<crate::notify::Design>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceItem {
    pub title: String,
    pub domain: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricItem {
    pub label: String,
    pub value: String,
    pub hint: Option<String>,
    pub accent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub id: String,
    pub label: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartBar {
    pub label: String,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineStep {
    pub title: String,
    pub detail: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressItem {
    pub label: String,
    pub percent: f32,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionChip {
    pub id: String,
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Picture {
    pub id: String,
    pub title: String,
    pub page_url: String,
    #[serde(skip)]
    pub bytes: std::sync::Arc<[u8]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiBlock {
    Gallery {
        title: String,
        items: Vec<Picture>,
    },
    Sources {
        query: String,
        items: Vec<SourceItem>,
    },
    Metrics {
        title: String,
        items: Vec<MetricItem>,
    },
    Chart {
        title: String,
        unit: String,
        bars: Vec<ChartBar>,
    },
    Table {
        title: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Timeline {
        title: String,
        steps: Vec<TimelineStep>,
    },
    Progress {
        title: String,
        items: Vec<ProgressItem>,
    },
    Checklist {
        title: String,
        items: Vec<ChecklistItem>,
    },
    KeyValue {
        title: String,
        rows: Vec<(String, String)>,
    },
    Files {
        title: String,
        rows: Vec<(String, String)>,
    },
    ActionCard {
        title: String,
        subtitle: Option<String>,
        badge: Option<String>,
        fields: Vec<(String, String)>,
        primary_label: String,
        primary_prompt: Option<String>,
        copy_payload: Option<String>,
        save_memory: Option<String>,
        native_action: Option<NativeAction>,
    },
    Plan {
        steps: Vec<String>,
        done: usize,
    },
    Saved {
        path: String,
        written: String,
        before: Option<String>,
    },
    Changed {
        command: String,
        files: Vec<Saved>,
        #[serde(default)]
        left: usize,
    },
    Job {
        key: String,
        command: String,
    },
    Trial {
        name: String,
        from: String,
        files: Vec<Differs>,
        #[serde(default)]
        over: bool,
    },
    Suggestions {
        items: Vec<SuggestionChip>,
    },
    App(Box<crate::mcp::view::Shown>),
    Contact {
        name: String,
        role: Option<String>,
        phone: Option<String>,
        email: Option<String>,
    },
    Schedule {
        title: String,
        when: String,
        location: Option<String>,
        notes: Option<String>,
    },
}

impl UiBlock {
    pub fn undoes(&self) -> Vec<Saved> {
        match self {
            Self::Saved { path, written, before } => {
                vec![Saved { path: path.clone(), written: written.clone(), before: before.clone(), from: None }]
            }
            Self::Changed { files, .. } => files.clone(),
            _ => Vec::new(),
        }
    }

    pub fn is_evidence(&self) -> bool {
        matches!(
            self,
            Self::Metrics { .. }
                | Self::Chart { .. }
                | Self::Table { .. }
                | Self::Timeline { .. }
                | Self::Progress { .. }
                | Self::Checklist { .. }
                | Self::KeyValue { .. }
                | Self::Files { .. }
        )
    }
}
