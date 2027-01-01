use std::sync::OnceLock;

use rune::{El, ElementShader, LiveRegion, ScrollSpec, ShaderSpec, Transition, Tx, col, el, icon, row};
use rune_kit::{Kit, Markdown};

use super::motion::{self, arrive};
use super::theme::{Kind, Pal, button, display, icon_button, label};
use super::{App, Tab, icons, logo};
use crate::agent::Answer;
use crate::assistant::{Desk, Effect, Sight};
use crate::device::human_bytes;
use crate::voice::{Levels, Mode, Setup, Stage};

pub static SUMMON: OnceLock<fn()> = OnceLock::new();

pub(super) const SPOKEN: &str = "voice-";

const DIAL: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let color = vec4<f32>(rune_param(0u), rune_param(1u), rune_param(2u), rune_param(3u));
    let mode = rune_param(4u);
    let side = min(u_rune.size.x, u_rune.size.y);
    let p = (in.uv - vec2<f32>(0.5)) * u_rune.size;
    let r = length(p);
    let turn = fract(atan2(p.x, -p.y) / 6.2831853 + 1.0);
    let small = side < 90.0;
    let count = select(96.0, 36.0, small);
    let index = floor(turn * count + 0.5) % count;
    let at = index / count;
    let inner = side * 0.355;
    let soft = 1.0 / max(u_rune.scale, 1.0);

    let mirrored = 1.0 - abs(at * 2.0 - 1.0);
    let place = mirrored * 11.0;
    let low = u32(floor(place));
    let high = min(low + 1u, 11u);
    let level = mix(rune_param(5u + low), rune_param(5u + high), smoothstep(0.0, 1.0, place - floor(place)));

    let quarter = select(0.0, 1.0, index % (count / 4.0) == 0.0);
    var long = 0.030 + 0.016 * quarter;
    var light = 0.30 + 0.30 * quarter;
    if (mode > 0.5 && mode < 1.5) {
        long += level * 0.075;
        light = 0.45 + level * 0.55;
    } else if (mode > 1.5 && mode < 2.5) {
        let behind = fract(u_rune.time * 0.55 - at);
        let tail = pow(1.0 - behind, 5.0);
        long += tail * 0.035;
        light = 0.22 + tail * 0.78;
    } else if (mode > 2.5 && mode < 3.5) {
        long += level * 0.105;
        light = 0.65 + level * 0.35;
    } else if (mode > 3.5) {
        light = 0.35 + 0.65 * quarter;
        long += 0.03 * quarter;
    }

    let angle = at * 6.2831853;
    let along = dot(p, vec2<f32>(sin(angle), -cos(angle)));
    let across = abs(dot(p, vec2<f32>(cos(angle), sin(angle))));
    let half_width = max(side * 0.0034, select(0.45, 0.7, small));
    let end = inner + side * long;
    let body = max(across - half_width, max(inner - along, along - end));
    let cover = 1.0 - smoothstep(-soft * 0.5, soft * 0.5, body);
    let ticks = cover * light * step(0.0, along);

    var loud = 0.0;
    for (var band = 0u; band < 12u; band++) {
        loud += rune_param(5u + band) / 12.0;
    }
    var glow = 0.16;
    if (mode > 0.5 && mode < 1.5) {
        glow = 0.22 + loud * 0.7;
    } else if (mode > 1.5 && mode < 2.5) {
        let behind = fract(turn * 2.0 + u_rune.time * 0.7);
        glow = 0.16 + 0.8 * pow(1.0 - behind, 3.0);
    } else if (mode > 2.5 && mode < 3.5) {
        glow = 0.4 + loud * 0.6;
    } else if (mode > 3.5) {
        glow = select(0.16, 0.9, abs(fract(turn * 4.0 + 0.5) - 0.5) < 0.14);
    }
    let orbit = abs(r - side * 0.29) - max(side * 0.0036, select(0.5, 0.7, small));
    let line = (1.0 - smoothstep(-soft * 0.5, soft * 0.5, orbit)) * min(glow, 1.0);
    let alpha = max(ticks, line) * color.a;
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(color.rgb), alpha));
}
"#;

impl App {
    fn at_desk<R>(&mut self, tx: &mut Tx, act: impl FnOnce(&mut Desk) -> R) -> R {
        let wake = self.wake();
        let mut desk = Desk {
            voice: &mut self.voice,
            chat: &mut self.chat,
            state: &self.state,
            wake,
            out: Vec::new(),
        };
        let done = act(&mut desk);
        for effect in std::mem::take(&mut desk.out) {
            match effect {
                Effect::Summon => {
                    if let Some(summon) = SUMMON.get() {
                        summon();
                    }
                    self.sheet = None;
                    tx.blur();
                }
                Effect::Asked => {
                    self.suggest.stop();
                    self.ahead.stop();
                    self.follow.stop();
                    if !self.voice.floating && self.tab != Tab::Chat {
                        self.go(Tab::Chat, tx);
                    }
                    tx.scroll_to_bottom("transcript");
                }
                Effect::Say(text) => self.say(text, tx),
                Effect::After(time) => tx.wake_after(time),
                Effect::Timer(name, length) => {
                    let id = format!("{SPOKEN}{}", uuid::Uuid::new_v4());
                    self.timers.start(&id, &name, length, crate::timers::now());
                    tx.request_poll();
                }
                Effect::Insert(text) => {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                        crate::platform::intents::insert(&text);
                    });
                }
                Effect::TimersOff => self.timers.all.retain(|timer| !timer.id.starts_with(SPOKEN)),
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        super::panel::show(self);
        done
    }

    pub(super) fn sight(&self) -> Sight<'_> {
        let aloud = self.state.read().settings.speak_answers;
        Sight { voice: &self.voice, chat: &self.chat, aloud }
    }

    pub fn voice_talk(&mut self, tx: &mut Tx) {
        self.sheet = None;
        self.state.write().change_nudges(|nudges| nudges.spoke = true);
        tx.blur();
        self.at_desk(tx, |desk| desk.page());
        self.tap(tx);
        tx.request_poll();
    }

    pub fn voice_call(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.call());
        tx.request_poll();
    }

    pub fn voice_hold(&mut self, down: bool, tx: &mut Tx) {
        self.state.write().change_nudges(|nudges| nudges.spoke = true);
        self.at_desk(tx, |desk| desk.hold(down));
        tx.request_poll();
    }

    pub fn voice_dictate(&mut self, down: bool, tx: &mut Tx) {
        self.state.write().change_nudges(|nudges| nudges.spoke = true);
        self.at_desk(tx, |desk| desk.dictate(down));
        tx.request_poll();
    }

    pub fn voice_see(&mut self, text: &str, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.see(text));
        tx.request_poll();
    }

    pub fn voice_translate(&mut self, two: Option<(String, String)>, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.translate(two));
        tx.request_poll();
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn voice_insert(&mut self, text: String, tx: &mut Tx) {
        self.at_desk(tx, |desk| {
            desk.close();
            desk.out.push(Effect::Insert(text));
        });
    }

    pub fn voice_ask(&mut self, text: &str, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.typed(text));
        tx.request_poll();
    }

    pub fn voice_write(&mut self, on: bool, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.write(on));
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn voice_interject(&mut self, on: bool, tx: &mut Tx) {
        self.at_desk(tx, |desk| if on { desk.interject() } else { desk.leave_it() });
        tx.request_poll();
    }

    pub fn tell_work(&mut self, words: String, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.tell_work(&words));
        tx.request_poll();
    }

    pub fn voice_look_away(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.look_away());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn voice_speaker(&mut self, on: bool, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.speaker(on));
    }

    pub fn voice_languages(&mut self, tx: &mut Tx) {
        self.voice.pack.get(self.wake());
        tx.request_poll();
    }

    pub fn voice_press(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.press());
        self.tap(tx);
        tx.request_poll();
    }

    pub fn voice_answer(&mut self, id: u64, answer: Answer, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.answer(id, answer));
        tx.request_poll();
    }

    pub fn close_voice(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.close());
    }

    pub fn leave_panel(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.leave());
        self.go(Tab::Chat, tx);
        tx.scroll_to_bottom("transcript");
    }

    pub fn mute_voice(&mut self, tx: &mut Tx) {
        self.at_desk(tx, |desk| desk.mute());
        self.tap(tx);
    }

    pub(super) fn drive_voice(&mut self, tx: &mut Tx) -> bool {
        !self.frozen && self.at_desk(tx, |desk| desk.drive())
    }
}

pub(super) fn resting(app: &App, pal: &Pal, side: f32) -> El {
    dial(&app.voice.levels, app.frozen, pal, Stage::Idle, pal.accent, side)
}

pub(super) fn dial(levels: &Levels, still: bool, pal: &Pal, stage: Stage, ink: rune::Color, side: f32) -> El {
    let mode = match stage {
        Stage::Idle => 0.0,
        Stage::Listening => 1.0,
        Stage::Thinking => 2.0,
        Stage::Speaking => 3.0,
        Stage::Waiting => 4.0,
    };
    let mut shader = ElementShader::new(ShaderSpec::new(DIAL))
        .uniform_color(ink)
        .uniform_f32(mode);
    for bands in &levels.bands {
        shader = shader.live_vec4(bands);
    }
    if stage == Stage::Thinking && !still {
        shader = shader.with_clock();
    }
    el().key("voice-dial")
        .size(side, side)
        .shrink()
        .center()
        .child(
            el().key("voice-ticks")
                .absolute(0.0, 0.0)
                .size(side, side)
                .fill(pal.bg)
                .shader(shader),
        )
        .child(logo::logo(
            pal,
            "voice-mark",
            side * 0.34,
            stage == Stage::Thinking && !still,
        ))
}

pub(super) fn words(text: &str, size: f32, color: rune::Color, width: f32) -> El {
    let right = text.chars().any(|c| matches!(c as u32, 0x0590..=0x08ff));
    if right {
        return row()
            .w(width)
            .justify_center()
            .child(label(text, size, color).max_w(width).wrap_anywhere());
    }
    let mut line = row().w(width).flex_wrap().justify_center().gap(size * 0.27);
    for word in text.split_whitespace() {
        if word.chars().count() > 24 {
            return row()
                .w(width)
                .justify_center()
                .child(label(text, size, color).max_w(width).wrap_anywhere());
        }
        line = line.child(label(word, size, color));
    }
    line
}

pub(super) fn setup(app: &App, pal: &Pal, state: &Setup, width: f32) -> El {
    let body = col().key("voice-setup").w(width).items_center().gap(16.0).transition(arrive());
    let size = human_bytes(app.voice.needs());
    match state {
        Setup::Getting(part) => body
            .child(display("Getting the voice files", 26.0, pal.text))
            .child(
                el().w(width.min(320.0)).h(4.0).radius(2.0).fill(pal.raised).child(
                    el().key("voice-progress")
                        .absolute(0.0, 0.0)
                        .size(width.min(320.0) * part.clamp(0.02, 1.0), 4.0)
                        .motion(motion::MOVE)
                        .radius(2.0)
                        .fill(pal.accent),
                ),
            )
            .child(label(format!("{}% of {size}", (part * 100.0) as u32), 13.0, pal.muted))
            .child(
                button(pal, "voice-cancel", "Cancel", Kind::Secondary)
                    .on_press(|app: &mut App| app.voice.files.stop()),
            ),
        _ => {
            let again = matches!(state, Setup::Failed(_));
            let line = match state {
                Setup::Failed(problem) => problem.clone(),
                _ => format!(
                    "Orryn needs its hearing and voice files once, {size}. After that you can talk without internet, and your voice stays on this device."
                ),
            };
            body.child(display("Talk with Orryn", 26.0, pal.text))
                .child(words(&line, 14.0, pal.secondary, width.min(420.0)))
                .child(
                    button(
                        pal,
                        "voice-get",
                        if again { "Try again".into() } else { format!("Download {size}") },
                        Kind::Primary,
                    )
                    .on_press(|app: &mut App, tx: &mut Tx| {
                        app.voice.get_files(&app.wake());
                        tx.request_poll();
                    }),
                )
        }
    }
}

pub(super) fn offer(pal: &Pal, text: &str, get: Option<El>) -> El {
    row()
        .key("language-offer")
        .w_full()
        .pl(14.0)
        .pr(8.0)
        .py(8.0)
        .min_h(52.0)
        .gap(12.0)
        .radius(16.0)
        .center_y()
        .fill(pal.raised)
        .transition(arrive())
        .child(label(text.to_string(), 13.0, pal.secondary).grow(1.0).min_w(0.0).wrap_anywhere())
        .children(get.map(|get| get.shrink()))
}

fn controls(app: &App, pal: &Pal, stage: Stage, muted: bool) -> El {
    let round = |key: &'static str, glyph, name: &str| {
        icon_button(pal, key, glyph, name).size(52.0, 52.0).radius(26.0).fill(pal.raised)
    };
    let mute = round(
        "voice-mute",
        if muted { &icons::MIC_OFF } else { &icons::MIC },
        if muted { "Start listening" } else { "Mute the microphone" },
    )
    .on_press(|app: &mut App, tx: &mut Tx| app.mute_voice(tx));
    let (name, glyph) = match stage {
        Stage::Idle => ("Talk", &icons::MIC),
        Stage::Listening if app.voice.speaking_now => ("Done speaking", &icons::STOP_FULL),
        Stage::Listening => ("Stop listening", &icons::STOP_FULL),
        _ => ("Stop", &icons::STOP_FULL),
    };
    let main = row()
        .key("voice-main")
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(64.0, 64.0)
        .radius(32.0)
        .center()
        .fill(pal.accent)
        .press_scale(0.93)
        .on_press(|app: &mut App, tx: &mut Tx| app.voice_press(tx))
        .child(
            icon(glyph, 26.0)
                .key(glyph.name)
                .transition(motion::swap())
                .color(pal.accent_fg),
        );
    let keyboard = round("voice-type", &icons::KEYBOARD, "Type instead").on_press(
        |app: &mut App, tx: &mut Tx| {
            app.close_voice(tx);
            app.go(Tab::Chat, tx);
            tx.focus("composer", false);
        },
    );
    row().gap(20.0).center_y().shrink().child(mute).child(main).child(keyboard)
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, window: [f32; 2], insets: [f32; 4]) -> Option<El> {
    if !app.voice.open {
        return None;
    }
    let [top, right, bottom, left] = insets;
    let height = window[1] - top - bottom;
    let room = window[0] - left - right - 40.0;
    let low = height < 520.0 && room > 480.0;
    let side = if low {
        (height - 170.0).clamp(130.0, 260.0)
    } else {
        (height * 0.40).min(room * 0.86).clamp(150.0, 320.0)
    };
    let width = if low { room - side - 32.0 } else { room }.clamp(200.0, 620.0);
    let files = app.voice.files.now();
    let ready = files == Setup::Ready || app.frozen && app.voice.shown.is_some();
    let look = app.sight().look();
    let stage = look.stage;

    let close = row()
        .w_full()
        .h(48.0)
        .shrink()
        .px(12.0)
        .center_y()
        .children((!look.pair.is_empty()).then(|| {
            super::home::pair(
                pal,
                &look.pair,
                super::home::close_pair(pal)
                    .on_press(|app: &mut App, tx: &mut Tx| app.voice_translate(None, tx)),
            )
        }))
        .child(el().grow(1.0))
        .child(
            icon_button(pal, "voice-close", &icons::CLOSE, "Close")
                .on_press(|app: &mut App, tx: &mut Tx| app.close_voice(tx)),
        );
    let shown = if ready { stage } else { Stage::Idle };
    let ink = if shown == Stage::Idle { pal.muted } else { pal.accent };
    let dial = dial(&app.voice.levels, app.frozen, pal, shown, ink, side);
    let mut middle = col().key("voice-words").items_center().gap(20.0).shrink();

    if ready {
        middle = middle.child(
            display(look.title.clone(), 28.0, pal.text)
                .key(format!("voice-{}", look.title))
                .shrink()
                .transition(Transition::opacity())
                .live_region(LiveRegion::Polite),
        );
        let saying = app.voice.saying();
        let mut caption = col().w(width).min_h(84.0).items_center().gap(10.0).shrink();
        if !look.problem.is_empty() {
            caption = caption.child(words(&look.problem, 14.0, pal.danger, width.min(440.0)));
        } else {
            if !look.said.is_empty() {
                caption = caption.child(words(&look.said, 14.0, pal.muted, width));
            }
            if let Some(text) = &saying {
                caption = caption.child(words(text, 19.0, pal.text, width));
                if look.silent {
                    caption = caption.child(words(
                        "This device has no voice for this language yet, so the answer is only shown",
                        12.5,
                        pal.muted,
                        width.min(360.0),
                    ));
                }
            } else if !look.doing.is_empty() && stage == Stage::Thinking {
                caption = caption.child(words(&look.doing, 14.0, pal.secondary, width));
            } else if !look.answer.is_empty() && matches!(stage, Stage::Idle | Stage::Listening) {
                caption = caption.child(
                    col()
                        .key("voice-answer")
                        .w(width.min(560.0))
                        .transition(arrive())
                        .child(Markdown::new(look.answer.clone()).wrap_anywhere(true).build(kit)),
                );
            }
            let hint = match stage {
                Stage::Listening if look.said.is_empty() && !app.voice.speaking_now => {
                    "Say anything, in your own language. You can talk over me at any time."
                }
                Stage::Idle if app.voice.mode == Mode::Wake => "Say “Hey Orryn” or tap the microphone to go on.",
                Stage::Idle => "The microphone is off. Tap it to go on.",
                _ => "",
            };
            if !hint.is_empty() {
                caption = caption.child(words(hint, 14.0, pal.muted, width.min(360.0)));
            }
        }
        if !look.offer.is_empty() {
            let get = look.offers.then(|| {
                button(pal, "voice-pack", "Download", Kind::Secondary)
                    .on_press(|app: &mut App, tx: &mut Tx| app.voice_languages(tx))
            });
            caption = caption.child(offer(pal, &look.offer, get).max_w(440.0));
        }
        middle = middle.child(caption);
        if let Some(ask) = app.sight().asking() {
            middle = middle.child(
                col().w(width.min(480.0)).shrink().child(super::chat::asking(app, pal, kit, ask, "voice")),
            );
        }
    } else {
        middle = middle.child(setup(app, pal, &files, width));
    }

    let middle = col()
        .key("voice-middle")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .scroll(ScrollSpec::default())
        .child(if low {
            row().gap(32.0).center_y().shrink().child(dial).child(middle)
        } else {
            col().gap(20.0).items_center().shrink().child(dial).child(middle)
        });

    let mut page = col()
        .key("voice-screen")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(pal.bg)
        .role("dialog")
        .label("Talk with Orryn")
        .modal_tx(false, |app: &mut App, tx| app.close_voice(tx))
        .pt(top)
        .pb(bottom + if low { 12.0 } else { 24.0 })
        .pl(left)
        .pr(right)
        .items_center()
        .transition(Transition::opacity())
        .child(close)
        .child(middle);
    if ready {
        page = page.child(controls(app, pal, stage, look.muted));
    }
    Some(page)
}
