//! The voice screen: a dial around the Orryn mark that shows what is heard and said.

use std::sync::OnceLock;
use std::time::Duration;

use rune::{El, ElementShader, LiveRegion, ScrollSpec, ShaderSpec, Transition, Tx, col, el, icon, row};

use super::motion::{self, arrive};
use super::theme::{Kind, Pal, button, display, icon_button, label};
use super::{App, Tab, icons, logo};
use crate::agent::StepStatus;
use crate::device::human_bytes;
use crate::reasoning;
use crate::voice::{Event, Mode, Quick, Setup, Stage, download_size, look_up};

/// Brings the window to the front. Set by the desktop app.
pub static SUMMON: OnceLock<fn()> = OnceLock::new();

const MINUTE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(80);

/// 96 ticks in a circle. Sound moves outward from the top on both sides, low notes first.
const DIAL: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let color = vec4<f32>(rune_param(0u), rune_param(1u), rune_param(2u), rune_param(3u));
    let mode = rune_param(4u);
    let side = min(u_rune.size.x, u_rune.size.y);
    let p = (in.uv - vec2<f32>(0.5)) * u_rune.size;
    let r = length(p);
    let turn = fract(atan2(p.x, -p.y) / 6.2831853 + 1.0);
    let index = floor(turn * 96.0 + 0.5) % 96.0;
    let at = index / 96.0;
    let inner = side * 0.355;

    let mirrored = 1.0 - abs(at * 2.0 - 1.0);
    let place = mirrored * 11.0;
    let low = u32(floor(place));
    let high = min(low + 1u, 11u);
    let level = mix(rune_param(5u + low), rune_param(5u + high), smoothstep(0.0, 1.0, place - floor(place)));

    let quarter = select(0.0, 1.0, index % 24.0 == 0.0);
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
    let half_width = side * 0.0034;
    let soft = 1.0 / max(u_rune.scale, 1.0);
    let end = inner + side * long;
    let body = max(across - half_width, max(inner - along, along - end));
    let cover = 1.0 - smoothstep(-soft * 0.5, soft * 0.5, body);
    let alpha = cover * light * color.a * step(0.0, along);
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(color.rgb), alpha));
}
"#;

impl App {
    /// The microphone button.
    pub fn voice_talk(&mut self, tx: &mut Tx) {
        self.voice.open = true;
        self.voice.muted = false;
        self.sheet = None;
        tx.blur();
        if self.voice.files.now() == Setup::Ready {
            let wake = self.wake();
            self.voice.listen(Mode::Talk, &wake);
        }
        self.tap(tx);
        tx.request_poll();
    }

    /// The shortcut that listens only while it is held, from any app.
    pub fn voice_hold(&mut self, down: bool, tx: &mut Tx) {
        if self.voice.files.now() != Setup::Ready {
            if down {
                if let Some(summon) = SUMMON.get() {
                    summon();
                }
                self.voice.open = true;
            }
        } else if down {
            self.voice_quiet();
            let wake = self.wake();
            self.voice.listen(Mode::Hold, &wake);
        } else {
            self.voice.finish();
        }
        tx.request_poll();
    }

    /// Falls silent and drops the answer that was being made.
    fn voice_quiet(&mut self) {
        let following = self.voice.following();
        let heard = self.voice.hush();
        if following.is_some() && self.chat.pending() {
            self.chat.stop();
        }
        if let Some((id, words)) = heard {
            self.chat.heard_only(id, words, &self.state);
        }
    }

    /// Goes back to listening when the screen is open, and to rest when it is not.
    fn after_hold(&mut self) {
        if self.voice.mode == Mode::Hold {
            self.voice.mode = Mode::Off;
            if self.voice.open && !self.voice.muted {
                let wake = self.wake();
                self.voice.listen(Mode::Talk, &wake);
            }
        }
    }

    pub fn close_voice(&mut self) {
        self.voice_quiet();
        self.voice.open = false;
        let wake = self.wake();
        self.voice.listen(Mode::Off, &wake);
    }

    fn mute_voice(&mut self, tx: &mut Tx) {
        self.voice.muted = !self.voice.muted;
        let mode = if self.voice.muted { Mode::Off } else { Mode::Talk };
        let wake = self.wake();
        self.voice.listen(mode, &wake);
        self.tap(tx);
    }

    fn asking(&self) -> Option<&crate::tools::Approval> {
        let id = self.voice.following()?;
        let message = self.chat.messages.iter().find(|m| m.id == id)?;
        message.ask.as_ref().filter(|_| message.streaming)
    }

    fn voice_heard(&mut self, text: &str, quick: Option<Quick>, tx: &mut Tx) {
        let facts = self.voice.facts(text);
        self.voice_quiet();
        self.voice.heard(text);
        self.after_hold();
        if quick == Some(Quick::Stop) {
            return;
        }
        let wake = self.wake();
        if let Some(reply) = quick.as_ref().and_then(|quick| self.voice.answer(quick)) {
            self.voice.announce(&reply, &wake);
            self.chat.note(text, &reply, &self.state);
            return;
        }
        let facts = if quick == Some(Quick::Day) { look_up(text, true) } else { facts };
        if self.chat.pending() {
            self.chat.stop();
        }
        self.suggest.stop();
        self.follow.stop();
        if let Some(reply) = self.chat.send_spoken(text, facts, &self.state, wake) {
            self.voice.follow(reply);
            if self.tab != Tab::Chat {
                self.go(Tab::Chat, tx);
            }
            tx.scroll_to_bottom("transcript");
        }
    }

    pub(super) fn drive_voice(&mut self, tx: &mut Tx) -> bool {
        if self.frozen {
            return false;
        }
        let (wanted, reminders, number, urdu) = {
            let settings = &self.state.read().settings;
            (settings.hey_orryn, settings.voice_reminders, settings.voice_number, settings.speak_urdu)
        };
        let setup = self.voice.files.now();
        let ready = setup == Setup::Ready;
        let mut changed = false;
        if matches!(setup, Setup::Getting(_)) {
            tx.wake_after(Duration::from_millis(250));
            changed = true;
        }
        self.voice.set_voice(number);
        self.voice.urdu = urdu;
        let wake = self.wake();

        for event in self.voice.events() {
            changed = true;
            match event {
                Event::Began => self.voice.speaking_now = true,
                Event::Interrupted(heard) => self.voice.interrupted(&heard),
                Event::Pause(text) => self.voice.read_ahead(text),
                Event::Heard(text, quick) => self.voice_heard(&text, quick, tx),
                Event::Nothing => {
                    self.voice.speaking_now = false;
                    self.after_hold();
                    self.voice.carry_on();
                }
                Event::Woke => {
                    if let Some(summon) = SUMMON.get() {
                        summon();
                    }
                    self.voice_talk(tx);
                }
                Event::Silence => {
                    self.voice.mode = Mode::Off;
                    self.voice.open = false;
                }
                Event::Failed(problem) => {
                    self.voice_quiet();
                    self.voice.mode = Mode::Off;
                    if !self.voice.open {
                        self.say(problem.clone(), tx);
                    }
                    self.voice.problem = Some(problem);
                }
            }
        }

        if let Some(id) = self.voice.following() {
            let found = self.chat.messages.iter().find(|m| m.id == id);
            let next = found.map(|message| {
                let answer = reasoning::answer(&message.body).to_string();
                (answer, !message.streaming, message.ask.as_ref().map(|ask| ask.id))
            });
            match next {
                Some((answer, finished, asked)) => {
                    self.voice.read(&answer, finished);
                    if asked.is_some() && asked != self.voice.asked {
                        self.voice.ask_for_tap();
                        self.voice.open = true;
                        if let Some(summon) = SUMMON.get() {
                            summon();
                        }
                    }
                    self.voice.asked = asked;
                }
                None => {
                    self.voice.hush();
                }
            }
        }

        let resting = ready && self.voice.problem.is_none() && !self.voice.open;
        if self.voice.mode == Mode::Off && wanted && resting && !self.voice.active() {
            self.voice.listen(Mode::Wake, &wake);
        } else if self.voice.mode == Mode::Wake && !wanted {
            self.voice.listen(Mode::Off, &wake);
        }
        if ready && reminders {
            if !self.voice.active()
                && let Some(text) = self.voice.upcoming(&wake)
            {
                self.voice.announce(&text, &wake);
            }
            tx.wake_after(MINUTE);
        }
        if self.voice.active() {
            tx.wake_after(TICK);
            changed = true;
        }
        changed
    }
}

fn dial(app: &App, pal: &Pal, stage: Stage, side: f32) -> El {
    let mode = match stage {
        Stage::Idle => 0.0,
        Stage::Listening => 1.0,
        Stage::Thinking => 2.0,
        Stage::Speaking => 3.0,
        Stage::Waiting => 4.0,
    };
    let mut shader = ElementShader::new(ShaderSpec::new(DIAL))
        .uniform_color(if stage == Stage::Idle { pal.muted } else { pal.accent })
        .uniform_f32(mode);
    for bands in &app.voice.levels.bands {
        shader = shader.live_vec4(bands);
    }
    if stage == Stage::Thinking && !app.frozen {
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
            stage == Stage::Thinking && !app.frozen,
        ))
}

/// Centred words. Text that runs right to left stays one block, so its order is right.
fn words(text: &str, size: f32, color: rune::Color, width: f32) -> El {
    let right = text.chars().any(|c| matches!(c as u32, 0x0590..=0x08ff));
    if right {
        return row()
            .w(width)
            .justify_center()
            .child(label(text, size, color).max_w(width).wrap());
    }
    let mut line = row().w(width).flex_wrap().justify_center().gap(size * 0.27);
    for word in text.split_whitespace() {
        // Languages without spaces would be one very wide word.
        if word.chars().count() > 24 {
            return row()
                .w(width)
                .justify_center()
                .child(label(text, size, color).max_w(width).wrap());
        }
        line = line.child(label(word, size, color));
    }
    line
}

fn setup(pal: &Pal, state: &Setup, width: f32) -> El {
    let body = col().key("voice-setup").w(width).items_center().gap(16.0).transition(arrive());
    let size = human_bytes(download_size());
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
                    "Orryn needs its hearing and voice files once, {size}. After that you can talk without internet, and what you say stays on this device."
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
                        let wake = app.wake();
                        app.voice.files.get(wake);
                        tx.request_poll();
                    }),
                )
        }
    }
}

fn controls(app: &App, pal: &Pal, stage: Stage) -> El {
    let round = |key: &'static str, glyph, name: &str| {
        icon_button(pal, key, glyph, name).size(52.0, 52.0).radius(26.0).fill(pal.raised)
    };
    let muted = app.voice.muted || (app.voice.mode == Mode::Off && app.voice.shown.is_none());
    let mute = round(
        "voice-mute",
        if muted { &icons::MIC_OFF } else { &icons::MIC },
        if muted { "Start listening" } else { "Mute the microphone" },
    )
    .on_press(|app: &mut App, tx: &mut Tx| {
        app.voice.problem = None;
        if app.voice.mode == Mode::Off {
            app.voice.muted = true;
        }
        app.mute_voice(tx);
    });
    let (name, glyph, strong) = match stage {
        Stage::Idle => ("Start listening", &icons::MIC, true),
        Stage::Listening => ("Done speaking", &icons::CHECK, app.voice.speaking_now),
        _ => ("Stop", &icons::STOP_FULL, true),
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
        .fill(if strong { pal.accent } else { pal.raised })
        .press_scale(0.93)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            match stage {
                Stage::Idle => app.voice_talk(tx),
                Stage::Listening => app.voice.finish(),
                _ => app.voice_quiet(),
            }
            app.tap(tx);
        })
        .child(
            icon(glyph, 26.0)
                .key(glyph.name)
                .transition(motion::swap())
                .color(if strong { pal.accent_fg } else { pal.secondary }),
        );
    let keyboard = round("voice-type", &icons::KEYBOARD, "Type instead").on_press(
        |app: &mut App, tx: &mut Tx| {
            app.close_voice();
            app.go(Tab::Chat, tx);
            tx.focus("composer", false);
        },
    );
    row().gap(20.0).center_y().shrink().child(mute).child(main).child(keyboard)
}

pub fn view(app: &App, pal: &Pal, window: [f32; 2], insets: [f32; 4]) -> Option<El> {
    if !app.voice.open {
        return None;
    }
    let [top, right, bottom, left] = insets;
    let height = window[1] - top - bottom;
    let room = window[0] - left - right - 40.0;
    // A phone on its side, or a very low window: the words go beside the dial.
    let low = height < 520.0 && room > 480.0;
    let side = if low {
        (height - 170.0).clamp(130.0, 260.0)
    } else {
        (height * 0.40).min(room * 0.86).clamp(150.0, 320.0)
    };
    let width = if low { room - side - 32.0 } else { room }.clamp(200.0, 620.0);
    let files = app.voice.files.now();
    let ready = files == Setup::Ready || app.frozen && app.voice.shown.is_some();
    let ask = app.asking();
    let stage = app.voice.shown.unwrap_or_else(|| app.voice.stage(ask.is_some()));

    let close = row()
        .w_full()
        .h(48.0)
        .shrink()
        .px(12.0)
        .center_y()
        .child(el().grow(1.0))
        .child(
            icon_button(pal, "voice-close", &icons::CLOSE, "Close")
                .on_press(|app: &mut App| app.close_voice()),
        );
    let dial = dial(app, pal, if ready { stage } else { Stage::Idle }, side);
    let mut middle = col().key("voice-words").items_center().gap(20.0).shrink();

    if ready {
        let title = match stage {
            _ if app.voice.problem.is_some() => "Something is in the way",
            Stage::Idle if app.voice.muted => "Muted",
            Stage::Idle => "Ready",
            Stage::Listening if app.voice.speaking_now => "Go on",
            Stage::Listening => "Listening",
            Stage::Thinking => "Thinking",
            Stage::Speaking if app.voice.mute() => "Answer",
            Stage::Speaking => "Speaking",
            Stage::Waiting => "Your turn to decide",
        };
        middle = middle.child(
            display(title, 28.0, pal.text)
                .key(format!("voice-{title}"))
                .shrink()
                .transition(Transition::opacity())
                .live_region(LiveRegion::Polite),
        );
        let doing = app.voice.following().and_then(|id| {
            let message = app.chat.messages.iter().find(|m| m.id == id)?;
            message
                .steps
                .iter()
                .rev()
                .find(|step| step.status == StepStatus::Running && step.work())
                .map(|step| step.label.clone())
        });
        let saying = app.voice.saying();
        let mut caption = col().w(width).min_h(84.0).items_center().gap(10.0).shrink();
        if let Some(problem) = &app.voice.problem {
            caption = caption.child(words(problem, 14.0, pal.danger, width.min(440.0)));
        } else {
            if !app.voice.said.is_empty() {
                caption = caption.child(words(&app.voice.said, 14.0, pal.muted, width));
            }
            if let Some(text) = &saying {
                caption = caption.child(words(text, 19.0, pal.text, width));
                if app.voice.mute() {
                    caption = caption.child(words(
                        "This device has no voice for this language yet, so the answer is only shown",
                        12.5,
                        pal.muted,
                        width.min(360.0),
                    ));
                }
            } else if let Some(doing) = doing.filter(|_| stage == Stage::Thinking) {
                caption = caption.child(words(&doing, 14.0, pal.secondary, width));
            } else if app.voice.said.is_empty() && stage == Stage::Listening {
                caption = caption.child(words(
                    "Say anything, in your own language. You can talk over me at any time.",
                    14.0,
                    pal.muted,
                    width.min(360.0),
                ));
            }
        }
        middle = middle.child(caption);
        if let Some(ask) = ask {
            middle = middle.child(
                col().w(width.min(480.0)).shrink().child(super::chat::approval(pal, ask, "voice")),
            );
        }
    } else {
        middle = middle.child(setup(pal, &files, width));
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
        .modal(false, |app: &mut App| app.close_voice())
        .pt(top)
        .pb(bottom + if low { 12.0 } else { 24.0 })
        .pl(left)
        .pr(right)
        .items_center()
        .transition(Transition::opacity())
        .child(close)
        .child(middle);
    if ready {
        page = page.child(controls(app, pal, stage));
    }
    Some(page)
}
