use std::collections::VecDeque;
use std::time::Instant;

use rune::{El, ScrollSpec, Transition, Tx, col, el, icon, row};
use rune_kit::{
    Kit, Markdown, MenuItem, ProgressCircle, Skeleton, Spinner, TextArea,
    context_menu,
};

use super::logo::mark;
use super::motion::{arrive, chevron, step as step_in, swap, unfold};
use super::surface;
use super::theme::{Kind, Pal, button, display, icon_button, label, panel, pill};
use super::{App, COLUMN, Layout, Sheet, Tab, cards, downloaded, icons};
use crate::access::Access;
use crate::agent::{AgentStep, Answer, StepKind, StepStatus};
use crate::chat::Message;
use crate::device::human_bytes;
use crate::genui::{GenUiAction, Picture, SuggestionChip, UiBlock};
use crate::meter::HISTORY;
use crate::reasoning;
use crate::surface::{Part, caption_pictures, live_links, places_pictures, split};
use crate::thinking::Thinking;
use crate::tools::{Always, Approval};

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);

    let below = app.footer_height + layout.over_dock;
    let solid = super::pages::INLINE && app.pages.visible() && !app.chat.messages.is_empty();

    let desk = layout.wide && app.chat.messages.is_empty();
    let body = if desk {
        super::home::desk(app, pal, width, dock(app, pal, kit, width.min(720.0)))
    } else if app.chat.messages.is_empty() {
        super::home::view(app, pal, width, layout)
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

    let page = col().w_full().h_full().items_center().child(transcript);
    if desk {
        return page;
    }
    let footer = col()
        .key("footer")
        .pin(Some(0.0), None, Some(0.0), Some(layout.over_dock))
        .items_center()
        .child(
            dock(app, pal, kit, width)
                .pb(8.0)
                .on_layout(|app: &mut App, [_, _, _, height]| app.footer_height = height),
        );
    page.child(footer)
}

fn dock(app: &App, pal: &Pal, kit: &Kit, width: f32) -> El {
    let mut footer = col().w(width).gap(8.0).shrink();
    if let Some(strip) = download_strip(app, pal) {
        footer = footer.child(strip);
    }
    if let Some((name, _)) = &app.chat.attachment {
        footer = footer.child(attachment_chip(pal, name));
    }
    footer = footer.children(super::photos::notice(app, pal));
    footer
        .children(easing(app, pal))
        .child(composer(app, pal, kit, width))
        .children(super::toast_line(app, pal, width))
}

fn easing(app: &App, pal: &Pal) -> Option<El> {
    let reason = crate::care::known().filter(|_| app.chat.pending() && app.state.read().settings.go_easy)?;
    Some(
        row()
            .key("easing")
            .w_full()
            .px(12.0)
            .gap(8.0)
            .center_y()
            .transition(arrive())
            .child(icon(&icons::HEAT, 15.0).color(pal.muted).shrink())
            .child(label(reason.note(), 12.5, pal.muted).min_w(0.0).truncate().role("status")),
    )
}

fn versions(app: &App, pal: &Pal, key: &str, id: u64) -> Option<El> {
    let (at, of) = app.chat.version(id).filter(|_| !app.chat.pending())?;
    let step = |name: &'static str, glyph: &'static rune::Icon, step: isize, able: bool| {
        icon_button(pal, format!("{key}-{glyph}", glyph = glyph.name), glyph, name)
            .size(30.0, 30.0)
            .radius(15.0)
            .opacity(if able { 1.0 } else { 0.35 })
            .on_press(move |app: &mut App, tx: &mut Tx| {
                if app.chat.show_version(id, step, &app.state) {
                    app.follow.stop();
                    app.tap(tx);
                }
            })
    };
    Some(
        row()
            .key(format!("{key}-versions"))
            .gap(2.0)
            .shrink()
            .center_y()
            .child(step("Earlier version", &icons::BACK, -1, at > 1))
            .child(label(format!("{at} of {of}"), 11.5, pal.muted))
            .child(step("Later version", &icons::NEXT, 1, at < of)),
    )
}

fn rewrite(app: &App, pal: &Pal, kit: &Kit, key: &str, width: f32, latest: bool) -> El {
    let field = TextArea::new(&app.rewriting)
        .label("Edit your message")
        .plain()
        .auto_grow(1, 10)
        .on_edit(|app: &mut App| &mut app.rewriting)
        .on_submit(|app: &mut App, tx| app.resend_edited(tx))
        .build(kit)
        .key("rewrite")
        .w_full();
    let note = if latest { "Your first version is kept" } else { "This version and what followed it are kept" };
    row().key(key.to_string()).w_full().justify_end().shrink().child(
        col()
            .w(width.min(620.0))
            .padding(8.0)
            .gap(6.0)
            .radius(22.0)
            .fill(pal.bubble)
            .border(1.0, pal.accent)
            .transition(arrive())
            .child(col().w_full().px(8.0).pt(4.0).child(field))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .pl(8.0)
                    .center_y()
                    .child(label(note, 12.0, pal.muted).grow(1.0).min_w(0.0).wrap())
                    .child(
                        button(pal, "rewrite-cancel", "Cancel", Kind::Ghost)
                            .on_press(|app: &mut App| app.editing = None),
                    )
                    .child(
                        button(pal, "rewrite-send", "Send", Kind::Primary)
                            .on_press(|app: &mut App, tx: &mut Tx| app.resend_edited(tx)),
                    ),
            ),
    )
}

impl App {
    fn edit_message(&mut self, id: u64, tx: &mut Tx) {
        let Some(message) = self.chat.messages.iter().find(|m| m.id == id && m.user) else {
            return;
        };
        self.rewriting = rune::TextEdit::new(message.body.clone());
        self.rewriting.set_caret(self.rewriting.text.len());
        self.editing = Some(id);
        tx.focus("rewrite", false);
    }

    fn resend_edited(&mut self, tx: &mut Tx) {
        let Some(id) = self.editing else {
            return;
        };
        let (text, wake) = (self.rewriting.text.clone(), self.wake());
        self.suggest.stop();
        self.follow.stop();
        if self.chat.edit(id, &text, &self.state, wake) {
            self.editing = None;
            self.tap(tx);
            tx.scroll_to_bottom("transcript");
        }
    }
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
        if app.editing == Some(id) {
            return rewrite(app, pal, kit, &key, width, last || app.chat.messages.last().is_some_and(|m| m.id == id + 1));
        }
        let line = row()
            .w_full()
            .justify_end()
            .gap(6.0)
            .shrink()
            .hover_group()
            .children((!app.chat.pending()).then(|| {
                icon_button(pal, format!("{key}-edit"), &icons::EDIT, "Edit")
                    .group_opacity(if app_touch() { 1.0 } else { 0.0 }, 1.0)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.edit_message(id, tx))
            }))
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
        let photos: Vec<Picture> = crate::photo::shown(&message.blocks).cloned().collect();
        return col()
            .key(key.clone())
            .w_full()
            .gap(6.0)
            .shrink()
            .transition(arrive())
            .children(super::photos::sent(app, pal, kit, &photos, &key, width))
            .child(line)
            .children(versions(app, pal, &key, id).map(|switch| row().w_full().justify_end().child(switch)));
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
            .children(versions(app, pal, &key, id))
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
                icon_button(pal, format!("{key}-retry"), &icons::RETRY, "Try again").on_press(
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
    let choice = |name: &str, title: String, look: Kind, answer: Answer, set: Option<Always>| {
        button(pal, format!("{key}-{name}{id}"), title, look).on_press(
            move |app: &mut App, tx: &mut Tx| {
                if let Some(always) = &set {
                    always.set(&app.state);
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
    if let Some(always) = &ask.always {
        buttons = buttons.child(choice(
            "always",
            always.label(ask.accept),
            Kind::Secondary,
            Answer::Yes,
            Some(always.clone()),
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

pub(super) fn markdown(kit: &Kit, source: String, key: &str) -> El {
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
        StepKind::Helper => &icons::HELPER,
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
            let left = if step.inner { NODE + 10.0 } else { 0.0 };
            if at > from {
                lines.push(
                    row().w_full().pl(left + NODE / 2.0 - 0.75).child(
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
                    .pl(left)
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
    let spent: u64 = message.steps.iter().filter(|s| !s.inner).filter_map(|s| s.elapsed_ms).sum();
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
        .on_input_paste(|app: &mut App, content, tx| app.pasted(content, tx))
        .build(kit)
        .key("composer")
        .w_full();

    let ready = !(app.composer.text.trim().is_empty() && app.chat.photos.is_empty());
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

    let attach = icon_button(pal, "attach", &icons::PLUS, "Attach a photo or file")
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
        .children(super::photos::tray(app, pal, kit))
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
            let id = message.id;
            menu = menu.item(MenuItem::new("Edit").icon(&icons::EDIT).on_select_tx(
                move |app: &mut App, tx: &mut Tx| {
                    app.menu = None;
                    app.edit_message(id, tx);
                },
            ));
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
    let several = downloaded(app).len() > 1;
    let compare = button(pal, "switcher-compare", "Compare two", Kind::Secondary)
        .grow(1.0)
        .h(44.0)
        .radius(22.0)
        .on_press(|app: &mut App, tx: &mut Tx| app.open_compare(tx));
    list.child(row().w_full().gap(8.0).children(several.then_some(compare)).child(
        button(pal, "switcher-browse", "Browse models", Kind::Secondary)
            .grow(1.0)
            .h(44.0)
            .radius(22.0)
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.sheet = None::<Sheet>;
                app.go(Tab::Models, tx);
            }),
    ))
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
