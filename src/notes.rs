use std::sync::{Arc, LazyLock};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::agent::Wake;
use crate::chat::Chat;
use crate::projects::File;
use crate::state::{OrrynState, SharedState};
use crate::voice::notes::{self as ears, Microphone, Said, Scribe};
use crate::voice::{Hearing, Input, Levels, Mode};

pub const PLACE: &str = "Meetings";
pub const BUSY: &str = "Orryn is taking notes. Stop the notes first, then talk";
const NO_FILES: &str = "Orryn needs its hearing files first. Open Meeting notes in Orryn to download them once";
const NOT_ALLOWED: &str = "Allow the microphone for Orryn, then start the notes again";
const NOT_FROM_HERE: &str = "Open Orryn on the phone to start the notes. Android does not let an app start listening from the background";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub at: u32,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meeting {
    pub name: String,
    pub project: String,
    #[serde(default)]
    pub length: u32,
    #[serde(default)]
    pub lines: Arc<Vec<Line>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Starting,
    Listening,
    Paused,
    Ending,
}

#[derive(Clone)]
pub struct Look {
    pub meeting: Meeting,
    pub stage: Stage,
    pub problem: Option<String>,
    pub time: u32,
    pub levels: Levels,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Chat { id: String, project: String },
    File { name: String, project: String },
    Nothing(Option<String>),
}

struct Taking {
    meeting: Meeting,
    stage: Stage,
    problem: Option<String>,
    spent: Duration,
    since: Option<Instant>,
    line: Sender<Input>,
    levels: Levels,
}

#[derive(Clone, Default)]
struct Recorder {
    now: Arc<Mutex<Option<Taking>>>,
    done: Arc<Mutex<Option<Done>>>,
}

static HERE: LazyLock<Recorder> = LazyLock::new(Recorder::default);
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

pub fn clock(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

pub fn ask(name: &str) -> String {
    format!("Write the notes of “{name}”")
}

impl Meeting {
    fn new(project: &str) -> Self {
        let name = chrono::Local::now().format("Meeting %-d %b %Y, %H.%M").to_string();
        let project = Some(project.trim()).filter(|project| !project.is_empty()).unwrap_or(PLACE).to_string();
        Self { name, project, ..Self::default() }
    }

    fn text(&self) -> String {
        let said: Vec<String> = self.lines.iter().map(|line| format!("[{}] {}", clock(line.at), line.text)).collect();
        format!("{}\nLength: {}\n\n{}\n", self.name, clock(self.length), said.join("\n"))
    }

    fn file(&mut self, state: &mut OrrynState) {
        let text = self.text();
        let minutes = self.length.div_ceil(60).max(1);
        let wanted = self.name.clone();
        let places = std::iter::once(self.project.clone())
            .chain(std::iter::once(PLACE.to_string()))
            .chain((2..).map(|at| format!("{PLACE} {at}")));
        for place in places {
            let place = state.add_project(&place).unwrap_or_else(|| PLACE.into());
            let taken = |name: &str| state.project(&place).is_some_and(|project| project.files.iter().any(|file| file.name == name));
            let name = std::iter::once(wanted.clone())
                .chain((2..).map(|at| format!("{wanted} ({at})")))
                .find(|name| !taken(name))
                .unwrap_or_default();
            let file = File { minutes, ..File::new(&name, &text) };
            if state.change_project(&place, |project| project.add(file)).is_ok() {
                (self.name, self.project) = (name, place);
                return;
            }
        }
    }
}

pub fn on() -> bool {
    HERE.now.lock().is_some()
}

pub fn look() -> Option<Look> {
    HERE.now.lock().as_ref().map(|now| Look {
        meeting: now.meeting.clone(),
        stage: now.stage,
        problem: now.problem.clone(),
        time: now.time(),
        levels: now.levels.clone(),
    })
}

pub fn done() -> Option<Done> {
    HERE.done.lock().take()
}

pub fn pause(pause: bool) {
    HERE.pause(pause);
}

pub fn stop() {
    HERE.stop();
}

pub fn watch(wake: Wake) {
    *WAKE.lock() = Some(wake);
}

fn wake() -> Wake {
    WAKE.lock().clone().unwrap_or_else(|| Arc::new(|| {}))
}

impl Taking {
    fn time(&self) -> u32 {
        (self.spent + self.since.map_or(Duration::ZERO, |since| since.elapsed())).as_secs() as u32
    }

    fn rest(&mut self) {
        self.spent += self.since.take().map_or(Duration::ZERO, |since| since.elapsed());
    }

    fn take(&mut self, said: Said) {
        match said {
            Said::Going => {
                self.problem = None;
                if self.stage != Stage::Ending {
                    self.stage = Stage::Listening;
                    self.since.get_or_insert_with(Instant::now);
                }
            }
            Said::Paused(problem) => {
                self.rest();
                self.problem = problem;
                if self.stage != Stage::Ending {
                    self.stage = Stage::Paused;
                }
            }
            Said::Line(at, text) => {
                Arc::make_mut(&mut self.meeting.lines).push(Line { at, text });
                self.meeting.length = self.time().max(at);
            }
        }
    }
}

pub fn start(project: &str, state: &SharedState) -> Result<(), String> {
    use crate::platform::{microphone, permissions};
    if on() {
        return Ok(());
    }
    if !ears::ready() {
        return Err(NO_FILES.into());
    }
    if !permissions::check("microphone") && !permissions::request("microphone") {
        return Err(NOT_ALLOWED.into());
    }
    if !microphone::keep(true) {
        return Err(NOT_FROM_HERE.into());
    }
    HERE.begin(project, state, crate::voice::hearing, ears::microphone);
    Ok(())
}

impl Recorder {
    fn begin(&self, project: &str, state: &SharedState, hearing: Hearing, microphone: Microphone) {
        let (line, input) = channel();
        let levels = Levels::default();
        let home = ears::home(&state.read().settings.languages);
        let scribe = Scribe { input, back: line.clone(), levels: levels.clone(), home, hearing, microphone };
        *self.now.lock() = Some(Taking {
            meeting: Meeting::new(project),
            stage: Stage::Starting,
            problem: None,
            spent: Duration::ZERO,
            since: None,
            line,
            levels,
        });
        let (mine, state) = (self.clone(), state.clone());
        let listening = std::thread::Builder::new().name("orryn-notes".into()).spawn(move || {
            let length = scribe.run(|said| mine.hear(said, &state));
            mine.end(length, &state);
        });
        if listening.is_err() {
            *self.now.lock() = None;
        }
    }

    fn hear(&self, said: Said, state: &SharedState) {
        let kept = matches!(said, Said::Line(..));
        let meeting = {
            let mut now = self.now.lock();
            let Some(now) = now.as_mut() else { return };
            now.take(said);
            kept.then(|| now.meeting.clone())
        };
        if let Some(meeting) = meeting {
            state.write().keep_meeting(Some(meeting));
        }
        wake()();
    }

    fn end(&self, length: u32, state: &SharedState) {
        let (meeting, problem) = {
            let mut now = self.now.lock();
            let Some(now) = now.as_mut() else { return };
            now.rest();
            now.stage = Stage::Ending;
            now.meeting.length = length.max(now.meeting.length);
            (now.meeting.clone(), now.problem.clone())
        };
        wake()();
        let done = if meeting.lines.is_empty() { Done::Nothing(problem) } else { finish(meeting, state) };
        crate::platform::microphone::keep(false);
        *self.done.lock() = Some(done);
        *self.now.lock() = None;
        wake()();
    }

    fn pause(&self, pause: bool) {
        if let Some(now) = self.now.lock().as_ref().filter(|now| now.stage != Stage::Ending) {
            let _ = now.line.send(Input::Mode(if pause { Mode::Off } else { Mode::Hold }));
        }
    }

    fn stop(&self) {
        if let Some(now) = self.now.lock().as_mut() {
            now.rest();
            now.stage = Stage::Ending;
            let _ = now.line.send(Input::Finish);
        }
        wake()();
    }
}

fn finish(mut meeting: Meeting, state: &SharedState) -> Done {
    let able = {
        let mut state = state.write();
        meeting.file(&mut state);
        state.keep_meeting(None);
        state.engine_ready
    };
    let Meeting { name, project, .. } = meeting;
    match able.then(|| Chat::about(&ask(&name), &project, state, wake())).flatten() {
        Some(id) => Done::Chat { id, project },
        None => Done::File { name, project },
    }
}

pub fn recover(state: &SharedState) -> Option<Done> {
    let mut meeting = {
        let mut state = state.write();
        let left = state.left.take().filter(|_| !on())?;
        if left.lines.is_empty() {
            state.keep_meeting(None);
            return None;
        }
        left
    };
    let mut state = state.write();
    meeting.file(&mut state);
    state.keep_meeting(None);
    Some(Done::File { name: meeting.name, project: meeting.project })
}

pub fn order(value: &str) -> Result<String, String> {
    let starts = match value {
        "toggle" => !on(),
        other => other == "start",
    };
    if starts {
        start("", &crate::state::shared_state())?;
    } else if on() {
        stop();
    } else {
        return Err("Orryn was not taking notes.".into());
    }
    Ok(if starts { "start" } else { "stop" }.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::{MOST_FILES, Project};
    use crate::regression::Run;
    use crate::voice::{Heard, Hears, Home, Sound};

    const RATE: usize = 16_000;

    struct Ears(usize);

    impl Hears for Ears {
        fn write(&mut self, samples: &[f32], _: &Home) -> Heard {
            assert!(samples.len() >= RATE / 2);
            let said = ["We launch on the tenth of March.", "Priya finishes the photos by Friday."];
            let text = said.get(self.0).copied().unwrap_or("...").to_string();
            self.0 += 1;
            Heard { text, code: "en", sure: true }
        }

        fn talking(&self, samples: &[f32]) -> bool {
            samples[0] > 0.05
        }

        fn rest(&self) {}
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let since = Instant::now();
        while !done() {
            assert!(since.elapsed() < Duration::from_secs(20), "{what} did not happen");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    impl Recorder {
        fn feed(&self, seconds: usize, level: f32) {
            let line = self.now.lock().as_ref().map(|now| now.line.clone()).unwrap();
            for _ in 0..seconds * 50 {
                line.send(Input::Sound(vec![level; RATE / 50], Instant::now())).unwrap();
            }
        }

        fn stage(&self) -> Option<Stage> {
            self.now.lock().as_ref().map(|now| now.stage)
        }

        fn lines(&self) -> usize {
            self.now.lock().as_ref().map_or(0, |now| now.meeting.lines.len())
        }

        fn started(run: &Run, project: &str) -> Self {
            let mine = Self::default();
            mine.begin(project, &run.state, || Some(Box::new(Ears(0))), |_, _| Ok(Sound::still()));
            until("listening", || mine.stage() == Some(Stage::Listening));
            mine
        }

        fn finished(&self) -> Done {
            self.stop();
            until("the end", || self.now.lock().is_none());
            self.done.lock().take().unwrap()
        }
    }

    #[test]
    fn a_meeting_is_written_down_and_its_notes_become_a_chat_in_the_project() {
        let run = Run::with(&["The launch moves to the tenth of March."]);
        run.state.write().engine_ready = true;
        let mine = Recorder::started(&run, "Launch");
        mine.feed(3, 0.2);
        mine.feed(2, 0.0);
        until("the first line", || mine.lines() == 1);
        mine.pause(true);
        until("the pause", || mine.stage() == Some(Stage::Paused));
        mine.feed(3, 0.2);
        mine.pause(false);
        until("going on", || mine.stage() == Some(Stage::Listening));
        mine.feed(60, 0.0);
        mine.feed(3, 0.2);
        let Done::Chat { id, project } = mine.finished() else { panic!("no chat") };
        assert_eq!(project, "Launch");
        let written = || run.state.read().sessions.iter().any(|chat| chat.id == id && chat.messages.last().is_some_and(|m| m.body.contains("tenth of March")));
        until("the notes", written);
        let state = run.state.read();
        assert_eq!(state.sessions.iter().find(|chat| chat.id == id).unwrap().folder.as_deref(), Some("Launch"));
        let file = &state.project("Launch").unwrap().files[0];
        assert!(file.text.contains("[0:00] We launch on the tenth of March."), "{}", file.text);
        assert!(file.text.contains("[1:04] Priya finishes the photos by Friday."), "the pause is left out: {}", file.text);
        assert_eq!(file.pages(), "Meeting, 2 min");
        let told = run.model.script.seen(0).last_user().to_string() + &run.model.script.seen(0).context;
        assert!(told.contains("Priya finishes the photos") && told.contains(MADE_BY_A_COMPUTER), "{told}");
    }

    const MADE_BY_A_COMPUTER: &str = "A computer wrote the transcript";

    #[test]
    fn a_quiet_meeting_leaves_nothing_behind() {
        let run = Run::with(&[]);
        let mine = Recorder::started(&run, "");
        mine.feed(5, 0.0);
        assert_eq!(mine.finished(), Done::Nothing(None));
        assert!(run.state.read().projects.is_empty() && run.state.read().sessions.is_empty());
    }

    #[test]
    fn a_microphone_that_fails_pauses_the_notes_and_says_why() {
        let run = Run::with(&[]);
        let mine = Recorder::default();
        mine.begin("", &run.state, || Some(Box::new(Ears(0))), |_, _| Err("No microphone".into()));
        until("the pause", || mine.stage() == Some(Stage::Paused));
        assert_eq!(mine.finished(), Done::Nothing(Some("No microphone".into())));
    }

    fn meeting(project: &str) -> Meeting {
        let lines = vec![Line { at: 3_725, text: "Goodbye".into() }];
        Meeting { name: "Meeting 1 Mar 2026, 09.00".into(), project: project.into(), length: 3_730, lines: Arc::new(lines) }
    }

    #[test]
    fn two_meetings_in_one_minute_and_a_full_project_lose_nothing() {
        let run = Run::with(&[]);
        let state = &mut *run.state.write();
        for name in ["Meeting 1 Mar 2026, 09.00", "Meeting 1 Mar 2026, 09.00 (2)"] {
            let mut one = meeting("Work");
            one.file(state);
            assert_eq!((one.name.as_str(), one.project.as_str()), (name, "Work"));
        }
        let mut full = Project::new("Full");
        for at in 0..MOST_FILES {
            full.add(File::new(&at.to_string(), "text")).unwrap();
        }
        state.projects.push(full);
        let mut one = meeting("Full");
        one.file(state);
        assert_eq!(one.project, PLACE);
        let file = &state.project(PLACE).unwrap().files[0];
        assert!(file.text.contains("[1:02:05] Goodbye") && file.minutes == 63, "{}", file.text);
    }

    #[test]
    fn a_meeting_cut_off_by_a_crash_is_saved_on_the_next_start() {
        let run = Run::with(&[]);
        run.state.write().left = Some(meeting(PLACE));
        assert!(matches!(recover(&run.state), Some(Done::File { project, .. }) if project == PLACE));
        assert!(run.state.read().project(PLACE).is_some_and(|project| project.files.len() == 1));
        assert_eq!(recover(&run.state), None);
    }

    #[test]
    fn a_long_meeting_is_read_from_start_to_end() {
        let lines = (0..1_500).map(|at| Line { at: at * 4, text: format!("Point {at} is about the budget of the spring campaign and the shop.") });
        let long = Meeting { length: 6_000, lines: Arc::new(lines.collect()), ..meeting("Work") };
        let parts = crate::agent::parts_in(&long.text());
        assert!(parts > 3);
        let mut replies = vec!["Priya owns the budget."; parts];
        replies.push("All of it was about the budget.");
        let mut run = Run::with(&replies);
        let name = {
            let mut long = long;
            long.file(&mut run.state.write());
            long.name
        };
        run.chat.project = Some("Work".into());
        assert_eq!(run.ask(&ask(&name)), "All of it was about the budget.");
        let last = run.model.script.seen(parts);
        let last = last.last_user().to_string() + &last.context;
        assert_eq!(last.matches("Priya owns the budget.").count(), parts, "{last}");
        assert!(run.model.script.seen(parts - 1).last_user().contains("Point 1499 is"), "the end was read too");
    }
}
