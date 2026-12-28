use std::sync::Arc;
use std::time::Duration;

use rune::{El, LiveRegion, ScrollSpec, Tx, col, el, icon, row};

use super::motion::arrive;
use super::theme::{Kind, Pal, button, display, icon_button, label, pill, strong};
use super::{App, MOBILE, Sheet, icons, voice};
use crate::notes::{self, Done, Line, Look, PLACE, Stage, clock};
use crate::voice::{Levels, Stage as Heard};

const SHOWN: usize = 60;

#[derive(Default)]
pub struct Notes {
    project: Option<String>,
    problem: Option<String>,
    seen: (usize, u32, Stage),
    sample: Option<Look>,
}

impl App {
    pub fn open_notes(&mut self, tx: &mut Tx) {
        self.notes.project = self.chat.place(&self.state.read());
        self.notes.problem = None;
        self.sheet = Some(Sheet::Notes);
        self.tap(tx);
    }

    fn start_notes(&mut self, tx: &mut Tx) {
        let project = self.notes.project.clone().unwrap_or_default();
        self.voice.let_go();
        self.notes.problem = notes::start(&project, &self.state).err();
        self.tap(tx);
        tx.request_poll();
    }

    pub(super) fn follow_notes(&mut self, tx: &mut Tx) -> bool {
        let open = matches!(self.sheet, Some(Sheet::Notes));
        let now = notes::look().map(|look| (look.meeting.lines.len(), look.time, look.stage)).unwrap_or_default();
        if notes::on() {
            tx.wake_after(Duration::from_millis(if open { 100 } else { 1_000 }));
        }
        let changed = now != self.notes.seen;
        if open && now.0 > self.notes.seen.0 {
            tx.scroll_to_bottom("notes-lines");
        }
        self.notes.seen = now;
        match notes::done() {
            Some(done) => self.notes_done(done, open, tx),
            None => return changed || open && notes::on(),
        }
        true
    }

    pub(super) fn recover_notes(&mut self, tx: &mut Tx) {
        let wake = self.wake();
        notes::watch(wake);
        if let Some(Done::File { project, .. }) = notes::recover(&self.state) {
            self.say(format!("Orryn closed during a meeting. What it heard is saved in {project}"), tx);
        }
    }

    fn notes_done(&mut self, done: Done, open: bool, tx: &mut Tx) {
        match done {
            Done::Chat { id, project } => {
                if open || self.chat.messages.is_empty() && self.composer.text.is_empty() {
                    self.sheet = None;
                    self.open_session(&id, tx);
                } else {
                    self.say(format!("Your meeting notes are being written in {project}"), tx);
                }
            }
            Done::File { project, .. } => {
                if open {
                    self.open_project(&project);
                }
                self.say(format!("What was said is saved in {project}. Add a model to have the notes written"), tx);
            }
            Done::Nothing(problem) => {
                let text = problem.unwrap_or_else(|| "Nobody spoke, so there are no notes".into());
                self.notes.problem = open.then(|| text.clone());
                if !open {
                    self.say(text, tx);
                }
            }
        }
    }

    pub fn sample_notes(&mut self, stage: Stage) {
        let said = [
            (4, "Good morning everyone. Let us start with the launch date."),
            (19, "The packaging is late, so I would move it from the third to the tenth of March."),
            (41, "That works for me. Then the shop page has to be ready by the sixth."),
            (58, "Priya, can you finish the photos by Friday?"),
            (66, "Yes, Friday is fine. I still need the blue one from the warehouse."),
            (83, "I will send it today. What about the price?"),
            (97, "Let us keep twenty-nine euros and look at it again in April."),
        ];
        let lines = said.map(|(at, text)| Line { at, text: text.into() });
        self.notes.sample = Some(Look {
            meeting: notes::Meeting {
                name: "Meeting 28 Dec 2026, 14.05".into(),
                project: PLACE.into(),
                length: 754,
                lines: Arc::new(lines.into()),
            },
            stage,
            problem: None,
            time: 754,
            levels: Levels::default(),
        });
    }
}

fn now(app: &App) -> Option<Look> {
    if app.frozen { app.notes.sample.clone() } else { notes::look() }
}

fn state(look: &Look) -> &'static str {
    match look.stage {
        Stage::Starting => "Getting ready…",
        Stage::Listening => "Taking notes",
        Stage::Paused => "Paused",
        Stage::Ending => "Writing down the last words…",
    }
}

pub fn title(app: &App) -> String {
    now(app).map_or_else(|| "Meeting notes".into(), |look| look.meeting.name)
}

pub fn view(app: &App, pal: &Pal, width: f32) -> El {
    let files = app.voice.files.now();
    match now(app) {
        Some(look) => taking(app, pal, &look),
        None if files != crate::voice::Setup::Ready && !app.frozen => {
            row().w_full().justify_center().py(12.0).child(voice::setup(app, pal, &files, width))
        }
        None => start(app, pal),
    }
}

fn start(app: &App, pal: &Pal) -> El {
    let chosen = app.notes.project.clone().unwrap_or_else(|| PLACE.into());
    let mut places = app.state.read().folders();
    if !places.iter().any(|place| place == PLACE) {
        places.insert(0, PLACE.into());
    }
    let places = places.into_iter().map(|place| {
        let to = place.clone();
        pill(pal, format!("notes-in-{place}"), &place, place == chosen).on_press(move |app: &mut App, tx: &mut Tx| {
            app.notes.project = Some(to.clone());
            app.tap(tx);
        })
    });
    let point = |glyph, text: &str| {
        row()
            .w_full()
            .gap(12.0)
            .child(icon(glyph, 17.0).color(pal.accent).shrink())
            .child(label(text, 13.5, pal.secondary).grow(1.0).min_w(0.0).wrap())
    };
    let here = if MOBILE { "phone" } else { "computer" };
    col()
        .w_full()
        .gap(18.0)
        .child(
            col()
                .w_full()
                .gap(12.0)
                .child(point(&icons::MIC, &format!("Put the {here} where it hears everyone. It writes down what is said, also with the window closed.")))
                .child(point(&icons::CHECK, "When you stop, Orryn writes a summary, the decisions and who does what."))
                .child(point(&icons::SHIELD, "Listening happens on this device. The sound is never saved, only the words, encrypted.")),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(label("Keep them in", 12.5, pal.muted))
                .child(row().w_full().gap(8.0).flex_wrap().children(places)),
        )
        .children(app.notes.problem.clone().map(|problem| {
            label(problem, 13.0, pal.danger).w_full().wrap().live_region(LiveRegion::Polite)
        }))
        .child(
            button(pal, "notes-start", "Start", Kind::Primary)
                .w_full()
                .h(46.0)
                .radius(23.0)
                .on_press(|app: &mut App, tx: &mut Tx| app.start_notes(tx)),
        )
        .child(label("Tell the others that notes are being taken.", 12.5, pal.muted).w_full().wrap())
}

fn taking(app: &App, pal: &Pal, look: &Look) -> El {
    let listening = look.stage == Stage::Listening;
    let head = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(voice::dial(
            &look.levels,
            app.frozen,
            pal,
            if listening { Heard::Listening } else { Heard::Idle },
            if listening { pal.accent } else { pal.muted },
            84.0,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(display(clock(look.time), 34.0, pal.text).key("notes-time"))
                .child(label(state(look), 13.5, pal.secondary).live_region(LiveRegion::Polite)),
        );
    let from = look.meeting.lines.len().saturating_sub(SHOWN);
    let said = look.meeting.lines[from..].iter().enumerate().map(|(at, line)| {
        row()
            .key(format!("said-{}", from + at))
            .w_full()
            .gap(12.0)
            .transition(arrive())
            .child(label(clock(line.at), 12.0, pal.muted).w(44.0).shrink().pt(2.0))
            .child(label(line.text.clone(), 14.0, pal.text).grow(1.0).min_w(0.0).wrap())
    });
    let empty = look.meeting.lines.is_empty();
    let lines = col()
        .key("notes-lines")
        .w_full()
        .h(if MOBILE { 300.0 } else { 280.0 })
        .gap(12.0)
        .px(14.0)
        .py(14.0)
        .radius(18.0)
        .fill(pal.raised)
        .scroll(ScrollSpec::default())
        .children(said)
        .children(empty.then(|| label("What is said appears here a few seconds later.", 13.5, pal.muted).w_full().wrap()));
    let paused = look.stage == Stage::Paused;
    let ending = look.stage == Stage::Ending;
    let actions = row()
        .w_full()
        .gap(10.0)
        .child(
            button(pal, "notes-pause", if paused { "Go on" } else { "Pause" }, Kind::Secondary)
                .grow(1.0)
                .h(46.0)
                .radius(23.0)
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    notes::pause(!paused);
                    app.tap(tx);
                }),
        )
        .child(
            button(pal, "notes-stop", "Stop and write", Kind::Primary)
                .grow(1.0)
                .h(46.0)
                .radius(23.0)
                .on_press(|app: &mut App, tx: &mut Tx| {
                    notes::stop();
                    app.tap(tx);
                }),
        );
    col()
        .w_full()
        .gap(16.0)
        .child(head)
        .children(look.problem.clone().map(|problem| label(problem, 13.0, pal.danger).w_full().wrap()))
        .children((!ending).then_some(actions))
        .child(lines)
        .children((!ending).then(|| label("You can close this. Orryn keeps taking notes.", 12.5, pal.muted).w_full().wrap()))
}

pub fn strip(app: &App, pal: &Pal) -> Option<El> {
    if matches!(app.sheet, Some(Sheet::Notes)) {
        return None;
    }
    let look = now(app)?;
    let (paused, ending) = (look.stage == Stage::Paused, look.stage == Stage::Ending);
    let ink = if look.stage == Stage::Listening { pal.accent } else { pal.muted };
    Some(
        row()
            .key("notes-strip")
            .role("button")
            .label(format!("{}, {}", state(&look), clock(look.time)))
            .focusable(true)
            .w_full()
            .h(44.0)
            .shrink()
            .pl(18.0)
            .pr(8.0)
            .gap(10.0)
            .center_y()
            .fill(pal.accent_soft)
            .on_press(|app: &mut App| app.sheet = Some(Sheet::Notes))
            .child(el().size(8.0, 8.0).radius(4.0).fill(ink).shrink())
            .child(label(state(&look), 13.0, pal.text).truncate().min_w(0.0))
            .child(strong(clock(look.time), 13.0, pal.secondary).grow(1.0))
            .children((!ending).then(|| {
                icon_button(pal, "strip-pause", if paused { &icons::PLAY } else { &icons::PAUSE }, if paused { "Go on" } else { "Pause" })
                    .on_press(move |app: &mut App, tx: &mut Tx| {
                        notes::pause(!paused);
                        app.tap(tx);
                    })
            }))
            .children((!ending).then(|| {
                icon_button(pal, "strip-stop", &icons::STOP_FULL, "Stop and write the notes").on_press(|app: &mut App, tx: &mut Tx| {
                    notes::stop();
                    app.tap(tx);
                })
            })),
    )
}
