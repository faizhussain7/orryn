use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown, Skeleton, Spinner};

use super::voice::words;
use super::theme::{
    Kind, Pal, button, chip, display, divider, find, finder, icon_button, label, panel, pill,
    section_title, strong,
};
use super::settings::Page;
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
            let (percent, amount, pace) = app.state.read().downloads.get(&model.id).map_or_else(
                || (0, "Starting…".to_string(), String::new()),
                |p| {
                    let percent = p.percent();
                    let amount = if p.total > 0 {
                        format!("{percent}% of {}", human_bytes(p.total))
                    } else {
                        human_bytes(p.downloaded)
                    };
                    let pace = if p.waiting {
                        "Waiting for connection".to_string()
                    } else if p.speed_bps == 0 {
                        "Starting…".to_string()
                    } else {
                        format!("{}/s{}", human_bytes(p.speed_bps), time_left(p))
                    };
                    (percent, amount, pace)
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
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(label(amount, 13.0, pal.secondary).w_full().truncate())
                                .children((!pace.is_empty()).then(|| label(pace, 12.0, pal.muted).w_full().truncate())),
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
    let downloads = facts.map_or(model.downloads, |f| f.downloads);
    if downloads > 0 && width > 480.0 {
        credit.push(format!("{} downloads", compact_count(downloads)));
    }

    let mut specs = vec![model.size_label.clone()];
    specs.extend(facts.and_then(|f| f.context_length).map(context_name));
    if facts.and_then(|f| f.tool_calling) == Some(true) {
        specs.push("Tools".into());
    }
    if model.sees || facts.is_some_and(|f| f.eyes.is_some()) {
        specs.push("Photos".into());
    }
    specs.extend(app.state.read().settings.tool_ratings.get(&model.id).map(|good| crate::tools::rating::label(*good).into()));
    specs.retain(|spec| !spec.is_empty());

    let status = status_of(app, model);
    let head = row()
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
        .child(maker_logo(app, pal, &model.repo, 44.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(
                    strong(model.name.split(" · ").next().unwrap_or(&model.name), 15.0, pal.text)
                        .w_full()
                        .truncate(),
                )
                .child(label(credit.join(" · "), 12.5, pal.muted).w_full().truncate()),
        )
        .children((status != ModelStatus::Downloaded).then(|| state_chip(app, pal, model)));

    let action = actions(app, pal, model, width - 34.0, &key);
    let foot = if status == ModelStatus::Downloading {
        action
    } else {
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(label(specs.join(" · "), 13.0, pal.secondary).grow(1.0).min_w(0.0).wrap())
            .child(action.shrink())
    };
    panel(pal).key(key.clone()).shrink().gap(12.0).child(head).child(foot)
}

fn capacity(pal: &Pal, device: &crate::device::DeviceProfile) -> El {
    let here = if super::MOBILE { "phone" } else { "computer" };
    let line = format!(
        "This {here} has {} GB of memory and runs models up to about {}. {} of storage is free.",
        device.ram_tier_gb,
        human_bytes(device.max_model_bytes),
        human_bytes(device.free_disk_bytes),
    );
    label(line, 13.0, pal.muted).w_full().wrap().px(4.0)
}

fn search(app: &mut App, tx: &mut Tx) {
    tx.blur();
    let wake = app.wake();
    app.library.search_typed(true, &app.state, wake);
}

impl App {
    pub fn find_model(&mut self, words: &str, tx: &mut Tx) {
        self.go(super::Tab::Models, tx);
        self.library.saved_only = false;
        self.search = rune::TextEdit::new(words);
        self.library.type_search(words);
        search(self, tx);
    }

    fn forget_search(&mut self, tx: &mut Tx) {
        self.search.clear();
        self.library.type_search("");
        search(self, tx);
    }
}

fn show_all(app: &mut App) {
    app.library.series = ModelSeries::All;
    app.library.category = ModelCategory::All;
    let mut state = app.state.write();
    state.settings.set_filter(CatalogFilter::All);
    state.save_settings();
}

fn reset_filters(app: &mut App) {
    show_all(app);
    let mut state = app.state.write();
    state.settings.set_filter(CatalogFilter::Compatible);
    state.save_settings();
}

fn first_pick<'a>(app: &App, models: &'a [ModelInfo]) -> Option<&'a ModelInfo> {
    const POPULAR: usize = 24;
    let talks = |model: &ModelInfo| ModelCategory::Instruct.matches(model) || ModelCategory::Chat.matches(model);
    let mut known: Vec<&ModelInfo> =
        models.iter().filter(|model| talks(model) && fit_of(app, model) == Fit::Smooth).collect();
    known.sort_by_key(|model| std::cmp::Reverse(model.downloads));
    known.truncate(POPULAR);
    known.into_iter().max_by(|a, b| a.params_b.unwrap_or(0.0).total_cmp(&b.params_b.unwrap_or(0.0)))
}

fn nothing(pal: &Pal, width: f32, title: &str, hint: &str, act: El) -> El {
    let room = (width - 40.0).min(400.0);
    panel(pal)
        .items_center()
        .py(32.0)
        .gap(10.0)
        .child(icon(&icons::MODELS, 24.0).color(pal.muted))
        .child(words(title, 16.0, pal.text, room))
        .child(words(hint, 13.5, pal.muted, room))
        .child(act)
}

fn empty(app: &App, pal: &Pal, width: f32, saved: bool, hidden: usize) -> El {
    let words = app.library.typed.clone();
    let clear = |title: &str| {
        button(pal, "empty-clear", title, Kind::Primary)
            .on_press(|app: &mut App, tx: &mut Tx| app.forget_search(tx))
    };
    if saved && words.is_empty() {
        return nothing(
            pal,
            width,
            "No models on this device yet",
            "Download one and Orryn works without internet.",
            button(pal, "empty-browse", "Browse models", Kind::Primary)
                .on_press(|app: &mut App| app.library.saved_only = false),
        );
    }
    if saved {
        return nothing(
            pal,
            width,
            &format!("None of your models match “{words}”"),
            "Look for it on Hugging Face instead.",
            button(pal, "empty-online", "Search Hugging Face", Kind::Primary).on_press(
                |app: &mut App, tx: &mut Tx| {
                    app.library.saved_only = false;
                    search(app, tx);
                },
            ),
        );
    }
    if hidden > 0 {
        return nothing(
            pal,
            width,
            "Found, but not a good fit",
            &format!("{hidden} models are hidden because they are too large for this device or do not match your filters."),
            button(pal, "empty-all", "Show them anyway", Kind::Primary).on_press(show_all),
        );
    }
    nothing(
        pal,
        width,
        &format!("Nothing on Hugging Face matches “{words}”"),
        "Orryn runs models in the GGUF format. Try a shorter name, like gemma or qwen.",
        clear("Clear search"),
    )
}

pub fn doorway(pal: &Pal, key: &str, glyph: &'static rune::Icon, title: &str, hint: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .w_full()
        .min_h(60.0)
        .px(16.0)
        .py(10.0)
        .gap(14.0)
        .radius(20.0)
        .center_y()
        .shrink()
        .fill(pal.card)
        .border(1.0, pal.border)
        .hover(pal.raised)
        .press_scale(0.985)
        .child(icon(glyph, 20.0).color(pal.accent).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong(title, 14.0, pal.text))
                .child(label(hint, 12.5, pal.muted).w_full().wrap()),
        )
        .child(icon(&icons::NEXT, 16.0).color(pal.muted).shrink())
}

fn clouds(app: &App, pal: &Pal) -> El {
    let hint = match app.state.read().accounts().filter(|account| account.open()).count() {
        0 => "Use a bigger model now and then, some of them free".to_string(),
        1 => "1 service connected".into(),
        some => format!("{some} services connected"),
    };
    doorway(pal, "models-cloud", &icons::CLOUD, "Cloud models", &hint)
        .on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Cloud, tx))
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);
    let query = app.library.query(&app.state);
    let saved = query.saved_only;
    let models = app.library.filtered(&app.state);
    let (loading, error, device) = {
        let state = app.state.read();
        (state.catalog_loading, state.catalog_error.clone(), state.device.clone())
    };
    let loading = !saved && (loading || app.library.waiting());
    let mine = super::downloaded(app).len();
    let searching = !app.library.typed.is_empty();

    let mut page = col()
        .w(width)
        .gap(12.0)
        .pt(14.0 + layout.under_bar)
        .pb(14.0 + layout.over_dock)
        .shrink();
    let add = || {
        button(pal, "add-model", "Add a file", Kind::Secondary)
            .on_press(|app: &mut App, tx: &mut Tx| app.pick_model(tx))
    };
    if layout.wide {
        page = page.child(
            row()
                .w_full()
                .center_y()
                .child(display("Models", 28.0, pal.text).grow(1.0))
                .children((!super::MOBILE).then(add)),
        );
    }
    let hint = if saved { "Find in your models" } else { "Find a model on Hugging Face" };
    page = page.child(find(
        pal,
        &app.search,
        finder(&app.search, hint)
            .on_edit(|app: &mut App| &mut app.search)
            .on_change(|app: &mut App, tx| {
                let words = app.search.text.clone();
                app.library.type_search(&words);
                tx.wake_after(std::time::Duration::from_millis(460));
            })
            .on_submit(search)
            .build(kit)
            .key("model-search"),
    ));

    let filters = query.active_filter_count();
    let yours = if mine > 0 { format!("On this device ({mine})") } else { "On this device".into() };
    let mut places = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(pill(pal, "view-catalog", "Discover", !saved).on_press(|app: &mut App, tx: &mut Tx| {
            app.library.saved_only = false;
            search(app, tx);
        }))
        .child(pill(pal, "view-saved", yours, saved).on_press(|app: &mut App| app.library.saved_only = true))
        .child(el().grow(1.0));
    if !saved {
        let title = if filters > 0 { format!("Filters ({filters})") } else { "Filters".into() };
        places = places.child(
            button(pal, "open-filters", title, if filters > 0 { Kind::Primary } else { Kind::Ghost })
                .on_press(|app: &mut App| app.sheet = Some(Sheet::Filters)),
        );
    } else if !layout.wide && !super::MOBILE {
        places = places.child(add());
    }
    page = page.child(places);

    if !saved {
        let mut sorts = row().w_full().gap(20.0).px(4.0).flex_wrap();
        for (index, sort) in CatalogSort::ALL.into_iter().enumerate() {
            let on = app.library.sort == sort;
            sorts = sorts.child(
                col()
                    .key(format!("sort-{index}"))
                    .role("button")
                    .a11y_selected(on)
                    .label(format!("Sort by {}", sort.label()))
                    .focusable(true)
                    .min_h(36.0)
                    .center()
                    .on_press(move |app: &mut App| {
                        app.library.sort = sort;
                        if !app.frozen {
                            let wake = app.wake();
                            app.library.refresh(&app.state, wake);
                        }
                    })
                    .child(if on {
                        strong(sort.label(), 13.5, pal.accent)
                    } else {
                        label(sort.label(), 13.5, pal.secondary)
                    }),
            );
        }
        page = page.child(sorts);
    }
    if saved && mine > 1 && !searching {
        page = page.child(super::compare::invite(pal));
    }
    if !searching && !saved {
        page = page.child(capacity(pal, &device)).child(clouds(app, pal));
    }

    let status = if app.library.status.is_empty() && loading { "Searching…" } else { &app.library.status };
    if !status.is_empty() {
        page = page.child(
            row()
                .w_full()
                .px(4.0)
                .gap(8.0)
                .center_y()
                .min_h(20.0)
                .children(loading.then(|| Spinner::new().build(kit).size(14.0, 14.0)))
                .child(
                    label(status, 13.0, pal.muted)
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
    if let Some(error) = error.filter(|_| !saved) {
        page = page.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(label(error, 13.0, pal.danger).grow(1.0).min_w(0.0).wrap().role("alert"))
                .child(button(pal, "catalog-retry", "Try again", Kind::Secondary).on_press(|app: &mut App| {
                    let wake = app.wake();
                    app.library.refresh(&app.state, wake);
                })),
        );
    }

    let hidden = if saved || !searching || loading { 0 } else { app.library.hidden(&app.state) };
    if models.is_empty() && !loading {
        page = page.child(empty(app, pal, width, saved, hidden));
    }
    let plain = !saved && !searching && filters == 0;
    let pick = first_pick(app, &models).filter(|_| plain && mine == 0).cloned();
    if let Some(pick) = &pick {
        page = page
            .child(section_title(pal, "Start with this one"))
            .child(
                label("The most capable of the popular models that runs well here.", 13.0, pal.muted)
                    .w_full()
                    .wrap()
                    .px(4.0),
            )
            .child(card(app, pal, pick, width))
            .child(section_title(pal, "All models"));
    }
    let rest = models.iter().filter(|model| pick.as_ref().is_none_or(|pick| pick.id != model.id));
    page = page.children(rest.map(|model| card(app, pal, model, width)));

    if hidden > 0 && !models.is_empty() && !loading {
        page = page.child(
            row()
                .w_full()
                .px(4.0)
                .gap(12.0)
                .center_y()
                .child(
                    label(format!("{hidden} more are too large or filtered out"), 13.0, pal.muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(button(pal, "show-hidden", "Show all", Kind::Secondary).on_press(show_all)),
        );
    }
    if app.library.next_page.is_some() && !saved {
        let title = if app.library.loading_more { "Loading…" } else { "Show more" };
        page = page.child(button(pal, "load-more", title, Kind::Secondary).h(44.0).radius(22.0).w_full().on_press(
            |app: &mut App| {
                let wake = app.wake();
                app.library.load_more(&app.state, wake);
            },
        ));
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
        .child(section_title(pal, "On this device"))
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
        .child(actions(app, pal, model, 360.0, "detail"))
        .children(super::photos::about(app, pal, model));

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
            .child(tile("Parameters", params))
            .child(tile("Context", context)),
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
                        .wrap_anywhere(true)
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
                        app.ahead.stop();
                        app.library.delete_local(&id, &app.state);
                        app.sheet = None;
                        app.refresh_disk();
                        let status = app.library.status.clone();
                        app.say(status, tx);
                    },
                )),
        )
}
