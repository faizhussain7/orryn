use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::pointer::{Area, Look, Picture, Pointer, Spot};
use crate::files::{self, Saved};
use crate::tools::Approval;

const TITLE: usize = 90;
const SUB: usize = 140;
const STAYS: f64 = 3.0;
const CHOOSING: f64 = 6.0;
const READING: f64 = 0.045;
const AGREED: f64 = 2.5;
const YOURS: &str = if super::PHONE { "Your turn" } else { "You have the mouse" };
const STOPPING: &str = "Stopping…";

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Place {
    pub display: i64,
    pub area: Area,
    pub room: Spot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Calm,
    #[default]
    Normal,
    Fast,
}

impl Pace {
    pub const ALL: [(Self, &'static str); 3] = [(Self::Calm, "Calm"), (Self::Normal, "Normal"), (Self::Fast, "Fast")];

    fn share(self) -> f64 {
        match self {
            Self::Calm => 1.5,
            Self::Normal => 1.0,
            Self::Fast => 0.6,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Rest,
    Small,
    Work,
    Yours,
    Lost,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    pub id: u64,
    pub title: String,
    pub text: String,
    pub note: String,
    pub accept: String,
    pub beside: Option<Area>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub text: String,
    pub beside: Area,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Shown {
    pub mode: Mode,
    pub title: String,
    pub sub: String,
    pub card: Option<Card>,
    pub note: Option<Note>,
    pub display: i64,
    pub room: Spot,
    pub away: bool,
    pub undo: bool,
    #[serde(skip)]
    pub holds: Option<Area>,
}

impl Shown {
    pub fn working(&self) -> bool {
        matches!(self.mode, Mode::Work | Mode::Yours | Mode::Lost)
    }
}

type Reply = Box<dyn FnOnce(bool) + Send>;

#[derive(Default)]
struct Show {
    stops: Vec<Arc<AtomicBool>>,
    shown: Shown,
    doing: String,
    pointer: Pointer,
    home: Option<(i64, Spot)>,
    reply: Option<Reply>,
    ends: Option<f64>,
    spoken: bool,
    agreed: Option<f64>,
    saved: Vec<Saved>,
    small: String,
}

static SHOW: LazyLock<Mutex<Show>> = LazyLock::new(Mutex::default);
static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
static PAINTER: OnceLock<fn()> = OnceLock::new();

fn now() -> f64 {
    BEGAN.elapsed().as_secs_f64() + 1.0
}

fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    super::short(&text, most)
}

impl Show {
    fn on(&self) -> bool {
        !self.stops.is_empty()
    }

    fn home(&self) -> Spot {
        let [wide, high] = self.shown.room;
        let start = [wide / 2.0, if cfg!(target_os = "windows") { high - 60.0 } else { 48.0 }];
        self.home.filter(|(display, _)| *display == self.shown.display).map_or(start, |(_, home)| home)
    }

    fn begin(&mut self, now: f64, stop: &Arc<AtomicBool>) {
        if !self.on() {
            self.pointer.look = Look::Full;
            let (display, room) = if self.pointer.away(now) { (self.shown.display, self.shown.room) } else { Default::default() };
            self.shown = Shown { mode: Mode::Work, title: "Working…".into(), display, room, ..Shown::default() };
            self.ends = None;
            self.agreed = None;
            self.saved.clear();
        }
        self.stops.push(stop.clone());
    }

    fn say(&mut self, text: &str) {
        if self.on() {
            self.doing = cut(text, TITLE);
            self.shown.title.clone_from(&self.doing);
            self.shown.sub.clear();
            self.shown.note = None;
            self.shown.mode = Mode::Work;
            self.pointer.look = Look::Full;
        }
    }

    fn aim(&mut self, now: f64, place: &Place) -> f64 {
        if !self.on() {
            return 0.0;
        }
        if self.shown.display != place.display || self.shown.room != place.room {
            self.shown.display = place.display;
            self.shown.room = place.room;
            self.pointer = self.pointer.fresh();
        }
        self.pointer.aim(now, self.home(), place.area)
    }

    fn yours(&mut self, on: bool) {
        match (on, self.shown.mode) {
            (true, Mode::Work | Mode::Lost) if self.shown.card.is_none() => {
                self.shown.mode = Mode::Yours;
                self.shown.title = YOURS.into();
                self.shown.sub.clear();
                self.pointer.look = Look::Hollow;
                self.agreed = None;
            }
            (false, Mode::Yours) => {
                self.shown.mode = Mode::Work;
                self.shown.title.clone_from(&self.doing);
                self.pointer.look = Look::Full;
            }
            _ => {}
        }
    }

    fn ask(&mut self, stop: &Arc<AtomicBool>, approval: &Approval, reply: Reply) {
        if !self.stops.iter().any(|known| Arc::ptr_eq(known, stop)) {
            return;
        }
        self.yours(false);
        self.shown.mode = Mode::Work;
        self.shown.title = "Waiting for your OK".into();
        self.shown.sub.clear();
        self.pointer.look = Look::Full;
        let mut lines = approval.text.lines().map(|line| cut(line, SUB)).filter(|line| !line.is_empty());
        let step = if approval.title == super::rules::STEP { lines.next() } else { None };
        self.shown.card = Some(Card {
            id: approval.id,
            title: step.map_or_else(|| approval.title.to_string(), |step| format!("{step}?")),
            text: lines.collect::<Vec<_>>().join("\n"),
            note: approval.note.clone().unwrap_or_default(),
            accept: approval.accept.into(),
            beside: self.pointer.holding(),
        });
        self.reply = Some(reply);
    }

    fn agrees(&self, now: f64) -> bool {
        self.agreed.is_some_and(|at| now - at < AGREED)
    }

    fn answered(&mut self, now: f64, id: u64) {
        if self.shown.card.take_if(|card| card.id == id).is_some() {
            self.reply = None;
            self.agreed = Some(now);
            self.shown.title.clone_from(&self.doing);
        }
    }

    fn answer(&mut self, now: f64, id: u64) -> Option<Reply> {
        self.shown.card.as_ref().filter(|card| card.id == id)?;
        let reply = self.reply.take();
        self.answered(now, id);
        reply
    }

    fn lost(&mut self, problem: &str) {
        if self.on() {
            self.pointer.rest(now());
            self.shown.mode = Mode::Lost;
            self.shown.title = "That did not work".into();
            self.shown.sub = cut(problem, SUB);
        }
    }

    fn finish(&mut self, now: f64, stop: &Arc<AtomicBool>, end: End) {
        let before = self.stops.len();
        self.stops.retain(|known| !Arc::ptr_eq(known, stop));
        if self.stops.len() == before || self.on() {
            return;
        }
        self.pointer.look = if end.good { Look::Done } else { Look::Full };
        let long = self.pointer.home(now, self.home());
        self.shown.card = None;
        self.shown.note = None;
        self.reply = None;
        if self.spoken || end.title.is_empty() {
            self.ends = Some(now + long);
            return;
        }
        self.shown.mode = Mode::Done;
        self.shown.undo = !end.saved.is_empty();
        self.saved = end.saved;
        self.tell(now + long, &end.title, &end.sub);
    }

    fn tell(&mut self, now: f64, title: &str, sub: &str) {
        self.shown.title = cut(title, TITLE);
        self.shown.sub = cut(sub, SUB);
        let letters = self.shown.title.chars().count() + self.shown.sub.chars().count();
        let stays = if self.shown.undo { CHOOSING } else { STAYS };
        self.ends = Some(now + stays + letters as f64 * READING);
    }

    fn undo(&mut self, now: f64) -> Vec<Saved> {
        self.shown.undo = false;
        self.ends = self.ends.map(|_| now + STAYS);
        std::mem::take(&mut self.saved)
    }

    fn undone(&mut self, now: f64, outcomes: &[Result<String, String>]) {
        if self.shown.mode != Mode::Done {
            return;
        }
        let failed: Vec<&String> = outcomes.iter().filter_map(|outcome| outcome.as_ref().err()).collect();
        let well: Vec<&String> = outcomes.iter().flatten().collect();
        let (title, sub) = match (well.as_slice(), failed.as_slice()) {
            ([only], []) => ((*only).clone(), String::new()),
            (all, []) => (format!("{} files are as they were before", all.len()), String::new()),
            ([], [first, ..]) => ("That was not undone".into(), (*first).clone()),
            (_, [first, ..]) => ("Not all of it was undone".into(), (*first).clone()),
        };
        self.tell(now, &title, &sub);
    }

    fn view(&mut self, now: f64) -> (Shown, Option<Duration>) {
        if self.ends.take_if(|ends| *ends <= now).is_some() {
            self.shown.mode = Mode::Rest;
        }
        self.shown.away = self.pointer.away(now);
        self.shown.holds = self.pointer.holding();
        let left = [self.ends.map(|ends| ends - now), self.pointer.returns(now)];
        let next = left.into_iter().flatten().reduce(f64::min);
        let shown = if self.shown.mode == Mode::Rest && !self.small.is_empty() && !self.spoken {
            Shown { mode: Mode::Small, title: self.small.clone(), ..Shown::default() }
        } else {
            self.shown.clone()
        };
        (shown, next.map(|next| Duration::from_secs_f64(next.max(0.001))))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct End {
    pub title: String,
    pub sub: String,
    pub good: bool,
    pub saved: Vec<Saved>,
}

impl End {
    pub fn told(answer: &str, good: bool) -> Self {
        let plain = crate::background::readable(answer);
        let mut lines = plain.lines().map(str::trim).filter(|line| !line.is_empty());
        let first = lines.next().unwrap_or_default();
        let end = first
            .char_indices()
            .find(|(at, letter)| {
                let after = &first[at + letter.len_utf8()..];
                matches!(letter, '。' | '！' | '？' | '।' | '؟') || matches!(letter, '.' | '!' | '?') && after.starts_with(char::is_whitespace)
            })
            .map_or(first.len(), |(at, letter)| at + letter.len_utf8());
        let (title, rest) = first.split_at(end);
        let rest = rest.trim();
        Self {
            title: title.trim_end_matches('.').to_string(),
            sub: if rest.is_empty() { lines.next().unwrap_or_default().to_string() } else { rest.to_string() },
            good,
            saved: Vec::new(),
        }
    }

    pub fn stopped() -> Self {
        Self { title: "Stopped".into(), sub: "Nothing more was pressed or typed".into(), ..Self::default() }
    }

    pub fn with(self, saved: Vec<Saved>) -> Self {
        Self { saved, ..self }
    }
}

pub struct Turn(Arc<AtomicBool>);

impl Drop for Turn {
    fn drop(&mut self) {
        finish(&self.0, End::default());
    }
}

fn change<R>(act: impl FnOnce(&mut Show) -> R) -> R {
    let done = act(&mut SHOW.lock());
    if let Some(paint) = PAINTER.get() {
        paint();
    }
    done
}

pub fn painted_by(paint: fn()) {
    let _ = PAINTER.set(paint);
}

pub fn begin(stop: &Arc<AtomicBool>) -> Turn {
    change(|show| show.begin(now(), stop));
    Turn(stop.clone())
}

pub fn finish(stop: &Arc<AtomicBool>, end: End) {
    change(|show| show.finish(now(), stop, end));
}

pub fn say(text: &str) {
    change(|show| show.say(text));
}

pub fn aim(place: &Place) -> Duration {
    Duration::from_secs_f64(change(|show| show.aim(now(), place)))
}

pub fn press() {
    change(|show| show.pointer.press(now()));
}

pub fn typing(on: bool) {
    change(|show| {
        show.pointer.typing(now(), on);
        if !on {
            show.pointer.rest(now());
        }
    });
}

pub fn rest() {
    change(|show| show.pointer.rest(now()));
}

pub fn carry(place: &Place) {
    change(|show| {
        if show.on() && show.shown.display == place.display {
            let home = show.home();
            show.pointer.carry(now(), home, place.area);
            show.pointer.drop(now());
        }
    });
}

pub fn home() {
    change(|show| {
        let home = show.home();
        show.pointer.home(now(), home)
    });
}

pub fn point(text: &str) {
    change(|show| {
        if let Some(beside) = show.pointer.holding().filter(|_| !text.trim().is_empty()) {
            show.shown.note = Some(Note { text: cut(text, SUB), beside });
        }
    });
}

pub fn yours(on: bool) {
    change(|show| show.yours(on));
}

pub fn went_on() -> bool {
    SHOW.lock().agrees(now())
}

pub fn go_on() {
    change(|show| {
        show.yours(false);
        show.agreed = Some(now());
    });
}

pub fn lost(problem: &str) {
    change(|show| show.lost(problem));
}

pub fn ask(stop: &Arc<AtomicBool>, approval: &Approval, reply: impl FnOnce(bool) + Send + 'static) {
    change(|show| show.ask(stop, approval, Box::new(reply)));
}

pub fn answered(id: u64) {
    change(|show| show.answered(now(), id));
}

pub fn answer(id: u64, yes: bool) {
    if let Some(reply) = change(|show| show.answer(now(), id)) {
        reply(yes);
    }
}

pub fn stop() {
    change(|show| {
        for stop in &show.stops {
            stop.store(true, Ordering::Relaxed);
        }
        if show.on() {
            show.doing = STOPPING.into();
            show.shown.title = STOPPING.into();
            show.shown.sub.clear();
            show.shown.mode = Mode::Work;
            show.shown.card = None;
            show.reply = None;
        }
    });
}

pub fn close() {
    change(|show| show.ends = show.ends.and(Some(0.0)));
}

pub fn undo() {
    let saved = change(|show| show.undo(now()));
    let outcomes: Vec<_> =
        saved.iter().map(|one| files::undo(&one.path, &one.written, one.before.as_deref())).collect();
    if !outcomes.is_empty() {
        change(|show| show.undone(now(), &outcomes));
    }
}

pub fn small(text: &str) {
    if SHOW.lock().small != text {
        change(|show| show.small = text.to_string());
    }
}

pub fn tune(pace: Pace) {
    SHOW.lock().pointer.pace = pace.share();
}

pub fn calm(still: bool) {
    SHOW.lock().pointer.still = still;
}

pub fn spoken(on: bool) {
    SHOW.lock().spoken = on;
}

pub fn home_at(display: i64, spot: Spot) {
    SHOW.lock().home = Some((display, spot));
}

pub fn working() -> bool {
    SHOW.lock().shown.working()
}

pub fn view() -> (Shown, Option<Duration>) {
    SHOW.lock().view(now())
}

pub fn picture() -> Picture {
    let show = SHOW.lock();
    show.pointer.picture(now(), show.home())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place { display: 1, area: [900.0, 600.0, 96.0, 32.0], room: [1440.0, 900.0] };

    fn asking(id: u64) -> Approval {
        Approval { id, title: "Press “Send”?", text: "In Mail".into(), note: None, accept: "Send", always: None, rest: true }
    }

    fn working() -> (Show, Arc<AtomicBool>) {
        let (mut show, stop) = (Show::default(), Arc::default());
        show.begin(0.5, &stop);
        show.say("Pressing “Send” in Mail");
        (show, stop)
    }

    #[test]
    fn it_shows_each_step_and_ends_with_what_was_done() {
        let (mut show, stop) = working();
        assert!(show.aim(1.0, &PLACE) > 0.3);
        let (shown, _) = show.view(1.5);
        assert!(shown.working() && shown.away && shown.title == "Pressing “Send” in Mail");
        show.finish(3.0, &stop, End::told("Sent to **Omar**. The invoice is attached.\n\nMore", true));
        let (shown, wake) = show.view(3.1);
        assert_eq!((shown.mode, shown.title.as_str(), shown.sub.as_str()), (Mode::Done, "Sent to Omar", "The invoice is attached."));
        assert!(shown.away && wake.unwrap() < Duration::from_secs(1));
        let (shown, wake) = show.view(4.0);
        assert!(!shown.away && wake.unwrap() > Duration::from_secs(2));
        assert_eq!(show.view(12.0).0.mode, Mode::Rest);
        assert!(show.view(12.1).1.is_none());
    }

    #[test]
    fn a_question_stands_beside_the_button_and_is_answered_once() {
        let (mut show, stop) = working();
        show.aim(1.0, &PLACE);
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        show.ask(&stop, &asking(7), Box::new(move |yes| heard.lock().push(yes)));
        let card = show.view(1.2).0.card.unwrap();
        assert_eq!((card.id, card.beside, card.accept.as_str()), (7, Some(PLACE.area), "Send"));
        assert!(show.answer(1.2, 6).is_none());
        assert!(!show.agrees(1.2));
        show.answer(1.2, 7).unwrap()(true);
        assert!(show.answer(1.2, 7).is_none());
        assert!(show.agrees(1.5) && !show.agrees(9.0));
        assert_eq!(*said.lock(), [true]);
        assert!(show.view(1.3).0.card.is_none());
        show.ask(&Arc::default(), &asking(8), Box::new(|_| {}));
        assert!(show.view(1.4).0.card.is_none());
    }

    #[test]
    fn it_steps_aside_for_the_user_and_takes_up_the_same_step() {
        let (mut show, stop) = working();
        show.yours(true);
        assert_eq!((show.shown.mode, show.pointer.look), (Mode::Yours, Look::Hollow));
        show.yours(false);
        assert_eq!((show.shown.mode, show.shown.title.as_str()), (Mode::Work, "Pressing “Send” in Mail"));
        show.ask(&stop, &asking(1), Box::new(|_| {}));
        show.yours(true);
        assert_eq!(show.shown.mode, Mode::Work);
    }

    fn file(path: &str) -> Saved {
        Saved { path: path.into(), written: "mark".into(), before: None }
    }

    #[test]
    fn saved_files_can_be_put_back_from_the_bar_once() {
        let (mut show, stop) = working();
        show.finish(3.0, &stop, End::told("Your report is ready.", true).with(vec![file("a.md"), file("b.md")]));
        let (shown, wake) = show.view(3.1);
        assert!(shown.undo && shown.mode == Mode::Done && wake.is_some());
        assert_eq!(show.undo(4.0).len(), 2);
        assert!(show.undo(4.0).is_empty());
        show.undone(4.0, &[Ok("Removed a.md".into()), Ok("Removed b.md".into())]);
        let shown = show.view(4.1).0;
        assert_eq!((shown.title.as_str(), shown.undo), ("2 files are as they were before", false));
        show.undone(4.2, &[Ok("Removed a.md".into())]);
        assert_eq!(show.view(4.3).0.title, "Removed a.md");
        show.undone(4.4, &[Ok("Removed a.md".into()), Err("b.md was changed".into())]);
        let shown = show.view(4.5).0;
        assert_eq!((shown.title.as_str(), shown.sub.as_str()), ("Not all of it was undone", "b.md was changed"));
        assert_eq!(show.view(40.0).0.mode, Mode::Rest);
        show.begin(41.0, &Arc::default());
        assert!(!show.view(41.1).0.undo);
    }

    #[test]
    fn a_stopped_task_can_still_put_its_files_back() {
        let (mut show, stop) = working();
        show.finish(3.0, &stop, End::stopped().with(vec![file("a.md")]));
        assert!(show.view(3.1).0.undo);
    }

    #[test]
    fn quiet_work_is_a_small_sign_that_gives_way_to_everything_else() {
        let mut show = Show { small: "3 of 5".into(), ..Show::default() };
        let shown = show.view(1.0).0;
        assert_eq!((shown.mode, shown.title.as_str(), shown.working()), (Mode::Small, "3 of 5", false));
        let stop = Arc::default();
        show.begin(1.1, &stop);
        assert_eq!(show.view(1.2).0.mode, Mode::Work);
        show.finish(2.0, &stop, End::told("Done.", true));
        assert_eq!(show.view(2.5).0.mode, Mode::Done);
        assert_eq!(show.view(20.0).0.mode, Mode::Small);
        show.spoken = true;
        assert_eq!(show.view(21.0).0.mode, Mode::Rest);
    }

    #[test]
    fn two_tasks_share_the_bar_until_both_end() {
        let (mut show, first) = working();
        let second = Arc::default();
        show.begin(0.6, &second);
        show.finish(2.0, &first, End::told("One is ready.", true));
        assert!(show.view(2.1).0.working());
        show.finish(3.0, &second, End::stopped());
        assert_eq!(show.view(3.1).0.title, "Stopped");
        show.finish(3.2, &second, End::default());
        assert_eq!(show.view(3.3).0.mode, Mode::Done);
    }

    #[test]
    fn a_spoken_task_gives_the_place_back_to_the_voice_panel() {
        let (mut show, stop) = working();
        show.spoken = true;
        show.aim(1.0, &PLACE);
        show.finish(3.0, &stop, End::told("Done.", true));
        assert!(show.view(3.1).0.mode == Mode::Work);
        assert_eq!(show.view(4.0).0.mode, Mode::Rest);
    }

    #[test]
    fn another_screen_starts_a_new_way_out() {
        let (mut show, _stop) = working();
        show.home = Some((1, [500.0, 46.0]));
        show.aim(1.0, &PLACE);
        assert_eq!(show.home(), [500.0, 46.0]);
        show.aim(3.0, &Place { display: 2, room: [1920.0, 1080.0], ..PLACE });
        assert_eq!(show.home(), [960.0, if cfg!(target_os = "windows") { 1020.0 } else { 48.0 }]);
        let tip = show.pointer.picture(3.0, show.home()).tip.unwrap();
        assert_eq!(tip.at, show.home());
    }

    #[test]
    fn the_last_words_are_cut_at_the_first_sentence_in_any_language() {
        let end = End::told("已发送给奥马尔。附上了发票。", true);
        assert_eq!((end.title.as_str(), end.sub.as_str()), ("已发送给奥马尔。", "附上了发票。"));
        assert_eq!(End::told("Version 7.1 is open", true).title, "Version 7.1 is open");
        assert_eq!(End::told("", true), End { good: true, ..End::default() });
    }
}
