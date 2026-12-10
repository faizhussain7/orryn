use std::time::Instant;

use rune::{El, LoopSpec, ScrollSpec, Transition, Tx, col, el, icon, row};
use rune_kit::{
    Kit, Markdown, MenuItem, Skeleton, Spinner, SwipeAction, SwipeRow, TextArea, context_menu,
};

use super::logo::{logo, mark};
use super::theme::{Kind, Pal, button, chip, display, icon_button, label};
use super::{App, COLUMN, Layout, SHORT, Sheet, Tab, cards, downloaded, icons};
use crate::agent::{AgentStep, StepKind, StepStatus};
use crate::chat::{INTERRUPTED, Message};
use crate::compose::{Segment, compose, follow_ups};
use crate::device::human_bytes;
use crate::genui::{GenUiAction, UiBlock};

fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        17..=21 => "Good evening",
        _ => "Still up?",
    }
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);

    let body = if app.chat.messages.is_empty() {
        welcome(app, pal, width, layout)
    } else {
        let mut list = col()
            .w(width)
            .gap(18.0)
            .pt(16.0 + layout.under_bar)
            .pb(16.0)
            .shrink();
        let last = app.chat.messages.last().map(|m| m.id);
        for message in &app.chat.messages {
            list = list.child(bubble(
                app,
                pal,
                kit,
                message,
                width,
                Some(message.id) == last,
            ));
        }
        list
    };
    let (name, follow) = if app.chat.messages.is_empty() {
        ("welcome", ScrollSpec::default())
    } else {
        ("transcript", ScrollSpec::stick_bottom())
    };
    let transcript = col()
        .key(name)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(follow)
        .child(body);

    let mut footer = col().w(width).gap(8.0).shrink().pb(12.0);
    if let Some(strip) = download_strip(app, pal) {
        footer = footer.child(strip);
    }
    if let Some((name, _)) = &app.chat.attachment {
        footer = footer.child(attachment_chip(pal, name));
    }
    footer = footer
        .child(composer(app, pal, kit))
        .children(super::toast_line(app, pal, width));

    col()
        .w_full()
        .h_full()
        .items_center()
        .child(transcript)
        .child(footer)
}

fn welcome(app: &App, pal: &Pal, width: f32, layout: Layout) -> El {
    let ready = app.state.read().engine_ready;
    let device = if super::MOBILE {
        "this phone"
    } else {
        "this computer"
    };
    let line = if ready {
        format!("Your model runs on {device}. Nothing leaves it.")
    } else {
        "Download a model once. After that it works offline.".to_string()
    };

    let column = width.min(540.0);
    let mut ideas = col().w_full().gap(8.0).items_center();
    let questions = app.suggest.questions();
    for (index, question) in questions.iter().enumerate() {
        let prompt = question.clone();
        ideas = ideas.child(
            row()
                .key(format!("starter-{index}"))
                .role("button")
                .label(question.clone())
                .focusable(true)
                .max_w(column)
                .min_h(38.0)
                .px(16.0)
                .py(9.0)
                .radius(19.0)
                .center_y()
                .fill(pal.card.alpha(0.75))
                .border(1.0, pal.border)
                .hover(pal.raised)
                .press_scale(0.97)
                .transition(arrive())
                .on_press(move |app: &mut App, tx: &mut Tx| app.send(prompt.clone(), tx))
                .child(label(question.clone(), 13.0, pal.text).min_w(0.0).wrap()),
        );
    }
    if app.suggest.thinking() && questions.len() < 4 {
        ideas = ideas.child(
            row()
                .key("starter-thinking")
                .h(30.0)
                .center_y()
                .looping(LoopSpec::opacity(1.2, 0.0, 0.35, 1.0))
                .child(label("Thinking of ideas…", 12.0, pal.muted)),
        );
    }

    let mut page = col()
        .w(column)
        .grow(1.0)
        .gap(12.0)
        .pt(layout.under_bar + 14.0)
        .pb(16.0)
        .items_center()
        .justify_center()
        .children(
            (layout.height >= SHORT).then(|| logo(pal, "welcome-logo", 104.0, app.chat.pending())),
        )
        .child(display(greeting(app.hour()), 32.0, pal.text).pt(8.0))
        .child(label(line, 13.0, pal.secondary));
    if !ready {
        page = page.child(
            button(pal, "get-model", "Browse models", Kind::Primary)
                .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx)),
        );
    }
    page.child(ideas.pt(10.0))
}

fn attachment_chip(pal: &Pal, name: &str) -> El {
    row()
        .key("attachment")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(8.0)
        .radius(10.0)
        .center_y()
        .fill(pal.accent_soft)
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
        .child(icon(&icons::FILE, 14.0).color(pal.accent))
        .child(
            label(name.to_string(), 12.0, pal.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            icon_button(pal, "detach", &icons::CLOSE, "Remove attachment")
                .on_press(|app: &mut App| app.chat.attachment = None),
        )
}

fn arrive() -> Transition {
    Transition::offset(0.0, 14.0).combined(Transition::opacity())
}

fn bubble(app: &App, pal: &Pal, kit: &Kit, message: &Message, width: f32, last: bool) -> El {
    let key = format!("msg-{}-{}", app.chat.session_id, message.id);
    let id = message.id;
    if message.user {
        let body = message.body.clone();
        return row()
            .key(key.clone())
            .w_full()
            .justify_end()
            .gap(6.0)
            .shrink()
            .hover_group()
            .transition(arrive())
            .child(
                icon_button(pal, format!("{key}-reuse"), &icons::EDIT, "Edit and resend")
                    .group_opacity(if app_touch() { 1.0 } else { 0.0 }, 1.0)
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        app.composer = rune::TextEdit::new(body.clone());
                        app.composer.set_caret(app.composer.text.len());
                        tx.focus("composer", false);
                    }),
            )
            .child(
                col()
                    .max_w(width * 0.82)
                    .px(16.0)
                    .py(11.0)
                    .radius(22.0)
                    .fill(pal.bubble)
                    .on_secondary_press(move |app: &mut App, p, _| app.menu = Some((id, p.x, p.y)))
                    .on_long_press(move |app: &mut App, p, tx| {
                        app.menu = Some((id, p.window_x, p.window_y));
                        app.tap(tx);
                    })
                    .child(
                        label(message.body.clone(), 14.0, pal.text)
                            .wrap()
                            .selectable(true),
                    ),
            );
    }

    let mut reply = col()
        .key(key.clone())
        .w_full()
        .gap(10.0)
        .shrink()
        .transition(arrive())
        .on_secondary_press(move |app: &mut App, p, _| app.menu = Some((id, p.x, p.y)))
        .on_long_press(move |app: &mut App, p, tx| {
            app.menu = Some((id, p.window_x, p.window_y));
            app.tap(tx);
        });
    let mut head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(mark(
            pal,
            &format!("{key}-mark"),
            20.0,
            message.streaming && !app.frozen,
        ))
        .child(display("Orryn", 15.0, pal.text).shrink());
    if let Some(model) = &message.model_tag {
        head = head.child(label(model.clone(), 11.5, pal.muted).truncate().min_w(0.0));
    }
    reply = reply.child(head);
    if !message.steps.is_empty() {
        reply = reply.child(steps(pal, kit, message, &key));
    }
    for (index, block) in message.blocks.iter().enumerate() {
        reply = reply.child(cards::block(
            app,
            pal,
            kit,
            block,
            &format!("{key}-b{index}"),
            width,
        ));
    }
    if message.streaming && message.body.is_empty() {
        for (index, share) in [0.92, 0.78, 0.5].into_iter().enumerate() {
            reply = reply.child(
                Skeleton::new()
                    .width(width * share)
                    .height(12.0)
                    .build(kit)
                    .key(format!("{key}-wait{index}")),
            );
        }
    }
    if !message.body.is_empty() {
        match crate::genui::parse_structured_envelope(&message.body, message.id) {
            Some((summary, blocks)) if !message.streaming => {
                if !summary.is_empty() {
                    reply = reply.child(markdown(kit, summary, &format!("{key}-sum")));
                }
                for (index, block) in blocks.iter().enumerate() {
                    reply = reply.child(cards::block(
                        app,
                        pal,
                        kit,
                        block,
                        &format!("{key}-s{index}"),
                        width,
                    ));
                }
            }
            _ if app.state.read().settings.show_cards => {
                for (index, segment) in compose(&message.body, message.id).into_iter().enumerate() {
                    reply = reply.child(match segment {
                        Segment::Text(text) => markdown(kit, text, &format!("{key}-md{index}")),
                        Segment::Block(block) => {
                            let key = format!("{key}-gen{index}");
                            cards::block(app, pal, kit, &block, &key, width).transition(arrive())
                        }
                    });
                }
            }
            _ => reply = reply.child(markdown(kit, message.body.clone(), &format!("{key}-md"))),
        }
    }

    if !message.streaming {
        let body = message.body.clone();
        let copied = app.copied.as_ref().is_some_and(|(copied, _)| *copied == id);
        let mut actions = row()
            .w_full()
            .gap(4.0)
            .center_y()
            .gap(10.0)
            .child(label(message.time.clone(), 11.0, pal.muted).shrink())
            .child(
                label(
                    message.speed_tag.clone().unwrap_or_default(),
                    11.0,
                    pal.muted,
                )
                .truncate()
                .min_w(0.0),
            )
            .child(el().grow(1.0))
            .child(
                icon_button(
                    pal,
                    format!("{key}-copy"),
                    if copied { &icons::CHECK } else { &icons::COPY },
                    "Copy reply",
                )
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    tx.copy(body.clone());
                    app.copied = Some((id, Instant::now()));
                    tx.wake_after(super::TOAST);
                }),
            );
        if last {
            actions = actions.child(
                icon_button(pal, format!("{key}-retry"), &icons::RETRY, "Regenerate").on_press(
                    |app: &mut App, tx: &mut Tx| {
                        let wake = app.wake();
                        if app.chat.regenerate(&app.state, wake) {
                            app.tap(tx);
                            tx.scroll_to_bottom("transcript");
                        }
                    },
                ),
            );
        }
        reply = reply.child(actions);
        if last
            && app.state.read().settings.show_cards
            && !message.body.is_empty()
            && message.body != INTERRUPTED
        {
            let segments = compose(&message.body, message.id);
            let next = UiBlock::Suggestions {
                items: follow_ups(&message.body, &segments, message.id),
            };
            let key = format!("{key}-next");
            reply = reply.child(cards::block(app, pal, kit, &next, &key, width));
        }
    }
    reply
}

fn app_touch() -> bool {
    super::MOBILE
}

fn markdown(kit: &Kit, source: String, key: &str) -> El {
    let rendered = Markdown::new(source)
        .on_link_tx(|app: &mut App, url, tx| {
            app.card_action(GenUiAction::OpenUrl(url.to_string()), tx)
        })
        .build(kit);
    col().key(key).w_full().child(rendered)
}

fn step_icon(kind: StepKind) -> &'static rune::Icon {
    match kind {
        StepKind::Vault => &icons::MEMORY,
        StepKind::Tool => &icons::TOOL,
        StepKind::Web => &icons::WEB,
        StepKind::File => &icons::FILE,
        StepKind::Model => &icons::MODELS,
        StepKind::Generate => &icons::SPARK,
    }
}

fn step_line(pal: &Pal, kit: &Kit, step: &AgentStep) -> El {
    let color = match step.status {
        StepStatus::Failed => pal.danger,
        StepStatus::Running => pal.accent,
        StepStatus::Done => pal.muted,
    };
    let mut detail = step.detail.clone().unwrap_or_default();
    if let Some(ms) = step.elapsed_ms.filter(|ms| *ms >= 100) {
        let took = format!("{:.1}s", ms as f32 / 1000.0);
        detail = if detail.is_empty() {
            took
        } else {
            format!("{detail} · {took}")
        };
    }
    let mark = if step.status == StepStatus::Running {
        Spinner::new().build(kit).size(14.0, 14.0)
    } else {
        icon(step_icon(step.kind), 14.0).color(color)
    };
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(mark.shrink())
        .child(label(step.label.clone(), 12.0, pal.secondary).shrink())
        .child(
            label(detail, 11.5, pal.muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
}

fn steps(pal: &Pal, kit: &Kit, message: &Message, key: &str) -> El {
    let id = message.id;
    let open = message.steps_open;
    let mut block = col().w_full().gap(6.0);
    if message.streaming {
        let current = message
            .steps
            .iter()
            .rev()
            .find(|s| s.status == StepStatus::Running)
            .or_else(|| message.steps.last());
        return match current {
            Some(step) => block.child(step_line(pal, kit, step).role("status")),
            None => block,
        };
    }
    let failed = message
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Failed)
        .count();
    let mut summary = format!(
        "{} {}",
        message.steps.len(),
        if message.steps.len() == 1 {
            "step"
        } else {
            "steps"
        }
    );
    if failed > 0 {
        summary.push_str(&format!(" · {failed} failed"));
    }
    block = block.child(
        row()
            .key(format!("{key}-steps"))
            .role("button")
            .label(summary.clone())
            .focusable(true)
            .gap(6.0)
            .center_y()
            .on_press(move |app: &mut App| {
                if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id) {
                    m.steps_open = !m.steps_open;
                }
            })
            .child(label(summary, 11.5, pal.muted))
            .child(icon(&icons::DOWN, 12.0).color(pal.muted)),
    );
    if open {
        for step in &message.steps {
            block = block.child(step_line(pal, kit, step));
        }
    }
    block
}

fn composer(app: &App, pal: &Pal, kit: &Kit) -> El {
    let pending = app.chat.pending();

    let field = TextArea::new(&app.composer)
        .placeholder("Ask anything")
        .label("Message")
        .plain()
        .auto_grow(1, 6)
        .on_edit(|app: &mut App| &mut app.composer)
        .on_submit(|app: &mut App, tx| app.send_composer(tx))
        .build(kit)
        .key("composer")
        .w_full();

    let ready = !app.composer.text.trim().is_empty();
    let send = if pending {
        icon_button(pal, "stop", &icons::STOP, "Stop generating")
            .size(40.0, 40.0)
            .radius(20.0)
            .fill(pal.raised)
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.chat.stop();
                app.chat.persist(&app.state);
                app.tap(tx);
            })
    } else {
        row()
            .key("send")
            .role("button")
            .label("Send")
            .focusable(true)
            .size(40.0, 40.0)
            .radius(20.0)
            .center()
            .shrink()
            .fill(if ready { pal.accent } else { pal.raised })
            .press_scale(0.9)
            .on_press(|app: &mut App, tx: &mut Tx| app.send_composer(tx))
            .child(icon(&icons::SEND, 18.0).color(if ready { pal.accent_fg } else { pal.muted }))
    };

    row()
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .items_end()
        .radius(28.0)
        .fill(pal.card.alpha(0.94))
        .border(1.0, pal.border_strong.alpha(0.8))
        .shadow(8.0, 26.0, pal.shade())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .min_h(40.0)
                .px(10.0)
                .justify_center()
                .child(field),
        )
        .child(send)
}

fn download_strip(app: &App, pal: &Pal) -> Option<El> {
    let id = app.library.downloading()?;
    let state = app.state.read();
    let progress = state.downloads.get(id)?;
    let name = state
        .find_model(id)
        .map_or_else(|| "Model".into(), |m| m.name);
    let rate = if progress.speed_bps > 0 {
        format!("{}/s", human_bytes(progress.speed_bps))
    } else {
        human_bytes(progress.downloaded)
    };
    Some(
        row()
            .key("download-strip")
            .role("button")
            .label("Show download")
            .focusable(true)
            .w_full()
            .h(32.0)
            .px(12.0)
            .gap(8.0)
            .radius(10.0)
            .center_y()
            .fill(pal.accent_soft)
            .on_press(|app: &mut App, tx: &mut Tx| app.go(Tab::Models, tx))
            .child(
                label(format!("Downloading {name}"), 12.0, pal.text)
                    .truncate()
                    .min_w(0.0),
            )
            .child(el().grow(1.0))
            .child(
                label(
                    format!("{}% · {rate}", progress.percent()),
                    12.0,
                    pal.accent,
                )
                .shrink(),
            ),
    )
}

pub fn history(app: &App, pal: &Pal, kit: &Kit) -> El {
    let state = app.state.read();
    let mut list = col().w_full().gap(6.0);
    list = list.child(
        button(pal, "history-new", "New chat", Kind::Primary)
            .w_full()
            .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
    );
    if state.sessions.is_empty() {
        list = list.child(label("No saved chats yet.", 12.5, pal.muted));
    }
    for session in &state.sessions {
        let (open_id, delete_id) = (session.id.clone(), session.id.clone());
        let when = chrono::DateTime::from_timestamp(session.updated_at, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%b %d · %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let current = session.id == app.chat.session_id;
        let swipe_id = session.id.clone();
        let mut line = row()
            .key(format!("session-{}", session.id))
            .w_full()
            .gap(6.0)
            .radius(10.0)
            .center_y()
            .border(1.0, if current { pal.accent } else { pal.border })
            .child(
                col()
                    .key(format!("open-{}", session.id))
                    .role("button")
                    .label(session.title.clone())
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .padding(10.0)
                    .gap(3.0)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open_id, tx))
                    .child(label(session.title.clone(), 13.0, pal.text).truncate())
                    .child(label(when, 11.0, pal.muted)),
            );
        if !super::MOBILE {
            let id = delete_id.clone();
            line = line.child(
                icon_button(
                    pal,
                    format!("drop-{}", session.id),
                    &icons::TRASH,
                    "Delete chat",
                )
                .on_press(move |app: &mut App, tx: &mut Tx| delete_chat(app, &id, tx)),
            );
        }
        let swipe = SwipeRow::new(
            format!("swipe-{swipe_id}"),
            swipe_id,
            &app.history_swipe,
            line,
        )
        .trailing(
            SwipeAction::new("delete", "Delete")
                .icon(&icons::TRASH)
                .danger()
                .on_trigger_tx(move |app: &mut App, tx: &mut Tx| delete_chat(app, &delete_id, tx)),
        )
        .bind(|app: &mut App| &mut app.history_swipe)
        .surface_fill(pal.card)
        .build(kit);
        list = list.child(
            col()
                .w_full()
                .shrink()
                .radius(14.0)
                .clip_rounded(14.0)
                .child(swipe),
        );
    }
    list
}

fn delete_chat(app: &mut App, id: &str, tx: &mut Tx) {
    app.chat.delete_session(id, &app.state);
    app.say("Chat deleted", tx);
}

pub fn message_menu(app: &App, kit: &Kit, shell: El, layer: &mut Vec<El>) -> El {
    let target = app.menu.and_then(|(id, x, y)| {
        app.chat
            .messages
            .iter()
            .find(|m| m.id == id)
            .map(|m| (m, x, y))
    });
    let point = target.map(|(_, x, y)| rune::PointerPress { x, y });
    let mut menu =
        context_menu("message-menu", shell, point).on_close(|app: &mut App| app.menu = None);
    if let Some((message, _, _)) = target {
        let body = message.body.clone();
        menu = menu.item(MenuItem::new("Copy").icon(&icons::COPY).on_select_tx(
            move |app: &mut App, tx: &mut Tx| {
                app.menu = None;
                app.card_action(GenUiAction::CopyText(body.clone()), tx);
            },
        ));
        let body = message.body.clone();
        menu = menu.item(
            MenuItem::new("Save to Memory")
                .icon(&icons::MEMORY)
                .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                    app.menu = None;
                    app.card_action(GenUiAction::SaveMemory(body.clone()), tx);
                }),
        );
        let body = message.body.clone();
        menu = menu.item(MenuItem::new("Share").icon(&icons::SHARE).on_select_tx(
            move |app: &mut App, tx: &mut Tx| {
                app.menu = None;
                app.card_action(GenUiAction::ShareText(body.clone()), tx);
            },
        ));
        if message.user {
            let body = message.body.clone();
            menu = menu.item(
                MenuItem::new("Edit and resend")
                    .icon(&icons::EDIT)
                    .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                        app.menu = None;
                        app.composer = rune::TextEdit::new(body.clone());
                        app.composer.set_caret(app.composer.text.len());
                        tx.focus("composer", false);
                    }),
            );
        }
    }
    menu.build(kit, layer)
}

pub fn switcher(app: &App, pal: &Pal) -> El {
    let models = downloaded(app);
    let active = app.state.read().settings.active_model.clone();
    let mut list = col().w_full().gap(6.0);
    if models.is_empty() {
        list = list.child(label("No models on this device yet.", 12.5, pal.secondary));
    }
    for model in models {
        let on = active.as_ref() == Some(&model.id);
        let id = model.id.clone();
        let mut line = row()
            .key(format!("use-{}", model.id))
            .role("button")
            .label(model.name.clone())
            .focusable(true)
            .w_full()
            .shrink()
            .padding(10.0)
            .gap(8.0)
            .radius(10.0)
            .center_y()
            .border(1.0, if on { pal.accent } else { pal.border })
            .hover(pal.raised)
            .on_press(move |app: &mut App, tx: &mut Tx| app.select_model(id.clone(), tx))
            .child(super::models::maker_logo(app, pal, &model.repo, 34.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(3.0)
                    .child(label(model.name.clone(), 13.0, pal.text).truncate())
                    .child(label(
                        format!("{} · {}", model.quant, model.size_label),
                        11.0,
                        pal.muted,
                    )),
            );
        if on {
            line = line.child(chip("Active", pal.accent, pal.accent_soft));
        }
        list = list.child(line);
    }
    list.child(
        button(pal, "switcher-browse", "Browse models", Kind::Secondary)
            .w_full()
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.sheet = None::<Sheet>;
                app.go(Tab::Models, tx);
            }),
    )
}
