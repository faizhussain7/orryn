use std::time::Instant;

use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{
    Kit, Markdown, MenuItem, Skeleton, Spinner, TextArea,
    context_menu,
};

use super::logo::mark;
use super::motion::{arrive, chevron, step as step_in, swap, unfold};
use super::settings::Page;
use super::surface;
use super::theme::{Kind, Pal, button, display, icon_button, label, marked, panel, pill};
use super::{App, COLUMN, Layout, Sheet, Tab, cards, composer, downloaded, icons, marks};
use crate::agent::{AgentStep, Answer, StepKind, StepStatus};
use crate::chat::Message;
use crate::cloud::{self, Service};
use crate::device::human_bytes;
use crate::files::{Saved, undone};
use crate::genui::{GenUiAction, Picture, SuggestionChip, UiBlock};
use crate::models::ModelInfo;
use crate::reasoning;
use crate::skills::lesson::Lesson;
use crate::surface::{Part, caption_pictures, live_links, places_pictures, split};
use crate::tools::{Always, Approval};

mod branch;

const INPUT: f32 = 150.0;

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let width = (layout.content_w - 28.0).min(COLUMN);

    let below = app.footer_height + layout.over_dock;
    let room = (layout.height - layout.under_bar - layout.over_dock - INPUT).max(INPUT);
    let solid = super::pages::INLINE && app.pages.visible() && !app.chat.messages.is_empty();

    let desk = layout.wide && app.chat.messages.is_empty();
    let body = if desk {
        super::home::desk(app, pal, width, dock(app, pal, kit, layout, width.min(720.0), room))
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
            list = list.children(branch::mark(app, pal, message.id, width));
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
            dock(app, pal, kit, layout, width, room)
                .pb(8.0)
                .on_layout(|app: &mut App, [_, _, _, height]| app.footer_height = height),
        );
    page.child(footer)
}

fn dock(app: &App, pal: &Pal, kit: &Kit, layout: Layout, width: f32, room: f32) -> El {
    let opens_down = layout.wide && app.chat.messages.is_empty();
    let mut footer = col().w(width).gap(8.0).shrink();
    if let Some(strip) = download_strip(app, pal) {
        footer = footer.child(strip);
    }
    footer = footer.children(super::bench::strip(app, pal)).children(super::photos::notice(app, pal));
    footer
        .children(easing(app, pal))
        .children(layout.strip.then(|| super::browse::strip(pal)))
        .child(composer::view(app, pal, kit, width, room, opens_down))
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
                    .child(label(note, 12.0, pal.muted).grow(1.0).min_w(0.0).wrap_anywhere())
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
        self.ahead.stop();
        self.follow.stop();
        if self.chat.edit(id, &text, &self.state, wake) {
            self.editing = None;
            self.tap(tx);
            tx.scroll_to_bottom("transcript");
        }
    }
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
                            .wrap_anywhere()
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
            .children(message.blocks.iter().enumerate().filter(|(_, block)| matches!(block, UiBlock::Changed { .. })).map(
                |(index, block)| cards::block(app, pal, kit, block, &format!("{key}-b{index}"), width),
            ))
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
                UiBlock::Gallery { .. } | UiBlock::Sources { .. } | UiBlock::Plan { .. } | UiBlock::App(_)
            )
        {
            reply = reply.child(card(index, block));
        }
    }
    if app.state.read().settings.show_cards {
        for (index, block) in message.blocks.iter().enumerate() {
            if let UiBlock::App(shown) = block {
                reply = reply.children(super::apps::view(app, pal, message, index, shown, width));
            }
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
            .wrap_anywhere(),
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
        reply = reply.children(undo_all(pal, message, &key));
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
        if !app.chat.pending() {
            actions = actions.child(
                icon_button(pal, format!("{key}-branch"), &icons::BRANCH, branch::NAME)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.branch_chat(id, tx)),
            );
        }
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
        if last && let Some(lesson) = app.lesson() {
            reply = reply.child(lesson_offer(pal, &lesson, &key));
        }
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

fn lesson_offer(pal: &Pal, lesson: &Lesson, key: &str) -> El {
    let (words, act) = match &lesson.better {
        Some(name) => (format!("Not everything went well with the skill {name}. Orryn can add what worked."), "Improve it"),
        None => ("Orryn can keep these steps as a skill and do this again your way.".to_string(), "Keep as a skill"),
    };
    row()
        .key(format!("{key}-lesson"))
        .w_full()
        .shrink()
        .gap(10.0)
        .py(10.0)
        .px(14.0)
        .radius(16.0)
        .fill(pal.raised.alpha(0.5))
        .center_y()
        .flex_wrap()
        .transition(arrive())
        .child(label(words, 13.0, pal.secondary).grow(1.0).min_w(180.0).wrap_anywhere())
        .child(
            row()
                .gap(4.0)
                .shrink()
                .child(
                    button(pal, format!("{key}-lesson-keep"), act, Kind::Secondary)
                        .on_press(|app: &mut App, tx: &mut Tx| app.keep_lesson(tx)),
                )
                .child(
                    button(pal, format!("{key}-lesson-skip"), "Not now", Kind::Ghost)
                        .on_press(|app: &mut App| app.settle_lesson()),
                ),
        )
}

fn undo_all(pal: &Pal, message: &Message, key: &str) -> Option<El> {
    let kept: Vec<Vec<Saved>> = message.blocks.iter().map(UiBlock::undoes).filter(|kept| !kept.is_empty()).collect();
    let left = kept.iter().filter(|kept| !undone(kept)).count();
    let all: Vec<Saved> = kept.into_iter().flatten().collect();
    (left > 1).then(|| {
        let undo = marked(pal, format!("{key}-undo-all"), &icons::HISTORY, "Undo everything", Kind::Secondary)
            .on_press(move |app: &mut App, tx: &mut Tx| app.card_action(GenUiAction::Undo(all.clone()), tx));
        row().w_full().child(undo.shrink())
    })
}

fn question(pal: &Pal, ask: &Approval, buttons: El, key: &str) -> El {
    panel(pal)
        .key(format!("{key}-ask{}", ask.id))
        .transition(arrive())
        .shrink()
        .gap(12.0)
        .child(label(ask.text.clone(), 15.0, pal.text).w_full().wrap_anywhere().selectable(true))
        .child(buttons)
        .children(ask.note.as_ref().map(|note| label(note.clone(), 12.0, pal.muted).w_full().wrap_anywhere()))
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
    let mut buttons = row().w_full().gap(8.0).flex_wrap();
    if !ask.choices.is_empty() {
        let picks = ask.buttons("").into_iter().map(|one| {
            let look = if one.answer == Answer::Yes { Kind::Ghost } else { Kind::Secondary };
            choice(&format!("answer{}-", one.answer.code()), one.title, look, one.answer, None)
        });
        return question(pal, ask, buttons.children(picks), key);
    }
    buttons = buttons.child(choice("yes", ask.accept.into(), Kind::Primary, Answer::Yes, None));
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
        .child(label(ask.title, 14.0, pal.text).w_full().wrap_anywhere())
        .child(
            col()
                .w_full()
                .padding(10.0)
                .radius(10.0)
                .fill(pal.raised)
                .child(
                    label(ask.text.clone(), 12.5, pal.text)
                        .w_full()
                        .wrap_anywhere()
                        .selectable(true),
                ),
        );
    if let Some(note) = &ask.note {
        card = card.child(label(note.clone(), 12.0, pal.muted).w_full().wrap_anywhere());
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
        .wrap_anywhere(true)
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
        StepKind::Asked => &icons::CHAT,
        StepKind::Web => &icons::WEB,
        StepKind::File => &icons::FILE,
        StepKind::Model => &icons::MODELS,
        StepKind::Generate => &icons::SPARK,
        StepKind::Helper => &icons::HELPER,
        StepKind::Code => &icons::CODE,
        StepKind::Said => &icons::CHAT,
        StepKind::Routine => &icons::ROUTINE,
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
                .wrap_anywhere()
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
                .wrap_anywhere()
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

fn added(pal: &Pal, step: &AgentStep, key: String) -> El {
    let waits = step.status == StepStatus::Running;
    let words = col()
        .max_w(420.0)
        .min_w(0.0)
        .px(14.0)
        .py(9.0)
        .radius(18.0)
        .fill(pal.accent_soft)
        .child(label(step.label.clone(), 13.5, pal.text).wrap_anywhere().selectable(true));
    col()
        .key(key)
        .label(format!("You said: {}", step.label))
        .w_full()
        .py(5.0)
        .gap(3.0)
        .items_end()
        .transition(arrive())
        .child(words)
        .children(waits.then(|| label("Orryn reads this next", 11.0, pal.muted).px(6.0).role("status")))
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
    let spoken = |step: &AgentStep| step.kind == StepKind::Said;
    let places: Vec<usize> = (0..message.steps.len()).filter(|at| !spoken(&message.steps[*at])).collect();
    let total = places.len();
    let trail = |from: usize| {
        let mut lines = Vec::new();
        let mut joins = false;
        for (at, step) in message.steps.iter().enumerate() {
            if spoken(step) {
                lines.push(added(pal, step, format!("{key}-said{at}")));
                joins = false;
                continue;
            }
            if at < from {
                continue;
            }
            let left = if step.inner { NODE + 10.0 } else { 0.0 };
            if std::mem::replace(&mut joins, true) {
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
        let hidden = if message.steps_open { 0 } else { total.saturating_sub(LATEST) };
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
        return block.children(trail(places.get(hidden).copied().unwrap_or_default()));
    }
    if message.streaming {
        let current = message
            .steps
            .iter()
            .rev()
            .find(|s| s.status == StepStatus::Running && !spoken(s))
            .or_else(|| places.last().map(|at| &message.steps[*at]));
        let line = match current {
            Some(step) => step_line(pal, kit, step)
                .key(format!("{key}-now-{}", step.label))
                .transition(step_in())
                .role("status"),
            None => col().w_full(),
        };
        return match total < message.steps.len() {
            true => col().w_full().gap(6.0).child(line).children(trail(usize::MAX)),
            false => line,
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
    } else {
        block = block.children(trail(usize::MAX));
    }
    block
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
        let id = message.id;
        if !app.chat.pending() {
            menu = menu.item(MenuItem::new(branch::NAME).icon(&icons::BRANCH).on_select_tx(
                move |app: &mut App, tx: &mut Tx| {
                    app.menu = None;
                    app.branch_chat(id, tx);
                },
            ));
        }
        if message.user {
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

fn choice(pal: &Pal, model: &ModelInfo, on: bool, mark: El, detail: String) -> El {
    let id = model.id.clone();
    let name = model.name.split(" · ").next().unwrap_or(&model.name).to_string();
    row()
        .key(format!("use-{}", model.id))
        .role("button")
        .a11y_selected(on)
        .label(format!("{name}, {detail}"))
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
        .child(mark)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(label(name, 14.0, if on { pal.accent } else { pal.text }).w_full().truncate())
                .child(label(detail, 11.5, pal.muted).w_full().truncate()),
        )
        .children(on.then(|| icon(&icons::CHECK, 18.0).color(pal.accent)))
}

fn cloud_choice(app: &App, pal: &Pal, model: &ModelInfo, on: bool) -> El {
    let (detail, glyph, near) = {
        let state = app.state.read();
        match state.cloud(&model.id) {
            Some((account, offer)) if account.mine() => {
                let traits = super::settings::traits(offer);
                let detail = if offer.via.is_empty() { traits } else { format!("Through {} · cloud", offer.via) };
                (detail, marks::device(&account.system), crate::link::near_now(account))
            }
            Some((account, offer)) => {
                let left = cloud::left(&account.id).filter(|left| offer.free || !left.free_only);
                let detail = match left.and_then(|left| left.words()) {
                    _ if account.service == Service::ChatGpt => "Using ChatGPT plan".to_string(),
                    Some(left) => format!("{} · {left}", account.name),
                    None if account.here(offer) => format!("{} · your own network", account.name),
                    None => account.name.clone(),
                };
                (detail, marks::of(account.service), true)
            }
            None => (model.author.clone(), &icons::CLOUD, true),
        }
    };
    let mark = super::settings::rows::tile(pal, glyph, 40.0, if near { pal.text } else { pal.muted });
    choice(pal, model, on, mark, detail)
}

fn group_title(pal: &Pal, title: &str, near: Option<bool>) -> El {
    let mut line = row().w_full().px(4.0).pt(10.0).pb(2.0).gap(8.0).center_y().child(label(title, 12.5, pal.secondary).truncate().min_w(0.0));
    if let Some(near) = near {
        let (words, ink) = if near { ("Connected", pal.success) } else { ("Not reachable now", pal.muted) };
        line = line.child(row().size(6.0, 6.0).radius(3.0).shrink().fill(ink)).child(label(words, 12.0, ink).shrink());
    }
    line
}

pub fn switcher(app: &App, pal: &Pal) -> El {
    let models = downloaded(app);
    let several = models.len() > 1;
    let (active, groups, on_plan) = {
        let state = app.state.read();
        let on_plan = state.in_cloud().is_some_and(|(account, _)| account.service == Service::ChatGpt);
        let (near, far): (Vec<_>, Vec<_>) = state
            .cloud_picks()
            .into_iter()
            .partition(|model| state.cloud(&model.id).is_some_and(|(account, _)| account.mine()));
        let mut groups: Vec<(String, Option<bool>, Vec<ModelInfo>)> = state
            .computers()
            .map(|account| {
                let own = |model: &&ModelInfo| state.cloud(&model.id).is_some_and(|(one, _)| one.id == account.id);
                (format!("On {}", account.name), Some(crate::link::near_now(account)), near.iter().filter(own).cloned().collect())
            })
            .collect();
        groups.push(("In the cloud".into(), None, far));
        groups.retain(|(_, _, models)| !models.is_empty());
        (state.settings.active_model.clone(), groups, on_plan)
    };
    let mut list = col().w_full().gap(6.0);
    if !groups.is_empty() {
        list = list.child(group_title(pal, "On this device", None).pt(0.0));
    }
    if models.is_empty() {
        list = list.child(label("No models on this device yet.", 12.5, pal.secondary));
    }
    for model in models {
        let on = active.as_ref() == Some(&model.id);
        let mark = super::models::maker_logo(app, pal, &model.repo, 40.0);
        list = list.child(choice(pal, &model, on, mark, format!("{} · {}", model.size_label, model.quant)));
    }
    for (title, near, picks) in groups {
        list = list.child(group_title(pal, &title, near));
        list = list.children(picks.iter().map(|model| cloud_choice(app, pal, model, active.as_ref() == Some(&model.id))));
    }
    let wide = |key: &str, title: &str| button(pal, key, title, Kind::Secondary).grow(1.0).h(44.0).radius(22.0);
    if on_plan {
        list = list.child(row().w_full().child(
            wide("switcher-usage", "Manage ChatGPT usage")
                .on_press(|app: &mut App, tx: &mut Tx| app.visit(Service::ChatGpt.facts().keys, tx)),
        ));
    }
    let compare = wide("switcher-compare", "Compare two").on_press(|app: &mut App, tx: &mut Tx| app.open_compare(tx));
    list.child(
        row()
            .w_full()
            .pt(4.0)
            .gap(8.0)
            .children(several.then_some(compare))
            .child(wide("switcher-browse", "Browse models").on_press(|app: &mut App, tx: &mut Tx| {
                app.sheet = None::<Sheet>;
                app.go(Tab::Models, tx);
            }))
            .child(wide("switcher-cloud", "Cloud models").on_press(|app: &mut App, tx: &mut Tx| {
                app.sheet = None::<Sheet>;
                app.open_setting(Page::Cloud, tx);
            })),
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
