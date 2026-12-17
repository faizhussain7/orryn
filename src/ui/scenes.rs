use super::{App, Sheet, Tab};
use crate::agent::{AgentStep, StepKind, StepStatus};
use crate::chat::Message;
use crate::genui::{ChartBar, ChecklistItem, MetricItem, UiBlock};
use crate::models::{ModelStatus, RepoFacts};

type Scene = (&'static str, fn(&mut App));

pub const SCENES: &[Scene] = &[
    ("welcome", |_| {}),
    ("chat", conversation),
    ("light", |app| {
        conversation(app);
        app.state.write().settings.dark_mode = false;
    }),
    ("models", |app| {
        sample_model(app);
        sample_facts(app);
        app.tab = Tab::Models;
    }),
    ("model-detail", |app| {
        sample_model(app);
        sample_facts(app);
        app.tab = Tab::Models;
        let first = app.state.read().catalog.first().cloned();
        app.sheet = first.map(|m| Sheet::Model(Box::new(m)));
    }),
    ("filters", |app| {
        app.tab = Tab::Models;
        app.sheet = Some(Sheet::Filters);
    }),
    ("memory", |app| {
        let mut state = app.state.write();
        let _ = state.add_memory("Prefer direct tone with clear next actions");
        let _ = state.add_memory("Primary focus: Android and Rust engineering");
        drop(state);
        app.tab = Tab::Memory;
    }),
    ("settings", |app| app.tab = Tab::Settings),
    ("palette", |app| {
        conversation(app);
        app.sheet = Some(Sheet::Palette);
    }),
    ("menu", |app| {
        conversation(app);
        app.menu = Some((1, 120.0, 160.0));
    }),
    ("rich", rich),
];

fn rich(app: &mut App) {
    sample_model(app);
    app.chat.attachment = Some(("notes.md".into(), String::new()));
    app.chat.messages = vec![
        Message { id: 1, user: true, body: "Show me what you can render".into(), ..Message::default() },
        Message {
            id: 2,
            body: "Code:\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\nA diagram:\n\n```mermaid\ngraph LR\n  You --> Orryn --> Answer\n```\n\nMath: $e^{i\\pi} + 1 = 0$".into(),
            time: "09:41".into(),
            ..Message::default()
        },
    ];
}

fn sample_model(app: &mut App) {
    let mut state = app.state.write();
    let Some(first) = state.catalog.first().cloned() else {
        return;
    };
    state
        .model_status
        .insert(first.id.clone(), ModelStatus::Downloaded);
    state.settings.active_model = Some(first.id);
    state.sync_engine_label();
}

fn sample_facts(app: &mut App) {
    let Some(first) = app.state.read().catalog.first().cloned() else {
        return;
    };
    app.hub.preview(
        &first.repo,
        RepoFacts {
            maker: "HuggingFaceTB".into(),
            base_model: Some("HuggingFaceTB/SmolLM2-135M-Instruct".into()),
            license: Some("apache-2.0".into()),
            architecture: Some("llama".into()),
            context_length: Some(8192),
            downloads: 12_400,
            likes: 31,
            updated: Some("2024-11-01".into()),
            languages: vec!["en".into()],
            task: Some("text-generation".into()),
            tool_calling: Some(false),
            ..RepoFacts::default()
        },
    );
}

fn conversation(app: &mut App) {
    sample_model(app);
    let step = |kind, label: &str, detail: &str| AgentStep {
        kind,
        label: label.into(),
        detail: Some(detail.into()),
        status: StepStatus::Done,
        elapsed_ms: Some(420),
        output: None,
        call: None,
    };
    app.chat.messages = vec![
        Message {
            id: 1,
            user: true,
            body: "How is my device doing, and what should I do this week?".into(),
            time: "09:41".into(),
            ..Message::default()
        },
        Message {
            id: 2,
            body: "Your device has **plenty of headroom** for a local model.\n\n\
                   - Keep the model loaded while you work.\n\
                   - Use `/device` any time for a fresh reading."
                .into(),
            time: "09:41".into(),
            model_tag: Some("SmolLM2".into()),
            speed_tag: Some("38.2 tok/s".into()),
            steps: vec![
                step(StepKind::Tool, "Read device status", "On-device tool"),
                step(StepKind::Generate, "Response complete", "164 tokens"),
            ],
            blocks: vec![
                UiBlock::Metrics {
                    title: "This device".into(),
                    items: vec![
                        MetricItem {
                            label: "Memory".into(),
                            value: "16 GB".into(),
                            hint: None,
                            accent: true,
                        },
                        MetricItem {
                            label: "Free disk".into(),
                            value: "128 GB".into(),
                            hint: None,
                            accent: false,
                        },
                    ],
                },
                UiBlock::Chart {
                    title: "Focus hours".into(),
                    unit: "h".into(),
                    bars: [("Mon", 3.0), ("Tue", 4.5), ("Wed", 2.0)]
                        .map(|(label, value)| ChartBar {
                            label: label.into(),
                            value,
                        })
                        .to_vec(),
                },
                UiBlock::Checklist {
                    title: "This week".into(),
                    items: [
                        ("a", "Block two deep-work mornings", true),
                        ("b", "Ship the desktop build", false),
                    ]
                    .map(|(id, label, done)| ChecklistItem {
                        id: id.into(),
                        label: label.into(),
                        done,
                    })
                    .to_vec(),
                },
            ],
            ..Message::default()
        },
    ];
}
