use crate::tools::DevicePerm;
use crate::web::WebResult;

#[derive(Debug, Clone)]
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
    },
    OpenUrl(String),
    ShareText(String),
}

#[derive(Debug, Clone)]
pub enum GenUiAction {
    ToggleCheck(String),
    SelectTab(String, usize),
    CopyText(String),
    SaveMemory(String),
    SendPrompt(String),
    OpenUrl(String),
    ViewPictures(Vec<Picture>, usize),
    SetValue(String, String),
    DialPhone(String),
    SendSms(String, String),
    SendEmail(String, String, String),
    ShareText(String),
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
    },
}

#[derive(Debug, Clone)]
pub struct SourceItem {
    pub title: String,
    pub domain: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone)]
pub struct MetricItem {
    pub label: String,
    pub value: String,
    pub hint: Option<String>,
    pub accent: bool,
}

#[derive(Debug, Clone)]
pub struct ChecklistItem {
    pub id: String,
    pub label: String,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct ChartBar {
    pub label: String,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub struct TimelineStep {
    pub title: String,
    pub detail: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct ProgressItem {
    pub label: String,
    pub percent: f32,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SuggestionChip {
    pub id: String,
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub title: String,
    pub page_url: String,
    pub bytes: std::sync::Arc<[u8]>,
}

#[derive(Debug, Clone)]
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
    Suggestions {
        items: Vec<SuggestionChip>,
    },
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
    pub fn from_web_results(query: &str, results: &[WebResult]) -> Self {
        Self::Sources {
            query: query.to_string(),
            items: results
                .iter()
                .map(|r| SourceItem {
                    title: r.title.clone(),
                    domain: r.domain.clone(),
                    url: r.url.clone(),
                    snippet: r.snippet.clone(),
                })
                .collect(),
        }
    }
}
