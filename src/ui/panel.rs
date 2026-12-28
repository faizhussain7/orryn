use std::sync::OnceLock;
use std::time::Duration;

use rune::{
    Align, AppHandle, Cx, DisplayTarget, Drag, El, ElementShader, Key, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Phase, ScreenEdge,
    ScrollSpec, ShaderSpec, TextEdit, Transition, Tx, col, displays, el, icon, row,
};
use rune_kit::{Kit, Markdown};

use super::motion::{self, arrive};
use super::theme::{Kind, Pal, TALL, button, entry, field, icon_button, label, strong};
use super::{App, SUMMON, icons, logo};
use crate::agent::Answer;
use crate::assistant::{Ask, Look, Step};
use crate::timers::{Timer, clock, now};
use crate::voice::{Levels, Stage};

pub static APP: OnceLock<AppHandle<App>> = OnceLock::new();
pub static PANEL: OnceLock<OverlayHandle<Panel>> = OnceLock::new();

const WIDTH: f32 = 440.0;
const ROOM: f32 = 28.0;
const SIZE: (f32, f32) = (WIDTH + ROOM * 2.0, 620.0);
const TOP: f32 = if cfg!(target_os = "macos") { 18.0 } else { 0.0 };
const ASK: &str = "Ask Orryn";
const FADE: Duration = Duration::from_millis(160);
const SLIP: f32 = 3.0;
const HANDLE: f32 = 120.0;

const WAVE: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let color = vec4<f32>(rune_param(0u), rune_param(1u), rune_param(2u), rune_param(3u));
    let mode = rune_param(4u);
    let size = u_rune.size;
    let p = in.uv * size;
    let count = max(floor(size.x / 14.0) * 2.0 + 1.0, 3.0);
    let step = size.x / count;
    let index = min(floor(p.x / step), count - 1.0);
    let middle = (count - 1.0) * 0.5;
    let away_from_middle = abs(index - middle) / middle;
    let place = away_from_middle * 11.0;
    let low = u32(floor(place));
    let high = min(low + 1u, 11u);
    let level = mix(rune_param(5u + low), rune_param(5u + high), place - floor(place));
    var tall = 0.1;
    var light = 0.5;
    if (mode < 1.5) {
        let calm = 1.0 - away_from_middle * 0.65;
        tall = 0.1 + level * 0.9 * calm;
        light = 0.4 + 0.6 * calm;
    } else {
        let beat = 0.5 + 0.5 * sin(u_rune.time * 5.2 - index * 0.42);
        tall = 0.1 + beat * 0.3;
        light = 0.35 + beat * 0.5;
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
    corner: Option<(f32, f32)>,
    grip: Option<Grip>,
}

#[derive(Clone, Copy)]
struct Grip {
    pointer: (i32, i32),
    corner: (f32, f32),
    scale: f32,
    moved: bool,
}

#[derive(Clone, PartialEq)]
pub struct Shown {
    look: Look,
    dark: bool,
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

fn areas() -> Vec<[f32; 4]> {
    displays()
        .iter()
        .map(|display| {
            let ((x, y), (wide, high)) = display.work_area();
            let scale = display.scale.max(0.1) as f32;
            [x as f32 / scale, y as f32 / scale, wide as f32 / scale, high as f32 / scale]
        })
        .collect()
}

fn scale_at((x, y): (i32, i32)) -> f32 {
    let holds = |display: &&rune::Display| {
        let ((left, top), (wide, high)) = (display.position, display.size);
        (left..left + wide as i32).contains(&x) && (top..top + high as i32).contains(&y)
    };
    displays().iter().find(holds).map_or(1.0, |display| display.scale.max(0.1) as f32)
}

pub(super) fn kept((x, y): (f32, f32), areas: &[[f32; 4]]) -> (f32, f32) {
    let (middle, top) = (x + SIZE.0 / 2.0, y + ROOM);
    let away = |area: &[f32; 4]| {
        let side = (area[0] - middle).max(middle - area[0] - area[2]).max(0.0);
        let along = (area[1] - top).max(top - area[1] - area[3]).max(0.0);
        side + along
    };
    let Some(area) = areas.iter().min_by(|a, b| away(a).total_cmp(&away(b))) else {
        return (x, y);
    };
    let (left, right) = (area[0] - ROOM, area[0] + area[2] - WIDTH - ROOM);
    let (high, low) = (area[1] - ROOM, area[1] + area[3] - HANDLE - ROOM);
    (x.clamp(left, right.max(left)), y.clamp(high, low.max(high)))
}

fn put(corner: Option<(f32, f32)>) {
    let Some(panel) = PANEL.get() else {
        return;
    };
    match corner.map(|corner| kept(corner, &areas())) {
        Some((x, y)) => {
            panel.set_display(DisplayTarget::Primary);
            panel.set_placement(Some(OverlayPlacement::Rect { x, y, width: SIZE.0, height: SIZE.1 }));
        }
        None => {
            panel.set_placement(None);
            panel.set_display(DisplayTarget::UnderPointer);
        }
    }
}

fn keep(corner: Option<(f32, f32)>) {
    tell(move |app, _| {
        let mut state = app.state.write();
        state.settings.panel_at = corner.map(|(x, y)| (x as i32, y as i32));
        state.save_settings();
    });
}

fn slide(panel: &mut Panel, drag: &mut Drag, _: &mut Tx) {
    let Some(pointer) = drag.screen_point() else {
        return;
    };
    if drag.phase == Phase::Down {
        let scale = scale_at(pointer);
        panel.grip = panel.corner.map(|corner| Grip { pointer, corner, scale, moved: false });
        return;
    }
    let Some(grip) = &mut panel.grip else {
        return;
    };
    let far = |from: i32, to: i32| (to - from) as f32 / grip.scale;
    let (dx, dy) = (far(grip.pointer.0, pointer.0), far(grip.pointer.1, pointer.1));
    let corner = (grip.corner.0 + dx, grip.corner.1 + dy);
    grip.moved |= dx.abs().max(dy.abs()) > SLIP;
    let (moved, start) = (grip.moved, grip.corner);
    if drag.phase == Phase::Move {
        if moved {
            put(Some(corner));
        }
        return;
    }
    panel.grip = None;
    if drag.cancelled() {
        if moved {
            put(Some(start));
        }
    } else if moved {
        put(Some(corner));
        keep(Some(kept(corner, &areas())));
    } else if drag.clicks == 2 {
        put(None);
        keep(None);
    }
}

pub fn show(app: &App) {
    let Some(panel) = PANEL.get() else {
        return;
    };
    crate::screen::show::spoken(app.voice.floating);
    let hands = matches!(app.sight().look().stage, Stage::Thinking | Stage::Waiting) && crate::screen::show::working();
    let next = (app.voice.floating && !hands).then(|| Shown {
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
            if first {
                let at = app.state.read().settings.panel_at;
                put(at.map(|(x, y)| (x as f32, y as f32)));
            }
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
        .child(card(panel, &pal, &kit, false))
}

fn wave(pal: &Pal, levels: &Levels, stage: Stage, still: bool) -> El {
    let thinking = stage == Stage::Thinking;
    let mut shader = ElementShader::new(ShaderSpec::new(WAVE))
        .uniform_color(pal.accent)
        .uniform_f32(if thinking { 2.0 } else { 1.0 });
    for bands in &levels.bands {
        shader = shader.live_vec4(bands);
    }
    if thinking && !still {
        shader = shader.with_clock();
    }
    el().key("panel-wave").h(28.0).grow(1.0).min_w(0.0).fill(pal.raised).shader(shader)
}

fn round(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, name: &str) -> El {
    icon_button(pal, key, glyph, name).size(36.0, 36.0).radius(18.0).hit()
}

fn head(look: &Look, pal: &Pal, still: bool) -> El {
    row()
        .key("panel-head")
        .w_full()
        .h(52.0)
        .shrink()
        .pl(18.0)
        .pr(10.0)
        .gap(10.0)
        .center_y()
        .child(logo::mark(pal, "panel-mark", 20.0, look.stage == Stage::Thinking && !still))
        .child(
            label(look.title.clone(), 13.5, pal.secondary)
                .key(format!("panel-{}", look.title))
                .transition(Transition::opacity())
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child({
            let aloud = look.aloud;
            let (glyph, name) = if aloud {
                (&icons::SOUND, "Answers are spoken. Press to stop speaking them")
            } else {
                (&icons::SOUND_OFF, "Answers are only written. Press to hear them")
            };
            round(pal, "panel-speaker", glyph, name)
                .on_press(move |_: &mut Panel| tell(move |app, tx| app.voice_speaker(!aloud, tx)))
        })
        .child(round(pal, "panel-open", &icons::OPEN, "Open in Orryn").on_press(|_: &mut Panel| {
            tell(|app, tx| app.leave_panel(tx));
            if let Some(summon) = SUMMON.get() {
                summon();
            }
        }))
        .child(round(pal, "panel-close", &icons::CLOSE, "Close").on_press(|_: &mut Panel| leave()))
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
}

fn dock(panel: &Panel, pal: &Pal, kit: &Kit, still: bool) -> El {
    let stage = panel.look.stage;
    let (name, glyph) = match stage {
        _ if panel.sends() => ("Send", &icons::SEND),
        _ if panel.typing => ("Talk", &icons::MIC),
        Stage::Idle => ("Talk", &icons::MIC),
        Stage::Listening => ("Stop listening", &icons::STOP_FULL),
        _ => ("Stop", &icons::STOP_FULL),
    };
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
    let input = if panel.typing {
        field(
            pal,
            &panel.field,
            entry(&panel.field, ASK)
                .on_edit(|panel: &mut Panel| &mut panel.field)
                .on_submit(send)
                .build(kit)
                .key("panel-field"),
        )
        .radius(TALL / 2.0)
        .fill(pal.raised)
    } else {
        let sound = matches!(stage, Stage::Listening | Stage::Thinking | Stage::Speaking);
        row()
            .key("panel-type")
            .role("button")
            .label("Type to Orryn")
            .help("Type instead")
            .focusable(true)
            .h(TALL)
            .px(18.0)
            .radius(TALL / 2.0)
            .center_y()
            .fill(pal.raised)
            .on_press(write)
            .child(if sound {
                wave(pal, &panel.levels, stage, still)
            } else {
                label(ASK, 15.0, pal.muted)
            })
    };
    row()
        .key("panel-dock")
        .w_full()
        .px(12.0)
        .pt(4.0)
        .pb(12.0)
        .gap(8.0)
        .shrink()
        .center_y()
        .child(input.hit().grow(1.0).min_w(0.0))
        .child(main)
}

fn token(pal: &Pal, key: &'static str, glyph: &'static rune::Icon, title: &str, name: &str, on: bool) -> El {
    let ink = if on { pal.accent } else { pal.secondary };
    row()
        .key(key)
        .role("button")
        .label(name.to_string())
        .help(name)
        .focusable(true)
        .hit()
        .h(36.0)
        .px(12.0)
        .gap(7.0)
        .radius(18.0)
        .center_y()
        .shrink()
        .fill(if on { pal.accent_soft } else { pal.raised })
        .hover(pal.border)
        .press_scale(0.96)
        .child(icon(glyph, 15.0).color(ink))
        .child(label(title.to_string(), 13.0, if on { pal.text } else { pal.secondary }).max_w(150.0).truncate())
        .children(on.then(|| icon(&icons::CLOSE, 12.0).color(pal.muted)))
}

fn actions(look: &Look, pal: &Pal) -> El {
    let mut line = row().key("panel-actions").w_full().gap(8.0).flex_wrap().center_y();
    if look.fills {
        let written = look.answer.clone();
        line = line.child(button(pal, "panel-insert", "Insert", Kind::Primary).hit().on_press(
            move |_: &mut Panel| {
                let written = written.clone();
                tell(move |app, tx| app.voice_insert(written, tx));
            },
        ));
    }
    if !look.pair.is_empty() {
        line = line.child(
            token(pal, "panel-pair", &icons::TRANSLATE, &look.pair, "Stop translating", true)
                .on_press(|_: &mut Panel| tell(|app, tx| app.voice_translate(None, tx))),
        );
    }
    let watching = !look.screen.is_empty();
    let (title, name) = if watching {
        (look.screen.as_str(), "Stop looking at this app")
    } else {
        ("This screen", "Ask about this screen")
    };
    line = line.child(token(pal, "panel-screen", &icons::SCREEN, title, name, watching).on_press(
        move |_: &mut Panel| {
            tell(move |app, tx| match watching {
                true => app.voice_look_away(tx),
                false => app.voice_see(crate::screen::ASK, tx),
            })
        },
    ));
    if !look.answer.is_empty() && look.stage != Stage::Thinking {
        let copied = look.answer.clone();
        line = line.child(
            token(pal, "panel-copy", &icons::COPY, "Copy", "Copy the answer", false)
                .on_press(move |_: &mut Panel, tx: &mut Tx| tx.copy(copied.clone())),
        );
    }
    line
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
    row().key("panel-ideas").w_full().gap(8.0).flex_wrap().transition(arrive()).children(
        look.ideas.iter().enumerate().map(|(at, idea)| {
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
        .child(round(pal, "panel-timer-off", &icons::CLOSE, "Cancel this timer").on_press(
            move |_: &mut Panel| {
                let id = id.clone();
                tell(move |app, _| app.timers.cancel(&id));
            },
        ))
}

pub fn still(app: &App, pal: &Pal, kit: &Kit) -> El {
    let panel = Panel {
        look: app.sight().look(),
        dark: app.dark(),
        levels: app.voice.levels.clone(),
        timers: app.spoken_timers(),
        field: app.composer.clone(),
        typing: app.voice.typing,
        ..Panel::default()
    };
    card(&panel, pal, kit, true)
}

fn card(panel: &Panel, pal: &Pal, kit: &Kit, still: bool) -> El {
    let look = &panel.look;
    let mut body = col().key("panel-body").w_full().px(18.0).pt(2.0).pb(12.0).gap(12.0).shrink();
    if !look.said.is_empty() {
        let (size, ink, lines) = if look.answer.is_empty() { (19.0, pal.text, 5) } else { (13.5, pal.muted, 2) };
        body = body.child(label(look.said.clone(), size, ink).w_full().wrap().max_lines(lines));
    }
    if !look.problem.is_empty() {
        body = body.child(label(look.problem.clone(), 13.5, pal.danger).w_full().wrap());
    }
    if !look.answer.is_empty() {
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
    } else if !look.steps.is_empty() {
        body = body.child(progress(pal, &look.steps));
    } else if !look.doing.is_empty() {
        body = body.child(label(look.doing.clone(), 13.5, pal.secondary).w_full().wrap().max_lines(2));
    }
    if !look.ideas.is_empty() && !panel.typing {
        body = body.child(ideas(pal, look));
    }
    if !look.offer.is_empty() {
        let get = look.offers.then(|| {
            button(pal, "panel-pack", "Download", Kind::Secondary)
                .hit()
                .on_press(|_: &mut Panel| tell(|app, tx| app.voice_languages(tx)))
        });
        body = body.child(super::voice::offer(pal, &look.offer, get));
    }
    if let Some(ask) = &look.ask {
        body = body.child(decide(pal, ask));
    }
    body = body.children(panel.timers.iter().map(|timer| countdown(pal, timer)));
    if look.ask.is_none() {
        body = body.child(actions(look, pal));
    }
    let card = col()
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
        .child(head(look, pal, still))
        .child(body)
        .child(dock(panel, pal, kit, still));
    if still {
        return card;
    }
    card.on_drag(slide)
        .on_screen_layout(|panel: &mut Panel, [x, y, _, _]| panel.corner = Some((x - ROOM, y - ROOM)))
}

#[cfg(test)]
mod tests {
    use super::{ROOM, WIDTH, kept};

    #[test]
    fn a_dragged_panel_always_stays_in_reach() {
        let areas = [[0.0, 25.0, 1440.0, 800.0], [1440.0, 0.0, 1920.0, 1080.0]];
        assert_eq!(kept((300.0, 200.0), &areas), (300.0, 200.0));
        assert_eq!(kept((-900.0, -900.0), &areas), (-ROOM, 25.0 - ROOM));
        let (x, y) = kept((9000.0, 9000.0), &areas);
        assert!(x + ROOM + WIDTH <= 3360.0 && y < 1080.0, "{x} {y}");
        assert_eq!(kept((2000.0, 300.0), &areas), (2000.0, 300.0));
        assert_eq!(kept((5.0, 5.0), &[]), (5.0, 5.0));
    }
}
