use serde_json::Value;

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
pub struct CompareColumn {
    pub title: String,
    pub badge: Option<String>,
    pub points: Vec<String>,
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
pub struct TabPanel {
    pub label: String,
    pub body: String,
    pub bullets: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ChoiceItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SuggestionChip {
    pub id: String,
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone)]
pub enum UiBlock {
    Image {
        title: String,
        page_url: String,
        bytes: std::sync::Arc<[u8]>,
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
    Insight {
        title: String,
        body: Option<String>,
        metrics: Vec<MetricItem>,
        series_name: String,
        points: Vec<ChartBar>,
        follow_up: Option<String>,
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
    Tabs {
        id: String,
        title: String,
        tabs: Vec<TabPanel>,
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
    Choice {
        id: String,
        label: String,
        options: Vec<ChoiceItem>,
    },
    Suggestions {
        items: Vec<SuggestionChip>,
    },
    Code {
        language: String,
        code: String,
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
    Comparison {
        title: String,
        columns: Vec<CompareColumn>,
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

pub fn parse_structured_envelope(raw: &str, scope_id: u64) -> Option<(String, Vec<UiBlock>)> {
    let trimmed = raw.trim();
    let json_slice = if let Some(s) = trimmed.find('{') {
        if let Some(e) = trimmed.rfind('}') {
            if e > s { &trimmed[s..=e] } else { trimmed }
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let val: Value = serde_json::from_str(json_slice).ok()?;
    let obj = val.as_object()?;
    let summary = obj
        .get("summary")
        .or_else(|| obj.get("intro"))
        .or_else(|| obj.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let mut blocks = Vec::new();
    if let Some(arr) = obj.get("blocks").and_then(|v| v.as_array()) {
        for (idx, item) in arr.iter().enumerate() {
            if let Some(b) = parse_value(item, scope_id, idx) {
                blocks.push(b);
            }
        }
    } else if obj.get("type").is_some()
        && let Some(b) = parse_value(&val, scope_id, 0)
    {
        blocks.push(b);
    }

    if summary.is_empty() && blocks.is_empty() {
        None
    } else {
        Some((summary, blocks))
    }
}

pub fn parse_a2ui_block(raw: &str, scope_id: u64) -> Vec<UiBlock> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        return parse_json_value(&val, scope_id);
    }

    let mut out = Vec::new();
    for (idx, line) in trimmed.lines().enumerate() {
        let l = line.trim();
        if l.starts_with('{')
            && l.ends_with('}')
            && let Ok(val) = serde_json::from_str::<Value>(l)
        {
            out.extend(parse_json_value(&val, scope_id.saturating_add(idx as u64)));
        }
    }
    if !out.is_empty() {
        return out;
    }

    if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end > start
        && let Ok(val) = serde_json::from_str::<Value>(&trimmed[start..=end])
    {
        return parse_json_value(&val, scope_id);
    }

    Vec::new()
}

fn parse_json_value(val: &Value, scope_id: u64) -> Vec<UiBlock> {
    if let Some(arr) = val.as_array() {
        return arr
            .iter()
            .enumerate()
            .filter_map(|(i, v)| parse_value(v, scope_id, i))
            .collect();
    }
    if let Some(blocks) = val.get("blocks").and_then(|v| v.as_array()) {
        return blocks
            .iter()
            .enumerate()
            .filter_map(|(i, v)| parse_value(v, scope_id, i))
            .collect();
    }
    if let Some(components) = val.get("components").and_then(|v| v.as_array()) {
        return parse_v08_components(components, scope_id);
    }
    parse_value(val, scope_id, 0).into_iter().collect()
}

fn parse_v08_components(components: &[Value], scope_id: u64) -> Vec<UiBlock> {
    let mut title = String::new();
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut check_items: Vec<ChecklistItem> = Vec::new();
    let mut button_label: Option<String> = None;

    for (idx, comp) in components.iter().enumerate() {
        let kind = comp
            .get("component")
            .and_then(|c| c.as_object())
            .and_then(|m| m.iter().next());
        let Some((name, body)) = kind else { continue };
        match name.as_str() {
            "Text" => {
                let text = extract_text(body.get("text"));
                if !text.is_empty() {
                    if title.is_empty() {
                        title = text;
                    } else {
                        rows.push(("Note".into(), text));
                    }
                }
            }
            "CheckBox" => {
                let label = extract_text(body.get("label"));
                if !label.is_empty() {
                    check_items.push(ChecklistItem {
                        id: format!("a2ui-{scope_id}-{idx}"),
                        label,
                        done: body.get("value").and_then(|v| v.as_bool()).unwrap_or(false),
                    });
                }
            }
            "Button" => {
                let label = extract_text(body.get("label"));
                if !label.is_empty() {
                    button_label = Some(label);
                }
            }
            _ => {}
        }
    }

    let mut out = Vec::new();
    if !check_items.is_empty() {
        out.push(UiBlock::Checklist {
            title: if title.is_empty() {
                "Checklist".into()
            } else {
                title.clone()
            },
            items: check_items,
        });
    }
    if !rows.is_empty() || button_label.is_some() {
        if let Some(btn) = button_label {
            out.push(UiBlock::ActionCard {
                title: if title.is_empty() {
                    "Action".into()
                } else {
                    title
                },
                subtitle: None,
                badge: Some("GPUI AI".into()),
                fields: rows,
                primary_label: btn.clone(),
                primary_prompt: Some(btn),
                copy_payload: None,
                save_memory: None,
                native_action: None,
            });
        } else {
            out.push(UiBlock::KeyValue {
                title: if title.is_empty() {
                    "Details".into()
                } else {
                    title
                },
                rows,
            });
        }
    }
    out
}

fn extract_text(v: Option<&Value>) -> String {
    let Some(v) = v else { return String::new() };
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(s) = v.get("literalString").and_then(|x| x.as_str()) {
        return s.to_string();
    }
    String::new()
}

fn parse_value(val: &Value, scope_id: u64, seq: usize) -> Option<UiBlock> {
    let ty = val
        .get("type")
        .or_else(|| val.get("kind"))
        .or_else(|| val.get("component"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ty.as_str() {
        "insight" => {
            let title = str_field(val, "title", "Insight");
            let body = opt_str_field(val, "body").or_else(|| opt_str_field(val, "summary"));
            let series_name = str_field(val, "series_name", &str_field(val, "unit", "Series"));
            let follow_up = opt_str_field(val, "follow_up");
            let metrics = parse_metric_items(val.get("metrics").or_else(|| val.get("items")));
            let points = parse_chart_bars(
                val.get("points")
                    .or_else(|| val.get("bars"))
                    .or_else(|| val.get("series")),
            );
            if metrics.is_empty() && points.is_empty() && body.is_none() {
                None
            } else {
                Some(UiBlock::Insight {
                    title,
                    body,
                    metrics,
                    series_name,
                    points,
                    follow_up,
                })
            }
        }
        "chart" | "bar" | "barchart" | "bar_chart" | "line_chart" | "graph" => {
            let title = str_field(val, "title", "Chart");
            let unit = str_field(val, "unit", "");
            let bars = parse_chart_bars(
                val.get("bars")
                    .or_else(|| val.get("items"))
                    .or_else(|| val.get("data"))
                    .or_else(|| val.get("points")),
            );
            if bars.is_empty() {
                None
            } else {
                Some(UiBlock::Chart { title, unit, bars })
            }
        }
        "table" | "grid" | "matrix" | "records_table" => {
            let title = str_field(val, "title", "Table");
            let headers: Vec<String> = val
                .get("headers")
                .or_else(|| val.get("columns"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let rows: Vec<Vec<String>> = val
                .get("rows")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|r| {
                            r.as_array().map(|cells| {
                                cells
                                    .iter()
                                    .map(|c| match c {
                                        Value::String(s) => s.trim().to_string(),
                                        Value::Number(n) => n.to_string(),
                                        Value::Bool(b) => if *b { "Yes" } else { "No" }.into(),
                                        _ => String::new(),
                                    })
                                    .collect()
                            })
                        })
                        .filter(|r: &Vec<String>| !r.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if headers.is_empty() && rows.is_empty() {
                None
            } else {
                Some(UiBlock::Table {
                    title,
                    headers,
                    rows,
                })
            }
        }
        "timeline" | "steps" | "roadmap" | "plan" | "plan_card" => {
            let title = str_field(val, "title", "Plan");
            let steps: Vec<TimelineStep> = val
                .get("steps")
                .or_else(|| val.get("items"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| {
                            if let Some(txt) = s.as_str() {
                                return Some(TimelineStep {
                                    title: txt.trim().to_string(),
                                    detail: String::new(),
                                    status: "pending".into(),
                                });
                            }
                            let st = str_field(s, "title", &str_field(s, "label", ""));
                            if st.is_empty() {
                                return None;
                            }
                            Some(TimelineStep {
                                title: st,
                                detail: str_field(s, "detail", &str_field(s, "description", "")),
                                status: str_field(s, "status", "pending").to_ascii_lowercase(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if steps.is_empty() {
                None
            } else {
                Some(UiBlock::Timeline { title, steps })
            }
        }
        "progress" | "goals" | "bars" | "tasks" => {
            let title = str_field(val, "title", "Progress");
            let items: Vec<ProgressItem> = val
                .get("items")
                .or_else(|| val.get("tasks"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|it| {
                            let label = str_field(it, "label", &str_field(it, "title", ""));
                            if label.is_empty() {
                                return None;
                            }
                            let pct = it
                                .get("percent")
                                .or_else(|| it.get("value"))
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0)
                                .clamp(0.0, 100.0) as f32;
                            Some(ProgressItem {
                                label,
                                percent: pct,
                                note: opt_str_field(it, "note")
                                    .or_else(|| opt_str_field(it, "detail")),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if items.is_empty() {
                None
            } else {
                Some(UiBlock::Progress { title, items })
            }
        }
        "tabs" | "sections" => {
            let title = str_field(val, "title", "Overview");
            let tabs: Vec<TabPanel> = val
                .get("tabs")
                .or_else(|| val.get("items"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| {
                            let label = str_field(t, "label", &str_field(t, "title", ""));
                            if label.is_empty() {
                                return None;
                            }
                            let body = str_field(t, "body", &str_field(t, "content", ""));
                            let bullets = t
                                .get("bullets")
                                .or_else(|| t.get("points"))
                                .and_then(|v| v.as_array())
                                .map(|b| {
                                    b.iter()
                                        .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                                        .filter(|s| !s.is_empty())
                                        .collect()
                                })
                                .unwrap_or_default();
                            Some(TabPanel {
                                label,
                                body,
                                bullets,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if tabs.is_empty() {
                None
            } else {
                Some(UiBlock::Tabs {
                    id: format!("tabs-{scope_id}-{seq}"),
                    title,
                    tabs,
                })
            }
        }
        "metrics" | "stats" | "kpi" => {
            let title = str_field(val, "title", "Metrics");
            let items = parse_metric_items(val.get("items").or_else(|| val.get("metrics")));
            if items.is_empty() {
                None
            } else {
                Some(UiBlock::Metrics { title, items })
            }
        }
        "checklist" | "todo" | "todos" | "todo_list" | "list" => {
            let title = str_field(val, "title", "Checklist");
            let items: Vec<ChecklistItem> = val
                .get("items")
                .or_else(|| val.get("tasks"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .filter_map(|(i, it)| {
                            if let Some(s) = it.as_str() {
                                let label = s.trim();
                                if label.is_empty() {
                                    return None;
                                }
                                Some(ChecklistItem {
                                    id: format!("chk-{scope_id}-{seq}-{i}"),
                                    label: label.to_string(),
                                    done: false,
                                })
                            } else {
                                let label = str_field(it, "label", &str_field(it, "text", ""));
                                if label.is_empty() {
                                    return None;
                                }
                                let done = it
                                    .get("done")
                                    .or_else(|| it.get("checked"))
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or_else(|| {
                                        str_field(it, "status", "").eq_ignore_ascii_case("done")
                                    });
                                Some(ChecklistItem {
                                    id: format!("chk-{scope_id}-{seq}-{i}"),
                                    label,
                                    done,
                                })
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            if items.is_empty() {
                None
            } else {
                Some(UiBlock::Checklist { title, items })
            }
        }
        "keyvalue" | "kv" | "card" | "summary" | "context" | "context_card" => {
            let title = str_field(val, "title", &str_field(val, "source", "Details"));
            let mut rows = parse_kv_rows(val.get("rows").or_else(|| val.get("fields")));
            if rows.is_empty()
                && let Some(snippet) =
                    opt_str_field(val, "snippet").or_else(|| opt_str_field(val, "body"))
            {
                rows.push(("Summary".into(), snippet));
            }
            if rows.is_empty() {
                None
            } else {
                Some(UiBlock::KeyValue { title, rows })
            }
        }
        "action"
        | "action_card"
        | "recommendation"
        | "recommendation_card"
        | "approval"
        | "approval_card"
        | "reminder"
        | "draft" => {
            let title = str_field(val, "title", "Suggested action");
            let subtitle =
                opt_str_field(val, "subtitle").or_else(|| opt_str_field(val, "description"));
            let badge_txt = opt_str_field(val, "badge");
            let fields = parse_kv_rows(val.get("fields").or_else(|| val.get("rows")));
            let primary_label = str_field(
                val,
                "primary_label",
                &str_field(val, "accept_label", &str_field(val, "button", "Apply")),
            );
            let primary_prompt =
                opt_str_field(val, "primary_prompt").or_else(|| opt_str_field(val, "prompt"));
            let copy_payload =
                opt_str_field(val, "copy").or_else(|| opt_str_field(val, "copy_payload"));
            let save_memory = opt_str_field(val, "save_memory");
            Some(UiBlock::ActionCard {
                title,
                subtitle,
                badge: badge_txt,
                fields,
                primary_label,
                primary_prompt,
                copy_payload,
                save_memory,
                native_action: None,
            })
        }
        "choice" | "choice_group" | "options" | "poll" => {
            let label = str_field(val, "label", &str_field(val, "title", "Choose an option"));
            let options: Vec<ChoiceItem> = val
                .get("options")
                .or_else(|| val.get("choices"))
                .or_else(|| val.get("items"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .filter_map(|(i, o)| {
                            if let Some(s) = o.as_str() {
                                let t = s.trim();
                                if t.is_empty() {
                                    return None;
                                }
                                Some(ChoiceItem {
                                    id: format!("opt-{i}"),
                                    label: t.to_string(),
                                    description: None,
                                })
                            } else {
                                let lbl = str_field(o, "label", &str_field(o, "title", ""));
                                if lbl.is_empty() {
                                    return None;
                                }
                                Some(ChoiceItem {
                                    id: str_field(o, "id", &format!("opt-{i}")),
                                    label: lbl,
                                    description: opt_str_field(o, "description"),
                                })
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            if options.is_empty() {
                None
            } else {
                Some(UiBlock::Choice {
                    id: format!("choice-{scope_id}-{seq}"),
                    label,
                    options,
                })
            }
        }
        "suggestions" | "follow_ups" | "chips" => {
            let items: Vec<SuggestionChip> = val
                .get("items")
                .or_else(|| val.get("suggestions"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .filter_map(|(i, s)| {
                            if let Some(txt) = s.as_str() {
                                let t = txt.trim();
                                if t.is_empty() {
                                    return None;
                                }
                                Some(SuggestionChip {
                                    id: format!("sug-{scope_id}-{seq}-{i}"),
                                    label: t.to_string(),
                                    prompt: t.to_string(),
                                })
                            } else {
                                let lbl = str_field(s, "label", &str_field(s, "title", ""));
                                if lbl.is_empty() {
                                    return None;
                                }
                                let pr = str_field(s, "prompt", &lbl);
                                Some(SuggestionChip {
                                    id: str_field(s, "id", &format!("sug-{scope_id}-{seq}-{i}")),
                                    label: lbl,
                                    prompt: pr,
                                })
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            if items.is_empty() {
                None
            } else {
                Some(UiBlock::Suggestions { items })
            }
        }
        "code" | "code_block" => {
            let code = str_field(val, "code", &str_field(val, "content", ""));
            if code.is_empty() {
                None
            } else {
                Some(UiBlock::Code {
                    language: str_field(val, "language", &str_field(val, "lang", "text")),
                    code,
                })
            }
        }
        "contact" => {
            let name = str_field(val, "name", "");
            if name.is_empty() {
                return None;
            }
            Some(UiBlock::Contact {
                name,
                role: opt_str_field(val, "role").or_else(|| opt_str_field(val, "note")),
                phone: opt_str_field(val, "phone"),
                email: opt_str_field(val, "email"),
            })
        }
        "schedule" | "event" => {
            let title = str_field(val, "title", "Event");
            let when = str_field(val, "when", "");
            Some(UiBlock::Schedule {
                title,
                when,
                location: opt_str_field(val, "location"),
                notes: opt_str_field(val, "notes"),
            })
        }
        "comparison" | "compare" | "comparison_table" => {
            let title = str_field(val, "title", "Comparison");
            let columns: Vec<CompareColumn> = val
                .get("columns")
                .or_else(|| val.get("items"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|c| {
                            let ct = str_field(c, "title", &str_field(c, "name", ""));
                            if ct.is_empty() {
                                return None;
                            }
                            let points = c
                                .get("points")
                                .or_else(|| c.get("items"))
                                .and_then(|v| v.as_array())
                                .map(|p| {
                                    p.iter()
                                        .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                                        .filter(|s| !s.is_empty())
                                        .collect()
                                })
                                .unwrap_or_default();
                            Some(CompareColumn {
                                title: ct,
                                badge: opt_str_field(c, "badge"),
                                points,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if columns.is_empty() {
                None
            } else {
                Some(UiBlock::Comparison { title, columns })
            }
        }
        "sources" | "search_results" => {
            let query = str_field(val, "query", "Sources");
            let items: Vec<SourceItem> = val
                .get("items")
                .or_else(|| val.get("results"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|it| {
                            let title = str_field(it, "title", "");
                            if title.is_empty() {
                                return None;
                            }
                            Some(SourceItem {
                                title,
                                domain: str_field(it, "domain", ""),
                                url: str_field(it, "url", ""),
                                snippet: str_field(it, "snippet", ""),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if items.is_empty() {
                None
            } else {
                Some(UiBlock::Sources { query, items })
            }
        }
        _ => None,
    }
}

fn parse_metric_items(v: Option<&Value>) -> Vec<MetricItem> {
    v.and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let label = str_field(it, "label", "");
                    let value = str_field(it, "value", "");
                    if label.is_empty() || value.is_empty() {
                        return None;
                    }
                    Some(MetricItem {
                        label,
                        value,
                        hint: opt_str_field(it, "hint").or_else(|| opt_str_field(it, "change")),
                        accent: it.get("accent").and_then(|v| v.as_bool()).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_chart_bars(v: Option<&Value>) -> Vec<ChartBar> {
    v.and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|it| {
                    let label = str_field(it, "label", &str_field(it, "name", ""));
                    let value = it.get("value").and_then(|v| v.as_f64()).or_else(|| {
                        it.get("value")
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.trim().parse::<f64>().ok())
                    })?;
                    if label.is_empty() || !value.is_finite() {
                        return None;
                    }
                    Some(ChartBar {
                        label,
                        value: value.max(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_kv_rows(v: Option<&Value>) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        for it in arr {
            let k = str_field(it, "key", &str_field(it, "label", ""));
            let val = str_field(it, "value", "");
            if !k.is_empty() && !val.is_empty() {
                rows.push((k, val));
            }
        }
    } else if let Some(obj) = v.and_then(|x| x.as_object()) {
        for (k, val) in obj {
            if let Some(s) = val.as_str() {
                rows.push((k.clone(), s.to_string()));
            }
        }
    }
    rows
}

fn str_field(v: &Value, key: &str, default: &str) -> String {
    v.get(key)
        .and_then(|x| {
            x.as_str().map(String::from).or_else(|| {
                if x.is_number() || x.is_boolean() {
                    Some(x.to_string())
                } else {
                    None
                }
            })
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn opt_str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
