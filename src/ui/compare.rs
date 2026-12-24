use rune::{El, ScrollSpec, Tx, col, el, icon, row};
use rune_kit::Kit;

use super::models::maker_logo;
use super::theme::{self, Kind, Pal, button, chip, display, entry, field, icon_button, label, pill, strong};
use super::{App, COLUMN, Layout, Sheet, Tab, downloaded, icons};
use crate::compare::{Side, Stage};
use crate::models::ModelInfo;

const BESIDE: f32 = 620.0;
const ROOM: f32 = 1040.0;
const TRY: [&str; 3] = [
    "Explain how rainbows form, in simple words",
    "Write a polite email to move a meeting",
    "Plan a cheap dinner for four people",
];

impl App {
    pub fn open_compare(&mut self, tx: &mut Tx) {
        self.go(Tab::Models, tx);
        self.compare.open = true;
        tx.focus("compare-ask", false);
    }

    pub fn close_compare(&mut self) -> bool {
        self.compare.stop();
        std::mem::take(&mut self.compare.open)
    }

    fn rivals(&self) -> Option<[ModelInfo; 2]> {
        let active = self.state.read().settings.active_model.clone();
        self.compare.pair(&downloaded(self), active.as_ref())
    }

    fn run_compare(&mut self, tx: &mut Tx) {
        let question = self.versus.text.trim().to_string();
        let Some(pair) = self.rivals().filter(|_| !question.is_empty()) else {
            return;
        };
        if self.chat.pending() {
            return self.say("Wait for the reply in your chat to finish", tx);
        }
        self.suggest.stop();
        self.follow.stop();
        tx.blur();
        let wake = self.wake();
        self.compare.start(&question, pair, &self.state, wake);
        self.tap(tx);
    }
}

fn short(model: &ModelInfo) -> String {
    model.name.split(" · ").next().unwrap_or(&model.name).to_string()
}

fn back(pal: &Pal) -> El {
    icon_button(pal, "compare-back", &icons::BACK, "Back to Models").on_press(|app: &mut App, tx: &mut Tx| {
        app.close_compare();
        app.tap(tx);
    })
}

pub fn bar(app: &App, pal: &Pal) -> Option<El> {
    (app.tab == Tab::Models && app.compare.open).then(|| {
        row()
            .key("compare-bar")
            .grow(1.0)
            .min_w(0.0)
            .gap(4.0)
            .center_y()
            .child(back(pal))
            .child(display("Compare models", 22.0, pal.text).truncate())
    })
}

pub fn invite(pal: &Pal) -> El {
    row()
        .key("compare-open")
        .role("button")
        .label("Compare two models")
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
        .on_press(|app: &mut App, tx: &mut Tx| app.open_compare(tx))
        .child(icon(&icons::COMPARE, 20.0).color(pal.accent).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong("Compare two models", 14.0, pal.text))
                .child(label("Ask both the same question and keep the better one", 12.5, pal.muted).w_full().wrap()),
        )
        .child(icon(&icons::NEXT, 16.0).color(pal.muted).shrink())
}

fn status(side: &Side) -> Option<String> {
    match &side.stage {
        Stage::Waiting => Some("Answers after the first one".into()),
        Stage::Loading => Some("Opening the model".into()),
        Stage::Writing if side.answer().is_empty() => Some("Thinking".into()),
        Stage::Stopped if side.answer().is_empty() => Some("Stopped".into()),
        Stage::Done if side.answer().is_empty() => Some("It gave no answer".into()),
        Stage::Failed(problem) => Some(problem.clone()),
        _ => None,
    }
}

fn head(app: &App, pal: &Pal, at: usize, model: &ModelInfo) -> El {
    let busy = app.compare.running();
    let line = row()
        .key(format!("rival-{at}"))
        .role("button")
        .label(format!("Model {}, {}. Change it", at + 1, short(model)))
        .focusable(!busy)
        .w_full()
        .min_h(56.0)
        .padding(8.0)
        .gap(12.0)
        .radius(16.0)
        .center_y()
        .child(maker_logo(app, pal, &model.repo, 38.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong(short(model), 14.5, pal.text).w_full().truncate())
                .child(label(format!("{}, {}", model.size_label, model.quant), 12.0, pal.muted)),
        );
    if busy {
        return line;
    }
    line.hover(pal.raised)
        .press_scale(0.985)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.sheet = Some(Sheet::Rival(at));
            tx.request_poll();
        })
        .child(icon(&icons::DOWN, 14.0).color(pal.muted).shrink())
}

fn measure(pal: &Pal, side: &Side, faster: bool) -> Option<El> {
    if side.stage != Stage::Done || side.speed <= 0.0 {
        return None;
    }
    let mut facts = format!("{:.1} tok/s", side.speed);
    if let Some(wait) = side.first_word {
        facts.push_str(&format!(", started after {:.1} s", wait.as_secs_f32()));
    }
    Some(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(label(facts, 12.5, pal.muted).grow(1.0).min_w(0.0).wrap())
            .children(faster.then(|| chip("Faster", pal.accent, pal.accent_soft))),
    )
}

fn column(app: &App, pal: &Pal, kit: &Kit, at: usize, model: &ModelInfo, sides: &[Side]) -> El {
    let mut card = theme::panel(pal)
        .key(format!("compare-{at}"))
        .grow(1.0)
        .min_w(0.0)
        .padding(8.0)
        .child(head(app, pal, at, model));
    let Some(side) = sides.get(at) else {
        return card;
    };
    let mut body = col().w_full().px(8.0).pb(8.0).gap(14.0);
    if let Some(status) = status(side) {
        let failed = matches!(side.stage, Stage::Failed(_));
        body = body.child(label(status, 13.5, if failed { pal.danger } else { pal.muted }).w_full().wrap().role("status"));
    }
    if !side.answer().is_empty() {
        body = body.child(super::chat::markdown(kit, side.answer().to_string(), &format!("compare-text-{at}")));
    }
    let other = sides.get(1 - at).map_or(0.0, |other| other.speed);
    body = body.children(measure(pal, side, other > 0.0 && side.speed > other));
    if side.stage == Stage::Done && !app.compare.running() {
        let id = side.model.id.clone();
        let on = app.state.read().settings.active_model.as_ref() == Some(&id);
        body = body.child(if on {
            row()
                .h(36.0)
                .gap(8.0)
                .center_y()
                .child(icon(&icons::CHECK, 16.0).color(pal.accent))
                .child(label("You chat with this one", 13.0, pal.secondary))
        } else {
            row().child(button(pal, format!("compare-use-{at}"), "Use this one", Kind::Secondary).on_press(
                move |app: &mut App, tx: &mut Tx| {
                    app.select_model(id.clone(), tx);
                    app.say("Your chats now use this model", tx);
                },
            ))
        });
    }
    card = card.child(body);
    card
}

fn ask(app: &App, pal: &Pal, kit: &Kit) -> El {
    let running = app.compare.running();
    let input = field(
        pal,
        &app.versus,
        entry(&app.versus, "Ask both the same question")
            .on_edit(|app: &mut App| &mut app.versus)
            .on_submit(|app: &mut App, tx: &mut Tx| app.run_compare(tx))
            .build(kit)
            .key("compare-ask"),
    )
    .grow(1.0)
    .min_w(0.0);
    let act = if running {
        button(pal, "compare-stop", "Stop", Kind::Secondary).on_press(|app: &mut App| app.compare.stop())
    } else {
        let empty = app.versus.text.trim().is_empty();
        button(pal, "compare-go", "Compare", if empty { Kind::Secondary } else { Kind::Primary })
            .on_press(|app: &mut App, tx: &mut Tx| app.run_compare(tx))
    };
    row().w_full().gap(10.0).center_y().child(input).child(act.h(48.0).radius(24.0))
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, layout: Layout) -> El {
    let room = layout.content_w - 28.0;
    let beside = room >= BESIDE;
    let width = room.min(if beside { ROOM } else { COLUMN });
    let mut page = col()
        .w(width)
        .gap(14.0)
        .pt(14.0 + layout.under_bar)
        .pb(24.0 + layout.over_dock)
        .shrink();
    if layout.wide {
        page = page.child(
            row().w_full().gap(6.0).center_y().child(back(pal)).child(display("Compare models", 28.0, pal.text)),
        );
    }
    let page = match app.rivals() {
        None => page
            .child(label("You need two downloaded models to compare.", 14.0, pal.secondary).w_full().wrap())
            .child(row().child(button(pal, "compare-find", "Find another model", Kind::Primary).on_press(
                |app: &mut App, tx: &mut Tx| {
                    app.library.saved_only = false;
                    app.go(Tab::Models, tx);
                },
            ))),
        Some(pair) => {
            let sides = app.compare.sides();
            page = page.child(ask(app, pal, kit));
            if sides.is_empty() {
                page = page.child(row().w_full().gap(8.0).flex_wrap().children(TRY.into_iter().enumerate().map(
                    |(at, one)| {
                        pill(pal, format!("compare-try-{at}"), one, false).on_press(move |app: &mut App, tx: &mut Tx| {
                            app.versus = rune::TextEdit::new(one);
                            app.run_compare(tx);
                        })
                    },
                )));
            } else {
                page = page.child(label(app.compare.asked.clone(), 15.0, pal.text).w_full().wrap().px(4.0));
            }
            let cards = (0..2).map(|at| {
                let card = column(app, pal, kit, at, &pair[at], &sides);
                if beside { card.w((width - 14.0) / 2.0) } else { card }
            });
            let both = if beside { row().items_start() } else { col() };
            page.child(both.w_full().gap(14.0).children(cards)).child(
                label("They answer one after the other, so each gets the whole device.", 12.5, pal.muted)
                    .w_full()
                    .wrap()
                    .px(4.0),
            )
        }
    };
    col()
        .key("compare-scroll")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(page)
        .child(el())
}

pub fn rivals(app: &App, pal: &Pal, at: usize) -> El {
    let Some(pair) = app.rivals() else {
        return col();
    };
    let mut list = col().w_full().gap(6.0);
    for model in downloaded(app) {
        let on = pair[at].id == model.id;
        let (id, pair) = (model.id.clone(), pair.clone());
        list = list.child(
            row()
                .key(format!("rival-{}", model.id))
                .role("button")
                .a11y_selected(on)
                .label(model.name.clone())
                .focusable(true)
                .w_full()
                .min_h(60.0)
                .px(14.0)
                .py(8.0)
                .gap(12.0)
                .radius(18.0)
                .center_y()
                .shrink()
                .fill(if on { pal.accent_soft } else { pal.card })
                .hover(pal.raised)
                .press_scale(0.98)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.compare.choose(at, id.clone(), &pair);
                    app.sheet = None;
                    app.tap(tx);
                })
                .child(maker_logo(app, pal, &model.repo, 38.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(short(&model), 14.0, if on { pal.accent } else { pal.text }).w_full().truncate())
                        .child(label(format!("{}, {}", model.size_label, model.quant), 12.0, pal.muted)),
                )
                .children(on.then(|| icon(&icons::CHECK, 18.0).color(pal.accent).shrink())),
        );
    }
    list
}
