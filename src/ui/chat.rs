use std::collections::VecDeque;
use std::time::Instant;

use rune::{El, ScrollSpec, Transition, Tx, col, el, icon, row};
use rune_kit::{
    Kit, Markdown, MenuItem, ProgressCircle, Skeleton, Spinner, SwipeAction, SwipeRow, TextArea,
    TextInput, context_menu,
};

use super::logo::{drawn, logo, mark};
use super::motion::{arrive, chevron, step as step_in, swap, unfold};
use super::surface;
use super::theme::{Kind, Pal, button, display, icon_button, label, panel, pill};
use super::{App, COLUMN, Layout, SHORT, Sheet, Tab, cards, downloaded, icons};
use crate::access::Access;
use crate::agent::{AgentStep, Answer, StepKind, StepStatus};
use crate::chat::Message;
use crate::device::human_bytes;
use crate::genui::{GenUiAction, Picture, SuggestionChip, UiBlock};
use crate::meter::HISTORY;
use crate::reasoning;
use crate::surface::{Part, caption_pictures, live_links, places_pictures, split};
use crate::thinking::Thinking;
use crate::tools::Approval;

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

    let below = app.footer_height + layout.over_dock;
    let solid = super::pages::INLINE && app.pages.visible() && !app.chat.messages.is_empty();

    let body = if app.chat.messages.is_empty() {
        welcome(app, pal, width, layout)
    } else {
        let mut list = col()
            .w(width)
            .gap(18.0)
            .pt(16.0 + if solid { 0.0 } else { layout.under_bar })
            .pb(12.0 + if solid { 0.0 } else { below })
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
        .on_scroll_offset(app.pages.follow_scroll())
        .child(body);
    let transcript = col()
        .key("transcript-area")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pt(if solid { layout.under_bar } else { 0.0 })
        .pb(if solid { below } else { 0.0 })
        .child(transcript);

    let mut footer = col().w(width).gap(8.0).shrink().pb(8.0);
    if let Some(strip) = download_strip(app, pal) {
        footer = footer.child(strip);
    }
    if let Some((name, _)) = &app.chat.attachment {
        footer = footer.child(attachment_chip(pal, name));
    }
    footer = footer
        .child(composer(app, pal, kit, width))
        .children(super::toast_line(app, pal, width));

    let footer = col()
        .key("footer")
        .pin(Some(0.0), None, Some(0.0), Some(layout.over_dock))
        .items_center()
        .child(footer.on_layout(|app: &mut App, [_, _, _, height]| app.footer_height = height));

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
                .enter_delay(0.22 + 0.05 * index as f32)
                .on_press(move |app: &mut App, tx: &mut Tx| app.send(prompt.clone(), tx))
                .child(label(question.clone(), 13.0, pal.text).min_w(0.0).wrap()),
        );
    }
    if !questions.is_empty() && !app.suggest.thinking() {
        ideas = ideas.child(
            button(pal, "starter-refresh", "New ideas", Kind::Ghost).on_press(
                |app: &mut App, tx: &mut Tx| {
                    let wake = app.wake();
                    app.suggest.refresh(&app.state, wake);
                    app.tap(tx);
                },
            ),
        );
    }
    if app.suggest.thinking() && questions.len() < 4 {
        ideas = ideas.child(
            row()
                .key("starter-thinking")
                .h(30.0)
                .gap(8.0)
                .center_y()
                .transition(arrive())
                .child(mark(pal, "starter-mark", 16.0, !app.frozen))
                .child(label("Thinking of ideas…", 12.0, pal.muted)),
        );
    }

    let mut page = col()
        .w(column)
        .grow(1.0)
        .gap(12.0)
        .pt(layout.under_bar + 14.0)
        .pb(app.footer_height + layout.over_dock + 12.0)
        .items_center()
        .justify_center()
        .children(
            (layout.height >= SHORT).then(|| match (app.chat.pending(), app.frozen) {
                (false, false) => drawn(pal, "welcome-logo", 104.0),
                (busy, _) => logo(pal, "welcome-busy", 104.0, busy),
            }),
        )
        .child(
            display(greeting(app.hour()), 32.0, pal.text)
                .pt(8.0)
                .key("welcome-greeting")
                .transition(arrive())
                .enter_delay(0.08),
        )
        .child(
            label("Your private super AI", 15.0, pal.accent)
                .key("welcome-tagline")
                .transition(arrive())
                .enter_delay(0.13),
        )
        .child(
            label(line, 13.0, pal.secondary)
                .key("welcome-line")
                .transition(arrive())
                .enter_delay(0.18),
        );
    if ready {
        page = page.child(
            button(pal, "welcome-talk", "Talk with Orryn", Kind::Secondary)
                .transition(arrive())
                .enter_delay(0.2)
                .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx)),
        );
    } else {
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
    let card = |index: usize, block: &UiBlock| {
        cards::block(app, pal, kit, block, &format!("{key}-b{index}"), width)
    };
    let direct = message.model_tag.as_deref() == Some(DIRECT);
    let hidden = |block: &UiBlock| !direct && block.is_evidence();
    let evidence: Vec<(usize, &UiBlock)> = message
        .blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| hidden(block))
        .collect();
    let mut plans = message.blocks.iter().filter_map(|block| match block {
        UiBlock::Plan { steps, done } => Some((steps, *done)),
        _ => None,
    });
    if let Some((steps, done)) = plans.next() {
        reply = reply.child(cards::plan(pal, steps, done, message.streaming, kit, &key));
    }
    if !message.steps.is_empty() || !evidence.is_empty() {
        reply = reply.child(steps(pal, kit, message, &key, || {
            evidence
                .iter()
                .map(|(index, block)| card(*index, block))
                .collect()
        }));
    }
    let mut pictures: Vec<Picture> = message
        .blocks
        .iter()
        .filter_map(|block| match block {
            UiBlock::Gallery { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect();
    let parts = reasoning::split(&message.body);
    let answer = parts.answer;
    if !parts.thought.is_empty() || parts.thinking {
        reply = reply.child(thought(pal, message, parts.thought, parts.thinking, &key));
    }
    let changes = crate::page::changing(answer).filter(|_| message.streaming);
    let answer = changes.map_or(answer, |(said, _)| said);
    if let Some((_, count)) = changes {
        reply = reply.child(super::pages::changing(pal, kit, count));
    }
    caption_pictures(answer, &mut pictures);
    for (index, block) in message.blocks.iter().enumerate() {
        if !hidden(block)
            && !matches!(
                block,
                UiBlock::Gallery { .. } | UiBlock::Sources { .. } | UiBlock::Plan { .. }
            )
        {
            reply = reply.child(card(index, block));
        }
    }
    if let Some(ask) = message.ask.as_ref().filter(|_| message.streaming) {
        reply = reply.child(approval(pal, ask, &key));
    } else if message.streaming && message.body.is_empty() && !message.worked() {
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
    if !message.streaming && answer.trim().is_empty() && !parts.thought.is_empty() {
        reply = reply.child(
            label(
                "The model only returned its reasoning. Ask again, or turn off Thinking in Settings.",
                13.0,
                pal.muted,
            )
            .wrap(),
        );
    }
    if !answer.is_empty() {
        if app.state.read().settings.show_cards {
            let parts = split(answer);
            let count = parts.len();
            for (index, part) in parts.into_iter().enumerate() {
                let last_part = index + 1 == count;
                reply = reply.child(match part {
                    Part::Markdown(text) => markdown(kit, text, &format!("{key}-md{index}")),
                    Part::Surface(nodes) => {
                        let scope = format!("{key}-ui{index}");
                        let view = surface::view(app, pal, kit, &nodes, &scope, width, &pictures)
                            .transition(arrive());
                        if message.streaming && last_part && crate::surface::unfinished(answer) {
                            col().w_full().gap(8.0).child(view).child(
                                Skeleton::new()
                                    .width(width * 0.6)
                                    .height(12.0)
                                    .build(kit)
                                    .key(format!("{key}-more{index}")),
                            )
                        } else {
                            view
                        }
                    }
                    Part::Page(html) => {
                        super::pages::view(app, pal, kit, message, index, &html, width, last)
                    }
                });
            }
        } else {
            reply = reply.child(markdown(kit, answer.to_string(), &format!("{key}-md")));
        }
    }

    if !message.streaming && app.state.read().settings.show_cards {
        for (index, link) in live_links(answer).iter().enumerate() {
            reply = reply.child(super::pages::link(app, pal, message, index, link, width));
        }
    }

    let placed = app.state.read().settings.show_cards && places_pictures(answer, pictures.len());
    if !message.streaming && !placed {
        for (index, block) in message.blocks.iter().enumerate() {
            if matches!(block, UiBlock::Gallery { .. }) {
                reply = reply.child(card(index, block));
            }
        }
    }

    if !message.streaming {
        for (index, block) in message.blocks.iter().enumerate() {
            if matches!(block, UiBlock::Sources { .. }) {
                reply = reply.child(card(index, block));
            }
        }
    }

    if !message.streaming {
        let body = answer.to_string();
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
        if last && message.interrupted {
            actions = actions.child(
                pill(pal, format!("{key}-continue"), "Continue", true).on_press(
                    |app: &mut App, tx: &mut Tx| {
                        let wake = app.wake();
                        if app.chat.resume(&app.state, wake) {
                            app.tap(tx);
                            tx.scroll_to_bottom("transcript");
                        }
                    },
                ),
            );
        }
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
        if last && app.state.read().settings.show_cards {
            let items: Vec<SuggestionChip> = app
                .follow
                .questions(&app.chat.session_id, id)
                .into_iter()
                .enumerate()
                .map(|(i, question)| SuggestionChip {
                    id: format!("next-{id}-{i}"),
                    label: question.clone(),
                    prompt: question,
                })
                .collect();
            if !items.is_empty() {
                let next = UiBlock::Suggestions { items };
                let key = format!("{key}-next");
                reply = reply.child(cards::block(app, pal, kit, &next, &key, width));
            }
        }
    }
    reply
}

pub(super) fn approval(pal: &Pal, ask: &Approval, key: &str) -> El {
    let id = ask.id;
    let choice = |name: &str, title: String, look: Kind, answer: Answer, set: Option<Access>| {
        button(pal, format!("{key}-{name}{id}"), title, look).on_press(
            move |app: &mut App, tx: &mut Tx| {
                if let Some(access) = set {
                    let mut state = app.state.write();
                    state.settings.access = access;
                    state.save_settings();
                }
                app.chat.answer(id, answer);
                app.tap(tx);
            },
        )
    };
    let mut buttons = row().w_full().gap(8.0).flex_wrap().child(choice(
        "yes",
        ask.accept.into(),
        Kind::Primary,
        Answer::Yes,
        None,
    ));
    if let Some(access) = ask.always {
        buttons = buttons.child(choice(
            "always",
            format!("{}, then {}", ask.accept, access.label().to_lowercase()),
            Kind::Secondary,
            Answer::Yes,
            Some(access),
        ));
    }
    if ask.rest && ask.always.is_none() {
        buttons = buttons.child(choice(
            "all",
            "Allow all in this reply".into(),
            Kind::Secondary,
            Answer::All,
            None,
        ));
    }
    buttons = buttons.child(choice(
        "no",
        "Skip".into(),
        Kind::Secondary,
        Answer::No,
        None,
    ));
    let mut card = panel(pal)
        .key(format!("{key}-ask{id}"))
        .transition(arrive())
        .shrink()
        .gap(10.0)
        .child(label(ask.title, 14.0, pal.text).w_full().wrap())
        .child(
            col()
                .w_full()
                .padding(10.0)
                .radius(10.0)
                .fill(pal.raised)
                .child(
                    label(ask.text.clone(), 12.5, pal.text)
                        .w_full()
                        .wrap()
                        .selectable(true),
                ),
        );
    if let Some(note) = &ask.note {
        card = card.child(label(note.clone(), 12.0, pal.muted).w_full().wrap());
    }
    card.child(buttons)
}

const NODE: f32 = 26.0;
const LATEST: usize = 5;
const DIRECT: &str = "On-device tools";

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
        StepKind::Thought | StepKind::Note => &icons::SPARK,
        StepKind::Vault => &icons::MEMORY,
        StepKind::Tool => &icons::TOOL,
        StepKind::Web => &icons::WEB,
        StepKind::File => &icons::FILE,
        StepKind::Model => &icons::MODELS,
        StepKind::Generate => &icons::SPARK,
    }
}

fn short_place(detail: &str) -> String {
    if !detail.starts_with("http") {
        return detail.to_string();
    }
    let rest = detail.split_once("//").map_or(detail, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    rest.trim_start_matches("www.")
        .trim_end_matches('/')
        .to_string()
}

fn took(ms: u64) -> String {
    match ms {
        0..10_000 => format!("{:.1}s", ms as f32 / 1000.0),
        10_000..60_000 => format!("{}s", ms / 1000),
        _ => format!("{}m {}s", ms / 60_000, ms / 1000 % 60),
    }
}

fn step_line(pal: &Pal, kit: &Kit, step: &AgentStep) -> El {
    let (color, fill) = match step.status {
        StepStatus::Failed => (pal.danger, pal.danger.alpha(0.14)),
        StepStatus::Running => (pal.accent, pal.accent_soft),
        StepStatus::Done => (pal.secondary, pal.raised),
    };
    let running = step.status == StepStatus::Running;
    let mark = if running {
        Spinner::new()
            .fps(super::motion::LOOP)
            .build(kit)
            .size(13.0, 13.0)
    } else {
        icon(step_icon(step.kind), 13.0)
            .key("step-done")
            .transition(swap())
            .color(color)
    };
    let detail = short_place(step.detail.as_deref().unwrap_or_default());
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(
        label(
            step.label.clone(),
            12.5,
            if running { pal.text } else { pal.secondary },
        )
        .w_full()
        .truncate(),
    );
    if !detail.is_empty() {
        words = words.child(label(detail, 11.0, pal.muted).w_full().truncate());
    }
    let mut line = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            row()
                .size(NODE, NODE)
                .radius(NODE / 2.0)
                .center()
                .shrink()
                .fill(fill)
                .child(mark),
        )
        .child(words);
    if let Some(ms) = step.elapsed_ms.filter(|ms| *ms >= 100) {
        line = line.child(label(took(ms), 11.0, pal.muted).shrink());
    }
    line
}

fn thought(pal: &Pal, message: &Message, text: &str, thinking: bool, key: &str) -> El {
    let id = message.id;
    let title = if thinking && message.streaming {
        "Thinking…"
    } else {
        "Thought process"
    };
    let mut block = col().w_full().gap(6.0).child(
        row()
            .key(format!("{key}-thought"))
            .role("button")
            .label(title)
            .focusable(true)
            .gap(6.0)
            .center_y()
            .on_press(move |app: &mut App| {
                if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id) {
                    m.thought_open = !m.thought_open;
                }
            })
            .child(label(title, 11.5, pal.muted))
            .child(chevron(
                pal,
                &format!("{key}-thought"),
                message.thought_open,
            )),
    );
    if message.thought_open && !text.is_empty() {
        block = block.child(
            label(text.to_string(), 12.5, pal.secondary)
                .wrap()
                .selectable(true)
                .key(format!("{key}-thought-text"))
                .transition(unfold()),
        );
    }
    block
}

fn entry(pal: &Pal, kit: &Kit, message: &Message, at: usize, step: &AgentStep, key: &str) -> El {
    let Some(output) = &step.output else {
        return step_line(pal, kit, step);
    };
    let body = format!("{key}-step{at}-text");
    if step.kind == StepKind::Note {
        return markdown(kit, output.clone(), &body);
    }
    let id = message.id;
    let open = message.opened.contains(&at);
    let mut block = col().w_full().gap(6.0).child(
        row()
            .key(format!("{key}-step{at}"))
            .role("button")
            .label(step.label.clone())
            .focusable(true)
            .w_full()
            .gap(6.0)
            .center_y()
            .on_press(move |app: &mut App| {
                if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id)
                    && !m.opened.remove(&at)
                {
                    m.opened.insert(at);
                }
            })
            .child(step_line(pal, kit, step).grow(1.0).min_w(0.0))
            .child(chevron(pal, &format!("{key}-step{at}"), open)),
    );
    if open {
        let shown = if step.kind == StepKind::Thought {
            label(output.clone(), 12.5, pal.secondary)
                .w_full()
                .wrap()
                .selectable(true)
        } else {
            let mut whole = output.clone();
            if let Some(detail) = step
                .detail
                .as_ref()
                .filter(|d| !output.contains(d.as_str()))
            {
                whole = format!("{detail}\n\n{output}");
            }
            markdown(kit, whole, &body)
        };
        block = block.child(
            col()
                .key(format!("{key}-step{at}-open"))
                .w_full()
                .padding(10.0)
                .radius(10.0)
                .fill(pal.raised)
                .transition(unfold())
                .child(shown),
        );
    }
    block
}

fn steps(
    pal: &Pal,
    kit: &Kit,
    message: &Message,
    key: &str,
    evidence: impl FnOnce() -> Vec<El>,
) -> El {
    let id = message.id;
    let flip = move |app: &mut App| {
        if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id) {
            m.steps_open = !m.steps_open;
        }
    };
    let total = message.steps.len();
    let trail = |from: usize| {
        let mut lines = Vec::new();
        for (at, step) in message.steps.iter().enumerate().skip(from) {
            if at > from {
                lines.push(
                    row().w_full().pl(NODE / 2.0 - 0.75).child(
                        el().size(1.5, 8.0)
                            .radius(0.75)
                            .fill(pal.border_strong.alpha(0.7)),
                    ),
                );
            }
            lines.push(
                col()
                    .key(format!("{key}-line{at}"))
                    .w_full()
                    .transition(step_in())
                    .child(entry(pal, kit, message, at, step, key)),
            );
        }
        lines
    };
    let frame = || {
        col()
            .w_full()
            .px(12.0)
            .py(11.0)
            .gap(3.0)
            .radius(18.0)
            .fill(pal.surface)
            .border(1.0, pal.border)
            .shrink()
    };
    if message.streaming && message.worked() {
        let hidden = if message.steps_open {
            0
        } else {
            total.saturating_sub(LATEST)
        };
        let mut block = frame();
        if total > LATEST {
            let title = if hidden > 0 {
                format!("Show {hidden} earlier steps")
            } else {
                "Show only the latest steps".into()
            };
            block = block.child(
                row()
                    .key(format!("{key}-earlier"))
                    .role("button")
                    .label(title.clone())
                    .focusable(true)
                    .w_full()
                    .pb(6.0)
                    .gap(6.0)
                    .center_y()
                    .on_press(flip)
                    .child(label(title, 11.5, pal.muted).grow(1.0))
                    .child(chevron(pal, &format!("{key}-earlier"), message.steps_open)),
            );
        }
        return block.children(trail(hidden));
    }
    if message.streaming {
        let current = message
            .steps
            .iter()
            .rev()
            .find(|s| s.status == StepStatus::Running)
            .or_else(|| message.steps.last());
        return match current {
            Some(step) => step_line(pal, kit, step)
                .key(format!("{key}-now-{}", step.label))
                .transition(step_in())
                .role("status"),
            None => col().w_full(),
        };
    }
    let open = message.steps_open != message.worked();
    let failed = message
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Failed)
        .count();
    let spent: u64 = message.steps.iter().filter_map(|s| s.elapsed_ms).sum();
    let mut summary = match total {
        0 => "Details".to_string(),
        1 => "1 step".to_string(),
        _ => format!("{total} steps"),
    };
    if spent >= 1000 {
        summary.push_str(&format!(" · {}", took(spent)));
    }
    if failed > 0 {
        summary.push_str(&format!(" · {failed} failed"));
    }
    let mut kinds: Vec<StepKind> = Vec::new();
    for step in message.steps.iter().filter(|step| step.work()) {
        if !kinds.contains(&step.kind) {
            kinds.push(step.kind);
        }
    }
    let mut head = row()
        .key(format!("{key}-steps"))
        .role("button")
        .label(summary.clone())
        .focusable(true)
        .w_full()
        .gap(7.0)
        .center_y()
        .on_press(flip);
    for kind in kinds {
        head = head.child(icon(step_icon(kind), 13.0).color(pal.accent).shrink());
    }
    head = head
        .child(
            label(summary, 12.0, pal.secondary)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(chevron(pal, &format!("{key}-steps"), open));
    let mut block = frame().child(head);
    if open {
        block = block.child(el().h(6.0)).children(trail(0));
        if message.steps.iter().all(|step| step.output.is_none()) {
            block = block.children(evidence());
        }
    }
    block
}

fn composer(app: &App, pal: &Pal, kit: &Kit, width: f32) -> El {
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
            .transition(swap())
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
            .scale(if ready { 1.0 } else { 0.92 })
            .scale_motion(super::motion::MOVE)
            .transition(swap())
            .on_press(|app: &mut App, tx: &mut Tx| app.send_composer(tx))
            .child(icon(&icons::SEND, 18.0).color(if ready { pal.accent_fg } else { pal.muted }))
    };

    let attach = icon_button(pal, "attach", &icons::PLUS, "Attach a file")
        .on_press(|app: &mut App, tx: &mut Tx| app.pick_attachment(tx));

    let access = app.state.read().settings.access;
    let mode = toggle(
        pal,
        "access-mode",
        &icons::TOOL,
        Some(if width >= COMPACT {
            access.label().to_string()
        } else {
            access.short().to_string()
        }),
        access != Access::Ask,
    )
    .label(format!("When the model acts: {}", access.label()))
    .help(access.meaning())
    .on_press(|app: &mut App, tx: &mut Tx| {
        app.flip(|s| s.access = s.access.next(), tx);
        let now = app.state.read().settings.access;
        app.say(now.meaning(), tx);
    });

    let thinking = app.state.read().settings.thinking;
    let think = toggle(
        pal,
        "thinking-mode",
        &icons::THINK,
        Some(match thinking {
            _ if width >= COMPACT => format!("Think {}", thinking.label().to_lowercase()),
            _ => thinking.label().to_string(),
        }),
        thinking != Thinking::Off,
    )
    .label(format!("Thinking: {}", thinking.label()))
    .help("Thinking. Auto thinks when a request needs more than a quick answer")
    .on_press(|app: &mut App, tx: &mut Tx| app.flip(|s| s.thinking = s.thinking.next(), tx));

    let talk = icon_button(pal, "talk", &icons::MIC, "Talk with Orryn")
        .on_press(|app: &mut App, tx: &mut Tx| app.voice_talk(tx));

    let tools = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(attach)
        .children(app.state.read().settings.use_tools.then_some(mode))
        .child(think)
        .child(el().grow(1.0))
        .children(usage(app, pal, kit, width))
        .child(talk)
        .child(send);

    col()
        .w_full()
        .padding(8.0)
        .gap(4.0)
        .radius(26.0)
        .fill(pal.card.alpha(0.82))
        .backdrop_blur(22.0)
        .border(1.0, pal.border_strong.alpha(0.8))
        .shadow(10.0, 30.0, pal.shade())
        .child(
            col()
                .w_full()
                .min_h(38.0)
                .px(10.0)
                .pt(4.0)
                .justify_center()
                .child(field),
        )
        .child(tools)
}

const COMPACT: f32 = 460.0;

fn toggle(
    pal: &Pal,
    key: &'static str,
    glyph: &'static rune::Icon,
    text: Option<String>,
    on: bool,
) -> El {
    let tint = if on { pal.accent } else { pal.secondary };
    let mut pill = row()
        .key(key)
        .role("button")
        .a11y_selected(on)
        .focusable(true)
        .h(40.0)
        .min_w(40.0)
        .radius(20.0)
        .gap(6.0)
        .center()
        .shrink()
        .press_scale(0.94)
        .child(icon(glyph, 18.0).color(tint));
    pill = if on {
        pill.fill(pal.accent_soft)
    } else {
        pill.hover(pal.raised)
    };
    match text {
        Some(text) => pill.px(12.0).child(label(text, 12.5, tint)),
        None => pill,
    }
}

fn usage(app: &App, pal: &Pal, kit: &Kit, width: f32) -> Option<El> {
    if !app.state.read().settings.show_usage {
        return None;
    }
    let compact = width < COMPACT;
    let reading = app.meter.reading();
    let mut line = row()
        .gap(if compact { 8.0 } else { 14.0 })
        .px(if compact { 6.0 } else { 10.0 })
        .center_y()
        .shrink();
    if !compact || app.chat.pending() {
        for (name, history) in [("CPU", &reading.cpu), ("GPU", &reading.gpu)] {
            if compact && name == "GPU" {
                continue;
            }
            if let Some(now) = history.back() {
                line = line.child(meter(pal, name, history, *now, width));
            }
        }
    }
    Some(
        line.children(
            app.chat
                .context()
                .map(|at| context_ring(pal, kit, at, compact)),
        ),
    )
}

fn meter(pal: &Pal, name: &'static str, history: &VecDeque<u8>, now: u8, width: f32) -> El {
    const TALL: f32 = 13.0;
    let narrow = width < COMPACT;
    let skip = history
        .len()
        .saturating_sub(if narrow { 5 } else { HISTORY });
    let mut bars = row().h(TALL).gap(1.5).items_end().shrink();
    for (index, value) in history.iter().enumerate().skip(skip) {
        let newest = index + 1 == history.len();
        bars = bars.child(
            el().w(2.5)
                .h((f32::from(*value) / 100.0 * TALL).max(2.0))
                .radius(1.25)
                .shrink()
                .fill(match (*value, newest) {
                    (90.., _) => pal.danger,
                    (_, true) => pal.accent,
                    _ => pal.accent.alpha(0.45),
                }),
        );
    }
    let mut line = row()
        .key(format!("meter-{name}"))
        .label(format!("{name} {now}%"))
        .help(if super::MOBILE && name == "CPU" {
            "CPU used by Orryn".to_string()
        } else {
            format!("{name} used on this device")
        })
        .gap(5.0)
        .center_y()
        .shrink()
        .child(label(name, 10.5, pal.muted))
        .child(bars);
    if !narrow {
        line = line.child(label(format!("{now}%"), 11.0, pal.secondary).w(30.0));
    }
    line
}

fn short_count(tokens: u32) -> String {
    match tokens {
        0..=999 => tokens.to_string(),
        1000..=9999 => format!("{:.1}k", tokens as f32 / 1000.0),
        _ => format!("{}k", tokens / 1000),
    }
}

fn context_ring(pal: &Pal, kit: &Kit, (used, size): (u32, u32), compact: bool) -> El {
    let share = used as f32 / size.max(1) as f32;
    let mut tint = kit.clone();
    tint.c.icon_muted = if share > 0.9 { pal.danger } else { pal.accent };
    row()
        .key("context-use")
        .role("button")
        .label(format!("Context: {used} of {size} tokens used"))
        .help("How much of the chat the model can hold is in use")
        .focusable(true)
        .h(40.0)
        .min_w(if compact { 28.0 } else { 0.0 })
        .gap(6.0)
        .center()
        .shrink()
        .on_press(move |app: &mut App, tx: &mut Tx| {
            let reading = app.meter.reading();
            let mut busy = String::new();
            for (name, history) in [("CPU", &reading.cpu), ("GPU", &reading.gpu)] {
                if let Some(now) = history.back() {
                    busy.push_str(&format!(" {name} {now}%."));
                }
            }
            app.say(
                format!(
                    "Context: {used} of {size} tokens ({:.0}%).{busy}",
                    share * 100.0
                ),
                tx,
            )
        })
        .child(ProgressCircle::new(share).size(18.0).build(&tint).shrink())
        .children((!compact).then(|| {
            label(
                format!("{} / {}", short_count(used), short_count(size)),
                11.0,
                pal.secondary,
            )
            .shrink()
        }))
}

fn download_strip(app: &App, pal: &Pal) -> Option<El> {
    let id = app.library.downloading()?;
    let state = app.state.read();
    let progress = state.downloads.get(id)?;
    let name = state
        .find_model(id)
        .map_or_else(|| "Model".into(), |m| m.name);
    let more = app.library.active_downloads() + app.library.queued_downloads() - 1;
    let title = if more > 0 {
        format!("Downloading {name} and {more} more")
    } else {
        format!("Downloading {name}")
    };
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
            .child(label(title, 12.0, pal.text).truncate().min_w(0.0))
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
            .h(44.0)
            .radius(22.0)
            .on_press(|app: &mut App, tx: &mut Tx| app.new_chat(tx)),
    );
    if crate::pagelib::count() > 0 {
        list = list.child(
            button(pal, "history-pages", "Saved pages", Kind::Secondary)
                .w_full()
                .h(44.0)
                .radius(22.0)
                .on_press(|app: &mut App| app.sheet = Some(Sheet::Pages)),
        );
    }
    if state.sessions.is_empty() {
        return list.child(
            col()
                .w_full()
                .items_center()
                .py(28.0)
                .gap(8.0)
                .child(icon(&icons::HISTORY, 24.0).color(pal.muted))
                .child(label("Your chats will appear here.", 13.0, pal.muted)),
        );
    }
    if state.sessions.len() > 5 {
        list = list.child(
            TextInput::new(&app.history_search)
                .placeholder("Search chats")
                .on_edit(|app: &mut App| &mut app.history_search)
                .build(kit)
                .w_full(),
        );
    }
    let needle = app.history_search.text.trim().to_lowercase();
    let today = chrono::Local::now().date_naive();
    let mut group = "";
    let mut shown = 0;
    for session in &state.sessions {
        let found = needle.is_empty()
            || session.title.to_lowercase().contains(&needle)
            || session
                .messages
                .iter()
                .any(|m| m.body.to_lowercase().contains(&needle));
        if !found {
            continue;
        }
        shown += 1;
        let updated = chrono::DateTime::from_timestamp(session.updated_at, 0)
            .map(|t| t.with_timezone(&chrono::Local));
        let age = updated.map_or(0, |t| (today - t.date_naive()).num_days());
        let heading = match age {
            ..=0 => "Today",
            1 => "Yesterday",
            2..=6 => "This week",
            _ => "Earlier",
        };
        if heading != group {
            group = heading;
            list = list.child(label(heading, 12.0, pal.muted).px(6.0).pt(10.0));
        }
        let when = updated.map_or_else(String::new, |t| {
            t.format(if age <= 0 { "%H:%M" } else { "%e %b" })
                .to_string()
        });
        let detail = match &session.model_name {
            Some(model) => format!("{when} · {model}"),
            None => when,
        };
        let (open_id, delete_id) = (session.id.clone(), session.id.clone());
        let current = session.id == app.chat.session_id;
        let swipe_id = session.id.clone();
        let mut line = row()
            .key(format!("session-{}", session.id))
            .w_full()
            .min_h(56.0)
            .gap(6.0)
            .center_y()
            .fill(if current { pal.accent_soft } else { pal.card })
            .child(
                col()
                    .key(format!("open-{}", session.id))
                    .role("button")
                    .label(session.title.clone())
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .px(14.0)
                    .py(10.0)
                    .gap(3.0)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&open_id, tx))
                    .child(
                        label(
                            session.title.clone(),
                            14.0,
                            if current { pal.accent } else { pal.text },
                        )
                        .w_full()
                        .truncate(),
                    )
                    .child(label(detail, 11.5, pal.muted).w_full().truncate()),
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
                .radius(16.0)
                .clip_rounded(16.0)
                .child(swipe),
        );
    }
    if shown == 0 {
        list = list.child(label("No chat matches.", 13.0, pal.muted).px(6.0).py(14.0));
    } else if super::MOBILE {
        list = list.child(
            label("Swipe a chat left to delete it.", 11.5, pal.muted)
                .px(6.0)
                .pt(6.0),
        );
    }
    list
}

pub fn delete_chat(app: &mut App, id: &str, tx: &mut Tx) {
    app.chat.delete_session(id, &app.state);
    app.say("Chat deleted", tx);
}

pub fn session_menu(app: &App, kit: &Kit, shell: El, layer: &mut Vec<El>) -> El {
    let target = app.chat_menu.clone();
    let point = target
        .as_ref()
        .map(|(_, x, y)| rune::PointerPress { x: *x, y: *y });
    let mut menu =
        context_menu("session-menu", shell, point).on_close(|app: &mut App| app.chat_menu = None);
    if let Some((id, _, _)) = target {
        let (open, export) = (id.clone(), id.clone());
        menu = menu
            .item(MenuItem::new("Open").icon(&icons::CHAT).on_select_tx(
                move |app: &mut App, tx: &mut Tx| {
                    app.chat_menu = None;
                    app.open_session(&open, tx);
                },
            ))
            .item(
                MenuItem::new("Export as Markdown")
                    .icon(&icons::SHARE)
                    .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                        app.chat_menu = None;
                        app.export_chat(&export, tx);
                    }),
            )
            .item(
                MenuItem::new("Delete chat")
                    .icon(&icons::TRASH)
                    .danger(true)
                    .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                        app.chat_menu = None;
                        delete_chat(app, &id, tx);
                    }),
            );
    }
    menu.build(kit, layer).w_full().h_full()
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
        let shown = if message.user {
            message.body.clone()
        } else {
            reasoning::answer(&message.body).to_string()
        };
        let body = shown.clone();
        menu = menu.item(MenuItem::new("Copy").icon(&icons::COPY).on_select_tx(
            move |app: &mut App, tx: &mut Tx| {
                app.menu = None;
                app.card_action(GenUiAction::CopyText(body.clone()), tx);
            },
        ));
        if !message.user {
            let details = full_text(message);
            menu = menu.item(
                MenuItem::new("Copy with steps")
                    .icon(&icons::COPY)
                    .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                        app.menu = None;
                        app.card_action(GenUiAction::CopyText(details.clone()), tx);
                    }),
            );
        }
        let body = shown.clone();
        menu = menu.item(
            MenuItem::new("Save to Memory")
                .icon(&icons::MEMORY)
                .on_select_tx(move |app: &mut App, tx: &mut Tx| {
                    app.menu = None;
                    app.card_action(GenUiAction::SaveMemory(body.clone()), tx);
                }),
        );
        let body = shown;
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
    menu.build(kit, layer).w_full().h_full()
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
            .min_h(64.0)
            .px(14.0)
            .py(10.0)
            .gap(12.0)
            .radius(18.0)
            .center_y()
            .fill(if on { pal.accent_soft } else { pal.card })
            .hover(pal.raised)
            .press_scale(0.98)
            .on_press(move |app: &mut App, tx: &mut Tx| app.select_model(id.clone(), tx))
            .child(super::models::maker_logo(app, pal, &model.repo, 40.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(3.0)
                    .child(
                        label(
                            model
                                .name
                                .split(" · ")
                                .next()
                                .unwrap_or(&model.name)
                                .to_string(),
                            14.0,
                            if on { pal.accent } else { pal.text },
                        )
                        .w_full()
                        .truncate(),
                    )
                    .child(label(
                        format!("{} · {}", model.size_label, model.quant),
                        11.5,
                        pal.muted,
                    )),
            );
        if on {
            line = line.child(icon(&icons::CHECK, 18.0).color(pal.accent));
        }
        list = list.child(line);
    }
    list.child(
        button(pal, "switcher-browse", "Browse models", Kind::Secondary)
            .w_full()
            .h(44.0)
            .radius(22.0)
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.sheet = None::<Sheet>;
                app.go(Tab::Models, tx);
            }),
    )
}

fn full_text(message: &crate::chat::Message) -> String {
    let mut out = String::new();
    if !message.steps.is_empty() {
        out.push_str("Steps:\n");
    }
    for (at, step) in message.steps.iter().enumerate() {
        out.push_str(&format!("{}. {} [{:?}]", at + 1, step.label, step.status));
        if let Some(detail) = &step.detail {
            out.push_str(&format!(" - {detail}"));
        }
        out.push('\n');
        if let Some(call) = &step.call {
            out.push_str(&format!("   call: {} {}\n", call.tool, call.arguments));
        }
        if let Some(output) = &step.output {
            let shown: String = output.chars().take(1500).collect();
            out.push_str(&format!("   result: {shown}\n"));
        }
    }
    if !message.body.is_empty() {
        out.push_str("\nReply as written:\n");
        out.push_str(&message.body);
        out.push('\n');
    }
    for block in &message.blocks {
        if let Ok(text) = serde_json::to_string(block) {
            let shown: String = text.chars().take(3000).collect();
            out.push_str(&format!("\nCard: {shown}\n"));
        }
    }
    out
}
