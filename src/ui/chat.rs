use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown, MenuItem, TextArea, context_menu};

use super::logo::mark;
use super::motion::{arrive, chevron, unfold};
use super::settings::Page;
use super::surface;
use super::theme::{Kind, Pal, button, display, icon_button, label};
use super::{App, COLUMN, Layout, Sheet, Tab, cards, composer, downloaded, icons, marks};
use crate::chat::Message;
use crate::cloud::{self, Service};
use crate::device::human_bytes;
use crate::genui::{GenUiAction, Picture, SuggestionChip, UiBlock};
use crate::models::ModelInfo;
use crate::reasoning;
use crate::surface::{Part, caption_pictures, live_links, places_pictures, split};

mod after;
mod asks;
mod branch;
mod steps;
mod trouble;

pub(super) use asks::view as asking;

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
        .children(layout.strip.then(|| super::browse::strip(app, pal)))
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
    let card = |index: usize, block: &UiBlock| cards::block(app, pal, kit, block, &format!("{key}-b{index}"), width);
    let direct = message.model_tag.as_deref() == Some(DIRECT);
    let hidden = |block: &UiBlock| !direct && block.is_evidence();
    let evidence: Vec<(usize, &UiBlock)> = message.blocks.iter().enumerate().filter(|(_, block)| hidden(block)).collect();
    let plan = message.blocks.iter().find_map(|block| match block {
        UiBlock::Plan { steps, done } => Some((steps.as_slice(), *done)),
        _ => None,
    });
    let parts = reasoning::split(&message.body);
    let answer = parts.answer;
    let drawn = app.state.read().settings.show_cards;
    let wrong = (!message.streaming).then(|| trouble::view(app, pal, &message.body, &key, last)).flatten();
    let pieces = if drawn && wrong.is_none() { split(answer) } else { Vec::new() };
    let told = !message.streaming && evidence.len() <= TOLD && pieces.iter().all(|piece| matches!(piece, Part::Markdown(_)));
    let inside = if told || message.streaming { Vec::new() } else { evidence.iter().map(|(index, block)| card(*index, block)).collect() };
    let steps = steps::Told { app, pal, kit, message, key: &key, plan, last };
    reply = reply.children(steps.view(inside));
    if let Some(ask) = message.ask.as_ref().filter(|_| message.streaming) {
        reply = reply.child(asks::view(app, pal, kit, ask, &key));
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
    if !parts.thought.is_empty() || parts.thinking {
        reply = reply.child(thought(pal, message, parts.thought, parts.thinking, &key));
    }
    let changes = crate::page::changing(answer).filter(|_| message.streaming);
    let (answer, pieces) = match changes {
        Some((said, count)) => {
            reply = reply.child(super::pages::changing(pal, kit, count));
            (said, if drawn { split(said) } else { pieces })
        }
        None => (answer, pieces),
    };
    caption_pictures(answer, &mut pictures);
    for (index, block) in message.blocks.iter().enumerate() {
        let apart = matches!(
            block,
            UiBlock::Gallery { .. } | UiBlock::Sources { .. } | UiBlock::Plan { .. } | UiBlock::App(_) | UiBlock::Changed { .. } | UiBlock::Saved { .. } | UiBlock::Trial { .. }
        );
        if !hidden(block) && !apart {
            reply = reply.child(card(index, block));
        }
    }
    if drawn {
        for (index, block) in message.blocks.iter().enumerate() {
            if let UiBlock::App(shown) = block {
                reply = reply.children(super::apps::view(app, pal, message, index, shown, width));
            }
        }
    }
    if !message.streaming && answer.trim().is_empty() && !parts.thought.is_empty() {
        let words = "The model only returned its reasoning. Ask again, or turn off Thinking in Settings.";
        reply = reply.child(label(words, 13.0, pal.muted).wrap_anywhere());
    }
    let failed = wrong.is_some();
    if let Some(wrong) = wrong {
        reply = reply.child(wrong);
    } else if drawn {
        let count = pieces.len();
        for (index, piece) in pieces.into_iter().enumerate() {
            reply = reply.child(match piece {
                Part::Markdown(text) => markdown(kit, text, &format!("{key}-md{index}")),
                Part::Surface(nodes) => {
                    let scope = format!("{key}-ui{index}");
                    let growing = message.streaming && index + 1 == count && crate::surface::unfinished(answer);
                    surface::view(app, pal, kit, &nodes, &scope, width, &pictures, growing).transition(arrive())
                }
                Part::Page(html) => super::pages::view(app, pal, kit, message, index, &html, width, last),
            });
        }
    } else if !answer.is_empty() {
        reply = reply.child(markdown(kit, answer.to_string(), &format!("{key}-md")));
    }
    if told && !evidence.is_empty() {
        reply = reply.child(cards::topics(app, pal, kit, &evidence, &key, width));
    }
    for (index, block) in message.blocks.iter().enumerate().filter(|(_, block)| matches!(block, UiBlock::Trial { .. })) {
        reply = reply.child(card(index, block));
    }
    reply = reply.children(cards::changed::all(app, pal, message, &key));

    if message.streaming {
        return reply;
    }
    if drawn {
        for (index, link) in live_links(answer).iter().enumerate() {
            reply = reply.child(super::pages::link(app, pal, message, index, link, width));
        }
    }
    let placed = drawn && places_pictures(answer, pictures.len());
    let (shown, used): (Vec<_>, Vec<_>) =
        message.blocks.iter().enumerate().filter(|(_, block)| matches!(block, UiBlock::Gallery { .. } | UiBlock::Sources { .. })).partition(|(_, block)| matches!(block, UiBlock::Gallery { .. }));
    for (index, block) in shown.into_iter().filter(|_| !placed).chain(used) {
        reply = reply.child(card(index, block));
    }
    if !failed {
        reply = reply.child(after::view(app, pal, message, answer, &key, last));
    }
    if last && let Some(lesson) = app.lesson() {
        reply = reply.child(after::offer(pal, &lesson, &key));
    }
    if last && drawn {
        let items: Vec<SuggestionChip> = app
            .follow
            .questions(&app.chat.session_id, id)
            .into_iter()
            .enumerate()
            .map(|(i, question)| SuggestionChip { id: format!("next-{id}-{i}"), label: question.clone(), prompt: question })
            .collect();
        if !items.is_empty() {
            reply = reply.child(cards::block(app, pal, kit, &UiBlock::Suggestions { items }, &format!("{key}-next"), width));
        }
    }
    reply
}

const DIRECT: &str = "On-device tools";
const TOLD: usize = 3;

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
