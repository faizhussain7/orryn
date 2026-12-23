use std::sync::OnceLock;
use std::time::Duration;

use rune::{
    Align, AppHandle, Cx, DisplayTarget, El, ElementShader, Key, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlaySpec, ScreenEdge, ScrollSpec, ShaderSpec,
    TextEdit, Transition, Tx, col, el, icon, row,
};
use rune_kit::{Kit, Markdown, TextInput};

use super::motion::{self, arrive};
use super::theme::{Kind, Pal, button, icon_button, label, strong};
use super::{App, SUMMON, icons, logo};
use crate::agent::Answer;
use crate::assistant::{Ask, Look};
use crate::timers::{Timer, clock, now};
use crate::voice::{Levels, Stage};

pub static APP: OnceLock<AppHandle<App>> = OnceLock::new();
pub static PANEL: OnceLock<OverlayHandle<Panel>> = OnceLock::new();

const WIDTH: f32 = 440.0;
const ROOM: f32 = 28.0;
const SIZE: (f32, f32) = (WIDTH + ROOM * 2.0, 620.0);
const TOP: f32 = if cfg!(target_os = "macos") { 18.0 } else { 0.0 };
const FADE: Duration = Duration::from_millis(160);

const WAVE: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let color = vec4<f32>(rune_param(0u), rune_param(1u), rune_param(2u), rune_param(3u));
    let mode = rune_param(4u);
    let size = u_rune.size;
    let p = in.uv * size;
    let count = 9.0;
    let step = size.x / count;
    let index = min(floor(p.x / step), count - 1.0);
    let middle = abs(index - (count - 1.0) * 0.5);
    let level = rune_param(5u + u32(middle * 2.0));
    var tall = 0.12;
    var light = 0.5;
    if (mode > 0.5 && mode < 1.5) {
        tall = 0.14 + level * 0.86 * (1.0 - middle * 0.11);
        light = 0.95;
    } else if (mode > 1.5 && mode < 2.5) {
        let beat = 0.5 + 0.5 * sin(u_rune.time * 5.2 - index * 0.72);
        tall = 0.14 + beat * 0.34;
        light = 0.45 + beat * 0.5;
    }
    let half_width = 1.35;
    let half_tall = max(size.y * tall * 0.5, half_width);
    let away = abs(p - vec2<f32>((index + 0.5) * step, size.y * 0.5));
    let q = vec2<f32>(away.x, max(away.y - half_tall + half_width, 0.0));
    let soft = 1.0 / max(u_rune.scale, 1.0);
    let cover = 1.0 - smoothstep(-soft * 0.5, soft * 0.5, length(q) - half_width);
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(color.rgb), cover * light * color.a));
}
"#;

#[derive(Default)]
pub struct Panel {
    look: Look,
    dark: bool,
    levels: Levels,
    timers: Vec<Timer>,
    field: TextEdit,
    typing: bool,
}

#[derive(Clone, PartialEq)]
pub struct Shown {
    look: Look,
    dark: bool,
    timers: Vec<Timer>,
}

fn tell(act: impl FnOnce(&mut App, &mut Tx) + Send + 'static) {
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
    tell(move |app, _| app.voice.typing = typing);
}

pub fn show(app: &App) {
    let Some(panel) = PANEL.get() else {
        return;
    };
    let next = app.voice.floating.then(|| Shown {
        look: app.sight().look(),
        dark: app.dark(),
        timers: app.spoken_timers(),
    });
    let last = std::mem::replace(&mut *app.panel.lock(), next.clone());
    if last == next {
        return;
    }
    match (last, next) {
        (before, Some(Shown { look, dark, timers })) => {
            let levels = app.voice.levels.clone();
            let first = before.is_none();
            panel.update(move |panel, tx| {
                panel.look = look;
                panel.timers = timers;
                tx.request_poll();
                panel.dark = dark;
                panel.levels = levels;
                panel.typing &= !first;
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
    OverlaySpec::new("Orryn", SIZE, view)
        .edge(ScreenEdge::Top)
        .margin(TOP)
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
            next.is_some()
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
    let pal = Pal::new(panel.dark);
    let kit = pal.kit();
    col()
        .w_full()
        .h_full()
        .items_center()
        .pt(ROOM)
        .child(card(&panel.look, &panel.levels, &panel.timers, &panel.field, panel.typing, &pal, &kit, false))
}

fn wave(pal: &Pal, levels: &Levels, stage: Stage, still: bool) -> El {
    let mode = match stage {
        Stage::Listening | Stage::Speaking => 1.0,
        Stage::Thinking => 2.0,
        Stage::Idle | Stage::Waiting => 0.0,
    };
    let mut shader = ElementShader::new(ShaderSpec::new(WAVE))
        .uniform_color(if stage == Stage::Idle { pal.muted } else { pal.accent })
        .uniform_f32(mode);
    for bands in &levels.bands {
        shader = shader.live_vec4(bands);
    }
    if stage == Stage::Thinking && !still {
        shader = shader.with_clock();
    }
    el().key("panel-wave").size(54.0, 26.0).shrink().fill(pal.card).shader(shader)
}

fn round(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, name: &str) -> El {
    icon_button(pal, key, glyph, name).size(36.0, 36.0).radius(18.0).hit()
}

fn head(look: &Look, levels: &Levels, pal: &Pal, still: bool) -> El {
    let (name, glyph) = match look.stage {
        Stage::Idle => ("Start listening", &icons::MIC),
        Stage::Listening => ("Done speaking", &icons::CHECK),
        _ => ("Stop", &icons::STOP_FULL),
    };
    let main = row()
        .key("panel-main")
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .hit()
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .shrink()
        .fill(pal.accent)
        .press_scale(0.93)
        .on_press(|_: &mut Panel| tell(|app, tx| app.voice_press(tx)))
        .child(
            icon(glyph, 16.0)
                .key(glyph.name)
                .transition(motion::swap())
                .color(pal.accent_fg),
        );
    row()
        .key("panel-head")
        .w_full()
        .h(60.0)
        .shrink()
        .pl(18.0)
        .pr(12.0)
        .gap(12.0)
        .center_y()
        .window_drag()
        .child(logo::mark(pal, "panel-mark", 24.0, look.stage == Stage::Thinking && !still))
        .child(
            strong(look.title.clone(), 14.5, pal.text)
                .key(format!("panel-{}", look.title))
                .transition(Transition::opacity())
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(wave(pal, levels, look.stage, still))
        .child(
            row()
                .gap(4.0)
                .center_y()
                .shrink()
                .child(round(pal, "panel-type", &icons::KEYBOARD, "Type instead").on_press(write))
                .child(main)
                .child(
                    round(pal, "panel-close", &icons::CLOSE, "Close")
                        .on_press(|_: &mut Panel| leave()),
                ),
        )
}

fn decide(pal: &Pal, ask: &Ask) -> El {
    let id = ask.id;
    let choice = |name: &str, title: String, kind: Kind, answer: Answer| {
        button(pal, format!("panel-{name}{id}"), title, kind).hit().on_press(move |_: &mut Panel| {
            tell(move |app, tx| app.voice_answer(id, answer, tx));
        })
    };
    let mut body = col()
        .key(format!("panel-ask{id}"))
        .w_full()
        .gap(10.0)
        .transition(arrive())
        .child(strong(ask.title.clone(), 14.0, pal.text).w_full().wrap())
        .child(
            col()
                .w_full()
                .padding(12.0)
                .radius(12.0)
                .fill(pal.raised)
                .child(label(ask.text.clone(), 13.0, pal.text).w_full().wrap()),
        );
    if !ask.note.is_empty() {
        body = body.child(label(ask.note.clone(), 12.0, pal.muted).w_full().wrap());
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .child(choice("yes", ask.accept.clone(), Kind::Primary, Answer::Yes))
            .child(choice("no", "Skip".into(), Kind::Secondary, Answer::No)),
    )
}

pub fn card(
    look: &Look,
    levels: &Levels,
    timers: &[Timer],
    field: &TextEdit,
    typing: bool,
    pal: &Pal,
    kit: &Kit,
    still: bool,
) -> El {
    let mut whole = col()
        .key("panel")
        .role("dialog")
        .label("Orryn")
        .hit()
        .w(WIDTH)
        .shrink()
        .radius(30.0)
        .fill(pal.card)
        .border(1.0, pal.border_strong.alpha(0.7))
        .shadow(10.0, 26.0, pal.shade())
        .motion(motion::MOVE)
        .child(head(look, levels, pal, still));
    let mut body = col().key("panel-body").w_full().px(18.0).pb(16.0).gap(10.0).shrink();
    let mut some = false;
    if !look.pair.is_empty() {
        some = true;
        let off = super::home::close_pair(pal)
            .hit()
            .on_press(|_: &mut Panel| tell(|app, tx| app.voice_translate(None, tx)));
        body = body.child(row().w_full().child(super::home::pair(pal, &look.pair, off)));
    }
    if !look.said.is_empty() {
        some = true;
        body = body.child(label(look.said.clone(), 13.5, pal.muted).w_full().wrap().max_lines(3));
    }
    if !look.problem.is_empty() {
        some = true;
        body = body.child(label(look.problem.clone(), 13.5, pal.danger).w_full().wrap());
    }
    if !look.answer.is_empty() {
        some = true;
        body = body.child(
            col()
                .key("panel-answer")
                .hit()
                .w_full()
                .max_h(280.0)
                .scroll(ScrollSpec::default())
                .transition(arrive())
                .child(Markdown::new(look.answer.clone()).build(kit)),
        );
        if look.silent {
            body = body.child(
                label("This device has no voice for this language yet", 12.0, pal.muted).w_full().wrap(),
            );
        }
    } else if !look.doing.is_empty() {
        some = true;
        body = body.child(label(look.doing.clone(), 13.5, pal.secondary).w_full().wrap().max_lines(2));
    }
    if let Some(ask) = &look.ask {
        some = true;
        body = body.child(decide(pal, ask));
    }
    for timer in timers {
        some = true;
        let id = timer.id.clone();
        body = body.child(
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
                .child(round(pal, "panel-timer-off", &icons::CLOSE, "Cancel this timer").on_press(
                    move |_: &mut Panel| {
                        let id = id.clone();
                        tell(move |app, _| app.timers.cancel(&id));
                    },
                )),
        );
    }
    if typing {
        some = true;
        body = body.child(
            super::theme::field(
                pal,
                TextInput::new(field)
                    .placeholder("Ask anything")
                    .on_edit(|panel: &mut Panel| &mut panel.field)
                    .on_submit(send)
                    .build(kit)
                    .key("panel-field"),
            )
            .hit()
            .w_full()
            .h(40.0)
            .radius(20.0)
            .fill(pal.raised),
        );
    }
    if look.empty() && look.stage == Stage::Listening && !typing && timers.is_empty() {
        some = true;
        body = body.child(
            row().w_full().child(button(pal, "panel-screen", "What is on this screen?", Kind::Secondary).hit().on_press(
                |_: &mut Panel| tell(|app, tx| app.voice_see("What is on this screen? Sum it up.", tx)),
            )),
        );
    }
    if !look.answer.is_empty() && !typing {
        let copied = look.answer.clone();
        let written = look.answer.clone();
        body = body.child(
            row()
                .w_full()
                .gap(8.0)
                .children(look.fills.then(|| {
                    button(pal, "panel-insert", "Insert", Kind::Primary).hit().on_press(move |_: &mut Panel| {
                        let written = written.clone();
                        tell(move |app, tx| app.voice_insert(written, tx));
                    })
                }))
                .child(button(pal, "panel-open", "Open in Orryn", Kind::Secondary).hit().on_press(
                    |_: &mut Panel| {
                        tell(|app, tx| app.leave_panel(tx));
                        if let Some(summon) = SUMMON.get() {
                            summon();
                        }
                    },
                ))
                .child(button(pal, "panel-copy", "Copy", Kind::Ghost).hit().on_press(
                    move |_: &mut Panel, tx: &mut Tx| tx.copy(copied.clone()),
                )),
        );
    }
    if some {
        whole = whole.child(body);
    }
    whole
}
