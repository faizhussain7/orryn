use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown, Skeleton, Spinner, TextInput};

use super::theme::{
    Kind, Pal, button, chip, display, divider, icon_button, label, panel, pill, section_title,
    strong, field};
use super::{App, COLUMN, Layout, Sheet, icons};
use crate::device::human_bytes;
use crate::models::{
    CatalogFilter, CatalogSort, Fit, ModelCategory, ModelInfo, ModelSeries, ModelStatus, RepoFacts,
    owner,
};

fn compact_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn status_of(app: &App, model: &ModelInfo) -> ModelStatus {
    app.state
        .read()
        .model_status
        .get(&model.id)
        .copied()
        .unwrap_or(ModelStatus::Available)
}

fn is_active(app: &App, model: &ModelInfo) -> bool {
    app.state.read().settings.active_model.as_ref() == Some(&model.id)
        && status_of(app, model) == ModelStatus::Downloaded
}

fn state_chip(app: &App, pal: &Pal, model: &ModelInfo) -> El {
    if is_active(app, model) {
        return chip("Active", pal.success, pal.success.alpha(0.14));
    }
    match status_of(app, model) {
        ModelStatus::Downloaded => chip("Saved", pal.success, pal.success.alpha(0.14)),
        ModelStatus::Downloading => chip("Downloading", pal.accent, pal.accent_soft),
        ModelStatus::Queued => chip("Queued", pal.accent, pal.accent_soft),
        ModelStatus::Paused => chip("Paused", pal.secondary, pal.raised),
        ModelStatus::Failed => chip("Failed", pal.danger, pal.danger.alpha(0.14)),
        ModelStatus::Available => {
            let verdict = fit_of(app, model);
            let (color, fill) = match verdict {
                Fit::Smooth => (pal.success, pal.success.alpha(0.14)),
                Fit::Slow | Fit::Tight => (pal.accent, pal.accent_soft),
                Fit::TooBig | Fit::NoSpace => (pal.danger, pal.danger.alpha(0.14)),
                Fit::Unknown => (pal.muted, pal.raised),
            };
            chip(verdict.label(), color, fill)
        }
    }
}

fn fit_of(app: &App, model: &ModelInfo) -> Fit {
    let state = app.state.read();
    crate::models::fit(
        &state.device,
        model.size_bytes,
        model.params_b,
        &model.quant,
    )
}

fn start(app: &mut App, model: ModelInfo, tx: &mut Tx) {
    let wake = app.wake();
    app.library.start_download(model, &app.state, wake);
    app.tap(tx);
    tx.request_poll();
}

fn time_left(progress: &crate::models::DownloadProgress) -> String {
    let left = progress.total.saturating_sub(progress.downloaded);
    if progress.speed_bps == 0 || left == 0 {
        return String::new();
    }
    let seconds = left / progress.speed_bps;
    match seconds {
        0..60 => format!(" · {seconds}s left"),
        60..3600 => format!(" · {} min left", seconds.div_ceil(60)),
        _ => format!(" · {} h {} min left", seconds / 3600, seconds % 3600 / 60),
    }
}

fn actions(app: &App, pal: &Pal, model: &ModelInfo, width: f32, key: &str) -> El {
    let info = model.clone();
    let cancel = model.id.clone();
    match status_of(app, model) {
        ModelStatus::Downloading => {
            let (percent, detail) = app.state.read().downloads.get(&model.id).map_or_else(
                || (0, "Starting…".to_string()),
                |p| {
                    if p.waiting {
                        return (p.percent(), "Waiting for connection".to_string());
                    }
                    let total = if p.total > 0 {
                        format!(" of {}", human_bytes(p.total))
                    } else {
                        String::new()
                    };
                    (
                        p.percent(),
                        format!(
                            "{}{total} · {}/s{} · {} connections",
                            human_bytes(p.downloaded),
                            human_bytes(p.speed_bps),
                            time_left(p),
                            p.connections
                        ),
                    )
                },
            );
            col()
                .w_full()
                .gap(6.0)
                .child(
                    el().w_full().h(5.0).radius(2.5).fill(pal.raised).child(
                        el().h(5.0)
                            .w(width * percent as f32 / 100.0)
                            .radius(2.5)
                            .fill(pal.accent),
                    ),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            label(format!("{percent}% · {detail}"), 11.5, pal.secondary)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate(),
                        )
                        .child(
                            button(pal, format!("{key}-pause"), "Pause", Kind::Secondary).on_press(
                                move |app: &mut App| {
                                    app.library.pause_download(&info.id, &app.state);
                                },
                            ),
                        )
                        .child(
                            button(pal, format!("{key}-cancel"), "Cancel", Kind::Ghost).on_press(
                                move |app: &mut App| {
                                    app.library.cancel_download(&cancel, &app.state);
                                },
                            ),
                        ),
                )
        }
        ModelStatus::Queued => row()
            .gap(8.0)
            .center_y()
            .child(label("Starts when a download finishes", 11.5, pal.muted))
            .child(
                button(pal, format!("{key}-unqueue"), "Remove", Kind::Ghost)
                    .on_press(move |app: &mut App| app.library.pause_download(&cancel, &app.state)),
            ),
        ModelStatus::Paused => row()
            .gap(8.0)
            .center_y()
            .child(
                button(pal, format!("{key}-resume"), "Resume", Kind::Primary)
                    .on_press(move |app: &mut App, tx: &mut Tx| start(app, info.clone(), tx)),
            )
            .child(
                icon_button(
                    pal,
                    format!("{key}-discard"),
                    &icons::TRASH,
                    "Delete partial download",
                )
                .on_press(move |app: &mut App| {
                    app.library.cancel_download(&cancel, &app.state);
                    app.refresh_disk();
                }),
            ),
        ModelStatus::Downloaded => {
            let active = is_active(app, model);
            let id = model.id.clone();
            row()
                .gap(8.0)
                .center_y()
                .child(if active {
                    chip("In use", pal.accent, pal.accent_soft)
                } else {
                    button(pal, format!("{key}-use"), "Use model", Kind::Primary).on_press(
                        move |app: &mut App, tx: &mut Tx| app.select_model(id.clone(), tx),
                    )
                })
                .child(
                    icon_button(pal, format!("{key}-delete"), &icons::TRASH, "Delete model")
                        .on_press(move |app: &mut App| {
                            app.sheet = Some(Sheet::DeleteModel(Box::new(info.clone())))
                        }),
                )
        }
        status => {
            if !model.compatible {
                row().child(
                    button(
                        pal,
                        format!("{key}-large"),
                        fit_of(app, model).label(),
                        Kind::Secondary,
                    )
                    .opacity(0.6),
                )
            } else {
                let title = if status == ModelStatus::Failed {
                    "Retry"
                } else {
                    "Download"
                };
                row().child(
                    button(pal, format!("{key}-get"), title, Kind::Primary)
                        .on_press(move |app: &mut App, tx: &mut Tx| start(app, info.clone(), tx)),
                )
            }
        }
    }
}

fn license_name(raw: &str) -> String {
    match raw {
        "apache-2.0" => "Apache 2.0".into(),
        "mit" => "MIT".into(),
        "gemma" => "Gemma".into(),
        "qwen-research" => "Qwen research".into(),
        "qwen" => "Qwen".into(),
        other => match other.strip_prefix("llama") {
            Some(version) => format!("Llama {version}"),
            None => other.to_string(),
        },
    }
}

fn context_name(tokens: u64) -> String {
    if tokens >= 1024 {
        format!("{}k context", tokens / 1024)
    } else {
        format!("{tokens} context")
    }
}

fn month(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_or_else(|_| date.to_string(), |d| d.format("%b %Y").to_string())
}

fn maker_of(app: &App, repo: &str) -> String {
    if repo.is_empty() {
        return "Added from this computer".into();
    }
    app.hub
        .card(repo)
        .map_or_else(|| owner(repo).to_string(), |card| card.facts.maker.clone())
}

pub fn maker_logo(app: &App, pal: &Pal, repo: &str, size: f32) -> El {
    let maker = maker_of(app, repo);
    let image = app
        .hub
        .card(repo)
        .and_then(|card| card.avatar.clone())
        .and_then(|bytes| app.picture(&format!("maker-{maker}"), &bytes))
        .filter(|image| image.size().is_some());
    let round = size * 0.26;
    match image {
        Some(image) => el()
            .pixels(image.pixels())
            .size(size, size)
            .shrink()
            .clip_rounded(round)
            .label(maker),
        None => {
            let initial: String = maker.chars().take(1).flat_map(char::to_uppercase).collect();
            row()
                .size(size, size)
                .shrink()
                .radius(round)
                .center()
                .fill(pal.raised)
                .label(maker)
                .child(strong(initial, size * 0.42, pal.secondary))
        }
    }
}

fn card(app: &App, pal: &Pal, model: &ModelInfo, width: f32) -> El {
    let key = format!("model-{}", model.id);
    let inspect = model.clone();
    let repo_card = app.hub.card(&model.repo);
    let facts = repo_card.as_ref().map(|c| &c.facts);

    let mut credit = vec![maker_of(app, &model.repo)];
    credit.extend(facts.and_then(|f| f.license.as_deref()).map(license_name));

    let mut specs = vec![model.size_label.clone(), model.quant.clone()];
    specs.extend(facts.and_then(|f| f.context_length).map(context_name));
    if facts.and_then(|f| f.tool_calling) == Some(true) {
        specs.push("tools".into());
    }
    let mut popularity = Vec::new();
    let downloads = facts.map_or(model.downloads, |f| f.downloads);
    if downloads > 0 {
        popularity.push(format!("{} downloads", compact_count(downloads)));
    }
    let likes = facts.map_or(model.likes, |f| f.likes);
    if likes > 0 {
        popularity.push(format!("{} likes", compact_count(likes)));
    }
    let mut chips = row().grow(1.0).min_w(0.0).gap(6.0).flex_wrap();
    for spec in specs.into_iter().filter(|s| !s.is_empty()) {
        chips = chips.child(chip(spec, pal.secondary, pal.raised).shrink());
    }

    if let Some(good) = app.state.read().settings.tool_ratings.get(&model.id).copied() {
        let color = if good { pal.success } else { pal.secondary };
        chips = chips.child(chip(crate::tools::rating::label(good), color, pal.raised).shrink());
    }

    let status = status_of(app, model);
    let mut head = row()
        .key(format!("{key}-open"))
        .role("button")
        .label(format!("Details for {}", model.name))
        .focusable(true)
        .w_full()
        .gap(12.0)
        .center_y()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            if !app.frozen && !inspect.repo.is_empty() {
                let wake = app.wake();
                app.library.load_variants(&inspect, &app.state, wake);
            }
            app.sheet = Some(Sheet::Model(Box::new(inspect.clone())));
            tx.request_poll();
        })
        .child(maker_logo(app, pal, &model.repo, 42.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    strong(
                        model.name.split(" · ").next().unwrap_or(&model.name),
                        15.0,
                        pal.text,
                    )
                    .w_full()
                    .truncate(),
                )
                .child(
                    label(credit.join(" · "), 12.0, pal.muted)
                        .w_full()
                        .truncate(),
                ),
        );
    if status != ModelStatus::Downloaded {
        head = head.child(state_chip(app, pal, model));
    }

    let action = actions(app, pal, model, width - 36.0, &key);
    let card = panel(pal).key(key.clone()).shrink().gap(12.0).child(head);
    let foot = if status == ModelStatus::Downloading {
        action
    } else if popularity.is_empty() {
        // One row is enough when there is nothing else to say.
        return card.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(chips)
                .child(action.shrink()),
        );
    } else {
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(
                label(popularity.join(" · "), 11.5, pal.muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(action.shrink())
    };

    card.child(row().w_full().child(chips)).child(foot)
}

fn device_hero(pal: &Pal, device: &crate::device::DeviceProfile) -> El {
    let stat = |value: String, name: &str| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(strong(value, 19.0, pal.text).truncate())
            .child(label(name, 11.0, pal.muted))
    };
    panel(pal)
        .shrink()
        .child(label(device.model.clone(), 12.0, pal.secondary))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(stat(format!("{} GB", device.ram_tier_gb), "memory"))
                .child(stat(human_bytes(device.free_disk_bytes), "free space"))
                .child(stat(human_bytes(device.max_model_bytes), "largest model")),
        )
}

fn search(app: &mut App, tx: &mut Tx) {
    app.library.search = app.search.text.trim().to_string();
    app.library.saved_only = false;
    tx.blur();
    let wake = app.wake();
    app.library.refresh(&app.state, wake);
}

fn reset_filters(app: &mut App) {
    app.library.series = ModelSeries::All;
    app.library.category = ModelCategory::All;
    let mut state = app.state.write();
    state.settings.set_filter(CatalogFilter::Compatible);
    state.save_settings();
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);
    let query = app.library.query(&app.state);
    let models = app.library.filtered(&app.state);
    let (loading, error, device) = {
        let state = app.state.read();
        (
            state.catalog_loading,
            state.catalog_error.clone(),
            state.device.clone(),
        )
    };

    let mut page = col()
        .w(width)
        .gap(10.0)
        .pt(14.0 + layout.under_bar)
        .pb(14.0 + layout.over_dock)
        .shrink();
    if layout.wide {
        page = page.child(display("Models", 28.0, pal.text));
    }
    page = page.child(device_hero(pal, &device));
    page = page.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                field(
                    pal,
                    TextInput::new(&app.search)
                        .placeholder("Search Hugging Face")
                        .on_edit(|app: &mut App| &mut app.search)
                        .on_submit(search)
                        .build(kit),
                )
                .grow(1.0)
                .min_w(0.0),
            )
            .child(button(pal, "search-go", "Search", Kind::Secondary).on_press(search))
            .children((!super::MOBILE).then(|| {
                button(pal, "add-model", "Add file", Kind::Secondary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.pick_model(tx))
            })),
    );

    let filters = query.active_filter_count();
    page = page.child(
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                pill(pal, "view-catalog", "Catalog", !query.saved_only)
                    .on_press(|app: &mut App| app.library.saved_only = false),
            )
            .child(
                pill(pal, "view-saved", "Saved", query.saved_only)
                    .on_press(|app: &mut App| app.library.saved_only = true),
            )
            .child(el().grow(1.0))
            .child(
                pill(
                    pal,
                    "open-filters",
                    if filters > 0 {
                        format!("Filters ({filters})")
                    } else {
                        "Filters".into()
                    },
                    filters > 0,
                )
                .on_press(|app: &mut App| app.sheet = Some(Sheet::Filters)),
            ),
    );

    if loading || !app.library.status.is_empty() {
        let mut status = row().w_full().gap(8.0).center_y().h(18.0);
        if loading {
            status = status.child(Spinner::new().build(kit).size(13.0, 13.0));
        }
        page = page.child(
            status.child(
                label(app.library.status.clone(), 11.5, pal.muted)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .role("status"),
            ),
        );
    }
    if loading && models.is_empty() {
        for index in 0..3 {
            page = page.child(
                panel(pal)
                    .key(format!("model-wait{index}"))
                    .shrink()
                    .child(Skeleton::new().width(width * 0.6).height(14.0).build(kit))
                    .child(Skeleton::new().width(width * 0.4).height(11.0).build(kit)),
            );
        }
    }
    if let Some(error) = error {
        page = page.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label(error, 12.0, pal.danger)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .role("alert"),
                )
                .child(
                    button(pal, "catalog-retry", "Try again", Kind::Secondary).on_press(
                        |app: &mut App| {
                            let wake = app.wake();
                            app.library.refresh(&app.state, wake);
                        },
                    ),
                ),
        );
    }

    if models.is_empty() && !loading {
        let (title, hint) = if query.saved_only {
            (
                "No saved models yet",
                "Download a compact GGUF model to run AI offline on this device.",
            )
        } else {
            (
                "No matching models",
                "Change the filters or search for something broader.",
            )
        };
        page = page.child(
            panel(pal)
                .items_center()
                .py(28.0)
                .child(icon(&icons::MODELS, 22.0).color(pal.muted))
                .child(strong(title, 13.0, pal.text))
                .child(label(hint, 12.0, pal.muted).w_full().wrap())
                .child(
                    button(
                        pal,
                        "empty-action",
                        if query.saved_only {
                            "Browse catalog"
                        } else {
                            "Reset filters"
                        },
                        Kind::Primary,
                    )
                    .on_press(|app: &mut App| {
                        if app.library.saved_only {
                            app.library.saved_only = false;
                        } else {
                            reset_filters(app);
                        }
                    }),
                ),
        );
    }
    page = page.children(models.iter().map(|m| card(app, pal, m, width)));

    if app.library.next_page.is_some() && !query.saved_only {
        let title = if app.library.loading_more {
            "Loading…"
        } else {
            "Load more from Hugging Face"
        };
        page = page.child(
            button(pal, "load-more", title, Kind::Secondary)
                .w_full()
                .on_press(|app: &mut App| {
                    let wake = app.wake();
                    app.library.load_more(&app.state, wake);
                }),
        );
    }

    col()
        .key("models-scroll")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page)
}

pub fn filters(app: &App, pal: &Pal, _kit: &Kit) -> El {
    let query = app.library.query(&app.state);
    let group = || row().w_full().gap(6.0).flex_wrap();

    let mut sorts = group();
    for (index, sort) in CatalogSort::ALL.into_iter().enumerate() {
        sorts = sorts.child(
            pill(
                pal,
                format!("sort-{index}"),
                sort.label(),
                app.library.sort == sort,
            )
            .on_press(move |app: &mut App| {
                app.library.sort = sort;
                app.library.saved_only = false;
                if !app.frozen {
                    let wake = app.wake();
                    app.library.refresh(&app.state, wake);
                }
            }),
        );
    }
    let mut fits = group();
    for (index, fit) in CatalogFilter::ALL.into_iter().enumerate() {
        fits = fits.child(
            pill(pal, format!("fit-{index}"), fit.label(), query.fit == fit).on_press(
                move |app: &mut App| {
                    let mut state = app.state.write();
                    state.settings.set_filter(fit);
                    state.save_settings();
                },
            ),
        );
    }
    let mut series = group();
    for (index, value) in ModelSeries::CHIPS.into_iter().enumerate() {
        series = series.child(
            pill(
                pal,
                format!("series-{index}"),
                value.label(),
                query.series == value,
            )
            .on_press(move |app: &mut App| app.library.series = value),
        );
    }
    let mut kinds = group();
    for (index, value) in ModelCategory::CHIPS.into_iter().enumerate() {
        kinds = kinds.child(
            pill(
                pal,
                format!("kind-{index}"),
                value.label(),
                query.category == value,
            )
            .on_press(move |app: &mut App| app.library.category = value),
        );
    }

    let count = app.library.filtered(&app.state).len();
    col()
        .w_full()
        .gap(8.0)
        .child(section_title(pal, "Sort Hugging Face by"))
        .child(sorts)
        .child(section_title(pal, "Device fit"))
        .child(fits)
        .child(section_title(pal, "Model series"))
        .child(series)
        .child(section_title(pal, "Kind"))
        .child(kinds)
        .child(divider(pal))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(button(pal, "filters-reset", "Reset", Kind::Ghost).on_press(reset_filters))
                .child(
                    button(
                        pal,
                        "filters-done",
                        format!("Show {count} models"),
                        Kind::Primary,
                    )
                    .on_press(|app: &mut App| app.sheet = None),
                ),
        )
}

fn fact_rows(pal: &Pal, repo: &str, facts: &RepoFacts) -> El {
    let languages = match facts.languages.len() {
        0 => None,
        n if n <= 4 => Some(facts.languages.join(", ")),
        n => Some(format!(
            "{} and {} more",
            facts.languages[..3].join(", "),
            n - 3
        )),
    };
    let rows = [
        ("Made by", Some(facts.maker.clone())),
        (
            "Packaged by",
            (owner(repo) != facts.maker).then(|| owner(repo).to_string()),
        ),
        ("Based on", facts.base_model.clone()),
        ("License", facts.license.as_deref().map(license_name)),
        ("Context", facts.context_length.map(context_name)),
        (
            "Tool calling",
            facts
                .tool_calling
                .map(|yes| if yes { "Yes" } else { "No" }.to_string()),
        ),
        ("Architecture", facts.architecture.clone()),
        ("Task", facts.task.as_ref().map(|t| t.replace('-', " "))),
        ("Languages", languages),
        (
            "Downloads",
            (facts.downloads > 0).then(|| compact_count(facts.downloads)),
        ),
        (
            "Likes",
            (facts.likes > 0).then(|| compact_count(facts.likes)),
        ),
        ("Updated", facts.updated.as_deref().map(month)),
    ];
    let mut table = col().w_full().gap(7.0);
    for (name, value) in rows {
        if let Some(value) = value {
            table = table.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .items_start()
                    .child(label(name, 12.0, pal.muted).w(96.0).shrink())
                    .child(
                        label(value, 12.0, pal.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap()
                            .selectable(true),
                    ),
            );
        }
    }
    table
}

pub fn detail(app: &App, pal: &Pal, kit: &Kit, model: &ModelInfo) -> El {
    let repo_card = app.hub.card(&model.repo);
    let facts = repo_card.as_ref().map(|c| &c.facts);
    let params = facts
        .and_then(|f| f.parameters)
        .map(|p| format!("{:.1}B", p as f64 / 1e9))
        .or_else(|| model.params_b.map(|p| format!("{p:.1}B")))
        .unwrap_or_else(|| "—".into());
    let context = facts
        .and_then(|f| f.context_length)
        .map_or_else(|| "—".into(), |c| format!("{}k", c / 1024));
    let tile = |name: &str, value: String| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .px(12.0)
            .py(10.0)
            .gap(3.0)
            .radius(14.0)
            .fill(pal.card)
            .child(label(name, 11.0, pal.muted))
            .child(strong(value, 15.0, pal.text).truncate())
    };

    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(maker_logo(app, pal, &model.repo, 52.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            label(model.repo.clone(), 12.0, pal.secondary)
                                .w_full()
                                .wrap()
                                .selectable(true),
                        )
                        .child(row().child(state_chip(app, pal, model))),
                ),
        )
        .child(actions(app, pal, model, 360.0, "detail"));

    let popularity = [
        ("Downloads", facts.map_or(model.downloads, |f| f.downloads)),
        ("Likes", facts.map_or(model.likes, |f| f.likes)),
    ];
    let mut stats = row().w_full().gap(8.0);
    for (name, count) in popularity {
        stats = stats.child(tile(name, compact_count(count)));
    }
    if let Some(updated) = facts.and_then(|f| f.updated.as_deref()) {
        stats = stats.child(tile("Updated", month(updated)));
    }
    body = body.child(stats).child(
        row()
            .w_full()
            .gap(8.0)
            .child(tile("Size", model.size_label.clone()))
            .child(tile("Params", params))
            .child(tile("Context", context))
            .child(tile("Quant", model.quant.clone())),
    );

    if let Some(facts) = facts.filter(|f| !f.tags.is_empty()) {
        let mut tags = row().w_full().gap(6.0).flex_wrap();
        for tag in &facts.tags {
            tags = tags.child(chip(tag.clone(), pal.secondary, pal.raised).shrink());
        }
        body = body.child(tags);
    }
    if !model.description.is_empty() {
        body = body.child(
            label(model.description.clone(), 13.0, pal.secondary)
                .w_full()
                .wrap(),
        );
    }

    match app.hub.readme(&model.repo) {
        Some(readme) if !readme.is_empty() => {
            let id = format!("readme-{}", model.repo);
            let open = app.checked.contains(&id);
            let long = readme.chars().count() > 900;
            let mut shown: String = if open || !long {
                readme.to_string()
            } else {
                readme.chars().take(900).collect::<String>() + "…"
            };
            if shown.matches("```").count() % 2 == 1 {
                shown.push_str("\n```");
            }
            body = body.child(section_title(pal, "Model card")).child(
                col().key("readme").w_full().child(
                    Markdown::new(shown)
                        .on_link_tx(|app: &mut App, url, tx| {
                            app.card_action(crate::genui::GenUiAction::OpenUrl(url.to_string()), tx)
                        })
                        .build(kit),
                ),
            );
            if long {
                let title = if open { "Show less" } else { "Read more" };
                body = body.child(
                    button(pal, "readme-more", title, Kind::Secondary)
                        .w_full()
                        .on_press(move |app: &mut App| {
                            if !app.checked.remove(&id) {
                                app.checked.insert(id.clone());
                            }
                        }),
                );
            }
        }
        Some(_) => {}
        None => body = body.child(label("Loading the model card…", 12.0, pal.muted)),
    }

    if let Some(facts) = facts {
        body = body
            .child(section_title(pal, "Details"))
            .child(fact_rows(pal, &model.repo, facts));
    }
    body = body.child(
        label(format!("File: {}", model.filename), 11.5, pal.muted)
            .w_full()
            .wrap()
            .selectable(true),
    );

    if app.library.variants_repo.as_deref() == Some(model.repo.as_str()) {
        body = body.child(section_title(pal, "Quantizations in this repository"));
        if app.library.variants_loading {
            body = body.child(label("Checking Hugging Face…", 12.0, pal.muted));
        }
        if let Some(error) = &app.library.variants_error {
            body = body.child(label(error.clone(), 12.0, pal.danger).w_full().wrap());
        }
        for variant in &app.library.variants {
            let info = variant.info.clone();
            let on = info.id == model.id;
            body = body.child(
                row()
                    .key(format!("variant-{}", info.id))
                    .role("button")
                    .label(info.quant.clone())
                    .focusable(true)
                    .w_full()
                    .shrink()
                    .min_h(48.0)
                    .px(14.0)
                    .gap(8.0)
                    .radius(14.0)
                    .center_y()
                    .fill(if on { pal.accent_soft } else { pal.card })
                    .hover(pal.raised)
                    .press_fill(pal.raised)
                    .press_scale(0.98)
                    .child(label(info.quant.clone(), 13.0, pal.text).grow(1.0))
                    .child(label(info.size_label.clone(), 12.0, pal.muted))
                    .child(state_chip(app, pal, &info))
                    .on_press(move |app: &mut App| {
                        app.sheet = Some(Sheet::Model(Box::new(info.clone())))
                    }),
            );
        }
    }

    let page = format!("https://huggingface.co/{}", model.repo);
    body.child(
        button(pal, "detail-page", "Open on Hugging Face", Kind::Ghost)
            .w_full()
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.card_action(crate::genui::GenUiAction::OpenUrl(page.clone()), tx)
            }),
    )
}

pub fn confirm_delete(pal: &Pal, model: &ModelInfo) -> El {
    let id = model.id.clone();
    col()
        .w_full()
        .gap(14.0)
        .child(
            label(
                format!(
                    "{} will be removed from this device. You can download it again.",
                    model.name
                ),
                12.5,
                pal.secondary,
            )
            .w_full()
            .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(
                    button(pal, "delete-no", "Keep", Kind::Ghost)
                        .on_press(|app: &mut App| app.sheet = None),
                )
                .child(button(pal, "delete-yes", "Delete", Kind::Danger).on_press(
                    move |app: &mut App, tx: &mut Tx| {
                        app.suggest.stop();
                        app.library.delete_local(&id, &app.state);
                        app.sheet = None;
                        app.refresh_disk();
                        let status = app.library.status.clone();
                        app.say(status, tx);
                    },
                )),
        )
}
