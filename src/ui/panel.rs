use std::sync::OnceLock;
use std::time::Duration;

use rune::{
    Align, AppHandle, Cx, DisplayTarget, Drag, El, Key, KeyPolicy, OverlayHandle, OverlayInput, OverlayLevel,
    OverlayOptions, OverlaySpec, ScreenEdge, ScrollSpec, TextEdit, Transition, Tx, col, el, icon, row,
};
use rune_kit::{Kit, Markdown};

use super::float::{Float, PAD, Room};
use super::motion::{self, arrive};
use super::theme::{Kind, Pal, TALL, button, entry, field, icon_button, label, strong};
use super::{App, SUMMON, icons, voice};
use crate::agent::Answer;
use crate::assistant::{Ask, Look, Step};
use crate::screen::show::Button;
use crate::timers::{Timer, clock, now};
use crate::voice::{Levels, Stage};

pub static APP: OnceLock<AppHandle<App>> = OnceLock::new();
pub static PANEL: OnceLock<OverlayHandle<Panel>> = OnceLock::new();

const WIDE: f32 = 440.0;
const SLIM: f32 = 372.0;
const SIZE: [f32; 2] = [WIDE + PAD * 2.0, 660.0];
const RING: f32 = 168.0;
const BADGE: f32 = 46.0;
const ROUND: f32 = 40.0;
const BEGUN: usize = 2;
const ASK: &str = "Ask Orryn";
const FADE: Duration = Duration::from_millis(160);

pub struct Panel {
    look: Look,
    levels: Levels,
    timers: Vec<Timer>,
    field: TextEdit,
    typing: bool,
    float: Float,
    docked: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            look: Look::default(),
            levels: Levels::default(),
            timers: Vec::new(),
            field: TextEdit::default(),
            typing: false,
            float: Float::new(SIZE, [SLIM, 380.0]),
            docked: false,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Shown {
    look: Look,
    timers: Vec<Timer>,
}

pub(super) fn tell(act: impl FnOnce(&mut App, &mut Tx) + Send + 'static) {
    if let Some(app) = APP.get() {
        app.update(act);
    }
}

fn leave() {
    tell(|app, tx| app.close_voice(tx));
}

fn send(panel: &mut Panel, tx: &mut Tx) {
    let text = panel.field.text.clone();
    panel.field.clear();
    if text.trim().is_empty() {
        return;
    }
    panel.typing = false;
    tx.blur();
    if let Some(handle) = PANEL.get() {
        handle.release_keys();
    }
    tell(move |app, tx| {
        app.voice.typing = false;
        app.voice_ask(&text, tx);
    });
}

fn write(panel: &mut Panel, tx: &mut Tx) {
    panel.typing = !panel.typing;
    let typing = panel.typing;
    if let Some(handle) = PANEL.get() {
        if typing {
            handle.request_keys();
            tx.focus("panel-field", false);
        } else {
            handle.release_keys();
        }
    }
    tell(move |app, tx| app.voice_write(typing, tx));
}

pub fn show(app: &App) {
    let Some(panel) = PANEL.get() else {
        return;
    };
    crate::screen::show::spoken(app.voice.floating);
    let hands = matches!(app.sight().look().stage, Stage::Thinking | Stage::Waiting) && crate::screen::show::working();
    let shows = app.voice.floating && !hands && !crate::screen::show::hidden();
    let next = shows.then(|| Shown { look: app.sight().look(), timers: app.spoken_timers() });
    let last = std::mem::replace(&mut *app.panel.lock(), next.clone());
    if last == next {
        return;
    }
    match (last, next) {
        (before, Some(Shown { look, timers })) => {
            let levels = app.voice.levels.clone();
            let first = before.is_none();
            panel.update(move |panel, tx| {
                panel.look = look;
                panel.timers = timers;
                panel.levels = levels;
                panel.typing &= !first;
                if first && let Some(room) = Room::find(0) {
                    panel.float.enter(room);
                }
                panel.settle(tx);
                tx.request_poll();
            });
            if first {
                panel.fade_in(FADE);
            }
        }
        (Some(_), None) => {
            panel.release_keys();
            panel.fade_out(FADE);
        }
        (None, None) => {}
    }
}

pub fn spec() -> OverlaySpec<Panel> {
    OverlaySpec::new("Orryn", (SIZE[0], SIZE[1]), view)
        .edge(ScreenEdge::Top)
        .margin(0.0)
        .align(Align::Center)
        .options(OverlayOptions {
            display: DisplayTarget::UnderPointer,
            level: OverlayLevel::AboveStatus,
            keys: KeyPolicy::OnDemand,
            input: OverlayInput::Regions,
            ..Default::default()
        })
        .release_gpu_after(Duration::from_secs(20))
        .poll(|panel, _, tx| {
            let next = panel.timers.iter().map(|timer| timer.left(now()).as_millis() as u64 % 1000 + 1).min();
            if let Some(next) = next {
                tx.wake_after(Duration::from_millis(next));
            }
            panel.settle(tx) || next.is_some()
        })
        .on_key(|panel, event, tx| {
            if event.key != Key::Escape {
                return false;
            }
            if panel.typing {
                write(panel, tx);
            } else {
                leave();
            }
            true
        })
}

fn view(panel: &Panel, _: &mut Cx<Panel>) -> El {
    let pal = Pal::new(true);
    let (float, inset) = (&panel.float, panel.float.room.inset);
    let docked = float.docked().then_some(inset);
    let ground = col().w_full().h_full().items_center();
    let ground = match docked {
        _ if float.low() => ground.justify_end().pb(PAD),
        Some(inset) => ground.pt(float.lead() - inset),
        None => ground.pt(float.lead()),
    };
    let above = docked.unwrap_or_default();
    ground.child(body(panel, docked, &pal, &pal.kit(), false).on_drag(pulled).on_layout(
        move |panel: &mut Panel, [_, _, _, high]| {
            panel.float.sized(wide(panel), high - above);
        },
    ))
}

fn pulled(panel: &mut Panel, drag: &mut Drag, tx: &mut Tx) {
    if panel.float.pull(drag) {
        tx.request_poll();
    }
}

fn round(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, name: &str) -> El {
    icon_button(pal, key, glyph, name).size(ROUND, ROUND).radius(ROUND / 2.0).fill(pal.raised).hover(pal.border).hit()
}

fn plain(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, name: &str) -> El {
    icon_button(pal, key, glyph, name).size(32.0, 32.0).radius(16.0).hit()
}

fn wide(panel: &Panel) -> f32 {
    if panel.told() { WIDE } else { SLIM }
}

fn ring(panel: &Panel, pal: &Pal, side: f32, still: bool) -> El {
    let stage = panel.look.stage;
    let name = match stage {
        Stage::Idle => "Talk",
        Stage::Listening => "Stop listening",
        _ => "Stop",
    };
    let ink = if stage == Stage::Idle && panel.look.muted { pal.muted } else { pal.accent };
    el().key("panel-ring")
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .hit()
        .size(side, side)
        .radius(side / 2.0)
        .shrink()
        .motion(motion::MOVE)
        .press_scale(0.95)
        .on_press(Panel::press)
        .child(voice::dial(&panel.levels, still, pal, stage, ink, side))
}

impl Panel {
    fn sends(&self) -> bool {
        self.typing && !self.field.text.trim().is_empty()
    }

    fn press(&mut self, tx: &mut Tx) {
        if self.sends() {
            return send(self, tx);
        }
        if self.typing {
            write(self, tx);
        }
        tell(|app, tx| app.voice_press(tx));
    }

    fn told(&self) -> bool {
        !self.look.answer.is_empty() || self.look.ask.is_some()
    }

    fn settle(&mut self, tx: &mut Tx) -> bool {
        if let Some(panel) = PANEL.get()
            && self.float.follow(panel, &[])
        {
            tx.wake_after(Duration::ZERO);
        }
        let docked = self.float.docked();
        std::mem::replace(&mut self.docked, docked) != docked
    }
}

fn dock(panel: &Panel, pal: &Pal, kit: &Kit) -> El {
    if panel.typing {
        let (name, glyph) = if panel.sends() { ("Send", &icons::SEND) } else { ("Talk", &icons::MIC) };
        let main = row()
            .key("panel-main")
            .role("button")
            .label(name)
            .help(name)
            .focusable(true)
            .hit()
            .size(TALL, TALL)
            .radius(TALL / 2.0)
            .center()
            .shrink()
            .fill(pal.accent)
            .press_scale(0.94)
            .on_press(Panel::press)
            .child(icon(glyph, 20.0).key(glyph.name).transition(motion::swap()).color(pal.accent_fg));
        let input = entry(&panel.field, ASK)
            .on_edit(|panel: &mut Panel| &mut panel.field)
            .on_submit(send)
            .build(kit)
            .key("panel-field");
        let input = field(pal, &panel.field, input).radius(TALL / 2.0).fill(pal.raised);
        return row()
            .key("panel-dock")
            .w_full()
            .gap(8.0)
            .shrink()
            .center_y()
            .transition(arrive())
            .child(input.hit().grow(1.0).min_w(0.0))
            .child(main);
    }
    let look = &panel.look;
    let watching = !look.screen.is_empty();
    let screen = if watching {
        token(pal, "panel-screen", &icons::SCREEN, &look.screen, "Stop looking at this app")
    } else {
        round(pal, "panel-screen", &icons::SCREEN, "Ask about this screen")
    };
    let aloud = look.aloud;
    let (sound, hint) = if aloud {
        (&icons::SOUND, "Answers are spoken. Press to stop speaking them")
    } else {
        (&icons::SOUND_OFF, "Answers are only written. Press to hear them")
    };
    let mut line = row().key("panel-dock").w_full().gap(8.0).shrink().center().flex_wrap().transition(arrive());
    if look.fills {
        let written = look.answer.clone();
        line = line.child(button(pal, "panel-insert", "Insert", Kind::Primary).h(ROUND).hit().on_press(
            move |_: &mut Panel| {
                let written = written.clone();
                tell(move |app, tx| app.voice_insert(written, tx));
            },
        ));
    }
    if !look.pair.is_empty() {
        line = line.child(
            token(pal, "panel-pair", &icons::TRANSLATE, &look.pair, "Stop translating")
                .on_press(|_: &mut Panel| tell(|app, tx| app.voice_translate(None, tx))),
        );
    }
    let sees = (watching || look.pair.is_empty()).then(|| {
        screen.on_press(move |_: &mut Panel| {
            tell(move |app, tx| match watching {
                true => app.voice_look_away(tx),
                false => app.voice_see(crate::screen::ASK, tx),
            })
        })
    });
    line = line
        .child(round(pal, "panel-type", &icons::KEYBOARD, "Type instead").on_press(write))
        .children(sees)
        .child(
            round(pal, "panel-speaker", sound, hint)
                .on_press(move |_: &mut Panel| tell(move |app, tx| app.voice_speaker(!aloud, tx))),
        );
    if !look.answer.is_empty() && look.stage != Stage::Thinking {
        let copied = look.answer.clone();
        line = line.child(
            round(pal, "panel-copy", &icons::COPY, "Copy the answer")
                .on_press(move |_: &mut Panel, tx: &mut Tx| tx.copy(copied.clone())),
        );
    }
    line.child(round(pal, "panel-open", &icons::OPEN, "Open in Orryn").on_press(|_: &mut Panel| {
        tell(|app, tx| app.leave_panel(tx));
        if let Some(summon) = SUMMON.get() {
            summon();
        }
    }))
}

fn token(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, title: &str, name: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.to_string())
        .help(name)
        .focusable(true)
        .hit()
        .h(ROUND)
        .px(14.0)
        .gap(8.0)
        .radius(ROUND / 2.0)
        .center_y()
        .shrink()
        .fill(pal.accent_soft)
        .hover(pal.border)
        .press_scale(0.96)
        .child(icon(glyph, 16.0).color(pal.accent))
        .child(label(title.to_string(), 13.5, pal.text).max_w(150.0).truncate())
        .child(icon(&icons::CLOSE, 12.0).color(pal.muted))
}

fn progress(pal: &Pal, steps: &[Step]) -> El {
    col().key("panel-steps").w_full().gap(8.0).transition(arrive()).children(steps.iter().enumerate().map(
        |(at, step)| {
            let (glyph, ink, words) = match step {
                Step { failed: true, .. } => (&icons::CLOSE, pal.danger, pal.muted),
                Step { done: true, .. } => (&icons::CHECK, pal.accent, pal.muted),
                _ => (&icons::MORE, pal.accent, pal.text),
            };
            row()
                .key(format!("panel-step{at}"))
                .w_full()
                .gap(10.0)
                .center_y()
                .child(icon(glyph, 14.0).color(ink).shrink())
                .child(label(step.label.clone(), 13.5, words).truncate().grow(1.0).min_w(0.0))
        },
    ))
}

fn ideas(pal: &Pal, look: &Look) -> El {
    row().key("panel-ideas").w_full().gap(8.0).justify_center().flex_wrap().transition(arrive()).children(
        look.ideas.iter().take(BEGUN).enumerate().map(|(at, idea)| {
            let asked = idea.clone();
            button(pal, format!("panel-idea{at}"), idea.clone(), Kind::Secondary).hit().on_press(
                move |_: &mut Panel| {
                    let asked = asked.clone();
                    tell(move |app, tx| app.voice_ask(&asked, tx));
                },
            )
        }),
    )
}

fn decide(pal: &Pal, ask: &Ask) -> El {
    let id = ask.id;
    let choice = |one: &Button| {
        let answer = Answer::from_code(one.code);
        let kind = if one.main { Kind::Primary } else { Kind::Secondary };
        button(pal, format!("panel-answer{id}-{}", one.code), one.title.clone(), kind).hit().on_press(move |_: &mut Panel| {
            tell(move |app, tx| app.voice_answer(id, answer, tx));
        })
    };
    let mut body = col()
        .key(format!("panel-ask{id}"))
        .w_full()
        .gap(10.0)
        .transition(arrive())
        .child(strong(ask.title.clone(), 14.0, pal.text).w_full().wrap_anywhere())
        .child(
            col()
                .w_full()
                .padding(12.0)
                .radius(12.0)
                .fill(pal.raised)
                .child(label(ask.text.clone(), 13.0, pal.text).w_full().wrap_anywhere()),
        );
    if !ask.note.is_empty() {
        body = body.child(label(ask.note.clone(), 12.0, pal.muted).w_full().wrap_anywhere());
    }
    let few = ask.buttons.len() < 3;
    let line = if few { row() } else { col() };
    body.child(line.w_full().gap(8.0).children(ask.buttons.iter().map(|one| {
        let made = choice(one);
        if few { made.grow(1.0) } else { made.w_full() }
    })))
}

fn countdown(pal: &Pal, timer: &Timer) -> El {
    let id = timer.id.clone();
    row()
        .key(format!("panel-{id}"))
        .w_full()
        .h(48.0)
        .pl(14.0)
        .pr(6.0)
        .gap(10.0)
        .radius(16.0)
        .center_y()
        .fill(pal.raised)
        .transition(arrive())
        .child(icon(&icons::BELL, 16.0).color(pal.accent))
        .child(label(timer.name.clone(), 13.5, pal.secondary).truncate().grow(1.0).min_w(0.0))
        .child(strong(clock(timer.left(now())), 16.0, pal.text).shrink())
        .child(plain(pal, "panel-timer-off", &icons::CLOSE, "Cancel this timer").on_press(
            move |_: &mut Panel| {
                let id = id.clone();
                tell(move |app, _| app.timers.cancel(&id));
            },
        ))
}

pub fn still(app: &App) -> El {
    let pal = Pal::new(true);
    let panel = Panel {
        look: app.sight().look(),
        levels: app.voice.levels.clone(),
        timers: app.spoken_timers(),
        field: app.composer.clone(),
        typing: app.voice.typing,
        ..Panel::default()
    };
    body(&panel, cfg!(target_os = "macos").then_some(0.0), &pal, &pal.kit(), true)
}

fn close(pal: &Pal) -> El {
    plain(pal, "panel-close", &icons::CLOSE, "Close").on_press(|_: &mut Panel| leave())
}

fn talk(panel: &Panel, pal: &Pal, still: bool) -> El {
    let look = &panel.look;
    let side = if panel.typing { RING * 0.7 } else { RING };
    let mut words = col().key("panel-words").w_full().items_center().gap(8.0).shrink();
    let line = match look.stage {
        Stage::Idle if look.problem.is_empty() => "Press the ring to talk",
        _ => look.title.as_str(),
    };
    if !look.said.is_empty() {
        let (size, ink) = if look.stage == Stage::Thinking { (15.0, pal.muted) } else { (21.0, pal.text) };
        words = words.child(voice::words(&look.said, size, ink, SLIM - 48.0));
    }
    if look.steps.len() < 2 {
        let doing = look.steps.first().map_or(look.doing.as_str(), |step| step.label.as_str());
        let doing = if doing.is_empty() { line } else { doing };
        let ink = if look.stage == Stage::Thinking { pal.accent } else { pal.secondary };
        words = words.child(
            label(doing.to_string(), 14.0, ink)
                .key(format!("panel-{doing}"))
                .transition(Transition::opacity())
                .truncate()
                .max_w(SLIM - 48.0),
        );
    } else {
        words = words.child(progress(pal, &look.steps));
    }
    col()
        .key("panel-talk")
        .w_full()
        .items_center()
        .gap(14.0)
        .child(ring(panel, pal, side, still))
        .child(words)
}

fn head(panel: &Panel, pal: &Pal, still: bool) -> El {
    let look = &panel.look;
    let words = if look.said.is_empty() { &look.title } else { &look.said };
    row()
        .key("panel-head")
        .w_full()
        .min_h(BADGE)
        .pr(30.0)
        .gap(12.0)
        .center_y()
        .shrink()
        .child(ring(panel, pal, BADGE, still))
        .child(label(words.clone(), 14.5, pal.secondary).grow(1.0).min_w(0.0).wrap_anywhere().max_lines(2))
}

fn body(panel: &Panel, docked: Option<f32>, pal: &Pal, kit: &Kit, still: bool) -> El {
    let look = &panel.look;
    let told = panel.told();
    let mut inside = col().key("panel-body").w_full().px(18.0).pt(16.0).pb(18.0).gap(16.0).shrink();
    inside = inside.child(if told { head(panel, pal, still) } else { talk(panel, pal, still) });
    if !look.problem.is_empty() {
        inside = inside.child(voice::words(&look.problem, 14.0, pal.danger, wide(panel) - 36.0));
    }
    if !look.answer.is_empty() {
        inside = inside.child(
            col()
                .key("panel-answer")
                .hit()
                .w_full()
                .max_h(320.0)
                .scroll(ScrollSpec::default())
                .transition(arrive())
                .child(Markdown::new(look.answer.clone()).wrap_anywhere(true).build(kit)),
        );
        if look.silent {
            inside = inside.child(
                label("This device has no voice for this language yet", 13.0, pal.muted).w_full().wrap_anywhere(),
            );
        }
    } else if told && !look.steps.is_empty() {
        inside = inside.child(progress(pal, &look.steps));
    }
    if !look.ideas.is_empty() && !panel.typing {
        inside = inside.child(ideas(pal, look));
    }
    if !look.offer.is_empty() {
        let get = look.offers.then(|| {
            button(pal, "panel-pack", "Download", Kind::Secondary)
                .hit()
                .on_press(|_: &mut Panel| tell(|app, tx| app.voice_languages(tx)))
        });
        inside = inside.child(voice::offer(pal, &look.offer, get));
    }
    if let Some(ask) = &look.ask {
        inside = inside.child(decide(pal, ask));
    }
    inside = inside.children(panel.timers.iter().map(|timer| countdown(pal, timer)));
    if look.ask.is_none() {
        inside = inside.child(dock(panel, pal, kit));
    }
    let top = docked.unwrap_or_default();
    let body = col()
        .key("panel")
        .role("dialog")
        .label("Orryn")
        .hit()
        .w(wide(panel))
        .shrink()
        .fill(pal.bg)
        .motion(motion::MOVE)
        .child(inside)
        .child(close(pal).pin(None, Some(top + 12.0), Some(12.0), None));
    match docked {
        Some(inset) => body.pt(inset).corners([0.0, 0.0, 34.0, 34.0]),
        None => body.radius(34.0).border(1.0, pal.border_strong).shadow(10.0, 26.0, pal.shade()),
    }
}
