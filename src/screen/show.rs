use std::sync::{LazyLock, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::pointer::{Area, Look, Picture, Pointer, Spot};
use super::spot::Share;
use crate::agent::{Answer, Stop};
use crate::files::{self, Saved};
use crate::state::shared_state;
use crate::tools::Approval;

const TITLE: usize = 90;
const SUB: usize = 140;
const MOST: f32 = 0.3;
const STAYS: f64 = 3.0;
const CHOOSING: f64 = 6.0;
const READING: f64 = 0.045;
const AGREED: f64 = 2.5;
const PATIENCE: f64 = 45.0;
const YOURS: &str = if super::PHONE { "Your turn" } else { "You have the mouse" };
const STOPPING: &str = "Stopping…";
const LISTENING: &str = "Listening…";
const WAITING: &str = "Go ahead, Orryn is waiting";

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
pub struct Button {
    pub title: String,
    pub code: i64,
    pub main: bool,
}

impl From<crate::tools::Button> for Button {
    fn from(button: crate::tools::Button) -> Self {
        Self { title: button.title, code: button.answer.code(), main: button.main }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Card {
    pub id: u64,
    pub title: String,
    pub text: String,
    pub note: String,
    pub buttons: Vec<Button>,
    pub beside: Option<Area>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub text: String,
    pub beside: Area,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Hearing {
    pub words: String,
    pub open: bool,
    pub mic: bool,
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
    pub hearing: Option<Hearing>,
    pub mic: bool,
    #[serde(skip)]
    pub avoid: Vec<Area>,
    #[serde(skip)]
    pub aside: bool,
}

impl Shown {
    pub fn working(&self) -> bool {
        matches!(self.mode, Mode::Work | Mode::Yours | Mode::Lost)
    }
}

type Reply = Box<dyn FnOnce(Answer) + Send>;

#[derive(Default)]
struct Show {
    stops: Vec<Stop>,
    shown: Shown,
    doing: String,
    pointer: Pointer,
    home: Option<(i64, Spot)>,
    near: Option<Area>,
    asks_at: Option<Area>,
    reply: Option<Reply>,
    ends: Option<f64>,
    spoken: bool,
    agreed: Option<f64>,
    heard: f64,
    saved: Vec<Saved>,
    small: String,
    mic: bool,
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

    fn begin(&mut self, now: f64, stop: &Stop) {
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
        self.near = Some(place.area);
        self.pointer.aim(now, self.home(), place.area)
    }

    fn avoid(&self) -> Vec<Area> {
        let [wide, high] = self.shown.room;
        let small = |area: &Area| area[2] * area[3] < wide * high * MOST;
        let near = self.near.filter(|_| self.pointer.rests().is_some()).filter(small);
        let asks = self.asks_at.filter(|_| self.shown.card.is_some());
        [self.pointer.body(), near, asks].into_iter().flatten().collect()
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

    fn ask(&mut self, stop: &Stop, approval: &Approval, reply: Reply) {
        if !self.stops.iter().any(|known| known.same(stop)) {
            return;
        }
        self.yours(false);
        self.shown.mode = Mode::Work;
        self.shown.title = if approval.choices.is_empty() { "Waiting for your OK" } else { "Waiting for your answer" }.into();
        self.shown.sub.clear();
        self.pointer.look = Look::Full;
        let mut lines = approval.text.lines().map(|line| cut(line, SUB)).filter(|line| !line.is_empty());
        let step = if approval.title == super::rules::STEP { lines.next() } else { None };
        self.shown.card = Some(Card {
            id: approval.id,
            title: step.map_or_else(|| approval.title.to_string(), |step| format!("{step}?")),
            text: lines.collect::<Vec<_>>().join("\n"),
            note: approval.note.clone().unwrap_or_default(),
            buttons: approval.buttons("Not now").into_iter().map(Button::from).collect(),
            beside: self.pointer.holding(),
        });
        self.reply = Some(reply);
    }

    fn told(&mut self, stop: &Stop, words: &str) {
        self.shown.hearing = None;
        if self.stops.iter().any(|known| known.same(stop)) {
            self.say(&format!("“{}”", words.trim()));
            self.agreed = Some(now());
        }
    }

    fn hears(&self, now: f64) -> bool {
        self.shown.hearing.is_some() && now - self.heard < PATIENCE
    }

    fn talk(&mut self, now: f64, open: bool) {
        self.heard = now;
        self.shown.hearing = (open && self.shown.mode != Mode::Rest).then(|| Hearing { open, ..Hearing::default() });
    }

    fn hear(&mut self, now: f64, words: Option<&str>) {
        self.heard = now;
        let open = self.shown.hearing.as_ref().is_some_and(|hearing| hearing.open);
        self.shown.hearing = match words {
            Some(words) if open || self.on() => Some(Hearing { words: words.trim().to_string(), open, mic: true }),
            _ => open.then(|| Hearing { open, ..Hearing::default() }),
        };
    }

    fn agrees(&self, now: f64) -> bool {
        self.agreed.is_some_and(|at| now - at < AGREED)
    }

    fn answered(&mut self, now: f64, id: u64) {
        if self.shown.card.take_if(|card| card.id == id).is_some() {
            self.reply = None;
            self.asks_at = None;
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

    fn finish(&mut self, now: f64, stop: &Stop, end: End) {
        let before = self.stops.len();
        self.stops.retain(|known| !known.same(stop));
        if self.stops.len() == before || self.on() {
            return;
        }
        self.pointer.look = if end.good { Look::Done } else { Look::Full };
        let long = self.pointer.home(now, self.home());
        self.shown.card = None;
        self.shown.note = None;
        self.reply = None;
        self.asks_at = None;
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
        let (title, sub) = files::told(outcomes);
        self.tell(now, &title, &sub);
    }

    fn view(&mut self, now: f64) -> (Shown, Option<Duration>) {
        let hears = self.hears(now);
        let holds = hears && self.shown.hearing.as_ref().is_some_and(|hearing| hearing.open);
        if !hears && self.shown.hearing.as_ref().is_some_and(|hearing| !hearing.open) {
            self.shown.hearing = None;
        }
        if !holds && self.ends.take_if(|ends| *ends <= now).is_some() {
            self.shown.mode = Mode::Rest;
            self.shown.hearing = None;
        }
        self.shown.away = self.pointer.away(now);
        self.shown.avoid = self.avoid();
        let waits = hears.then_some(self.heard + PATIENCE - now);
        let left = [self.ends.filter(|_| !holds).map(|ends| ends - now), waits, self.pointer.returns(now)];
        let next = left.into_iter().flatten().reduce(f64::min);
        let shown = if self.shown.mode == Mode::Rest && !self.small.is_empty() && !self.spoken {
            Shown { mode: Mode::Small, title: self.small.clone(), ..Shown::default() }
        } else {
            let mut shown = Shown { mic: self.mic, ..self.shown.clone() };
            if let Some(hearing) = shown.hearing.as_ref().filter(|_| hears && shown.working() && shown.card.is_none()) {
                shown.title = if hearing.mic { LISTENING } else { WAITING }.into();
                shown.sub.clear();
                if !hearing.open {
                    shown.sub.clone_from(&hearing.words);
                }
            }
            shown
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

pub struct Turn(Stop);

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

pub fn begin(stop: &Stop) -> Turn {
    change(|show| show.begin(now(), stop));
    Turn(stop.clone())
}

pub fn finish(stop: &Stop, end: End) {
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
            show.near = Some(place.area);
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

pub fn aside(on: bool) -> bool {
    change(|show| {
        show.shown.aside = on;
        show.spoken || show.shown.mode != Mode::Rest
    })
}

pub fn hidden() -> bool {
    SHOW.lock().shown.aside
}

pub fn told(stop: &Stop, words: &str) {
    change(|show| show.told(stop, words));
}

pub fn talk(open: bool) {
    change(|show| show.talk(now(), open));
}

pub fn hear(words: Option<&str>) {
    change(|show| show.hear(now(), words));
}

pub fn can_hear(on: bool) {
    if SHOW.lock().mic != on {
        change(|show| show.mic = on);
    }
}

pub fn waits() {
    change(|show| show.heard = now());
}

pub fn hears() -> bool {
    SHOW.lock().hears(now())
}

pub fn works(stop: &Stop) -> bool {
    SHOW.lock().stops.iter().any(|known| known.same(stop))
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

pub fn ask(stop: &Stop, approval: &Approval, reply: impl FnOnce(Answer) + Send + 'static) {
    change(|show| show.ask(stop, approval, Box::new(reply)));
}

pub fn answered(id: u64) {
    change(|show| show.answered(now(), id));
}

pub fn answer(id: u64, code: i64) {
    if let Some(reply) = change(|show| show.answer(now(), id)) {
        reply(Answer::from_code(code));
    }
}

pub fn stop() {
    change(|show| {
        for stop in &show.stops {
            stop.end();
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
    if !saved.is_empty() {
        let outcomes = files::undo(&saved);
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

pub fn asks_at(area: Area) {
    let known = std::mem::replace(&mut SHOW.lock().asks_at, Some(area));
    if known != Some(area) {
        change(|_| {});
    }
}

pub fn avoid() -> Vec<Area> {
    SHOW.lock().avoid()
}

pub fn place() -> Option<Share> {
    shared_state().read().settings.place
}

pub fn keep_place(place: Option<Share>) {
    let state = shared_state();
    let mut state = state.write();
    if state.settings.place != place {
        state.settings.place = place;
        state.save_settings();
    }
}

pub fn still() -> bool {
    SHOW.lock().pointer.still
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
        Approval { id, title: "Press “Send”?", text: "In Mail".into(), note: None, accept: "Send", always: None, rest: true, choices: Vec::new(), steps: Vec::new() }
    }

    fn working() -> (Show, Stop) {
        let (mut show, stop) = (Show::default(), Stop::default());
        show.begin(0.5, &stop);
        show.say("Pressing “Send” in Mail");
        (show, stop)
    }

    #[test]
    fn it_waits_while_the_user_speaks_and_shows_what_was_said() {
        let (mut show, stop) = working();
        show.hear(1.0, Some("send it to"));
        assert!(show.hears(2.0));
        let (shown, next) = show.view(2.0);
        assert_eq!((shown.title.as_str(), shown.sub.as_str()), (LISTENING, "send it to"));
        assert!(next.is_some());
        show.told(&stop, "Send it to Omar");
        assert!(!show.hears(3.0) && show.agrees(now()));
        assert_eq!(show.view(3.0).0.title, "“Send it to Omar”");
    }

    #[test]
    fn it_goes_on_when_nobody_says_anything_after_all() {
        let (mut show, _stop) = working();
        show.hear(1.0, Some(""));
        assert!(!show.hears(1.0 + PATIENCE));
        assert_eq!(show.view(1.0 + PATIENCE).0.title, "Pressing “Send” in Mail");
        assert_eq!(show.shown.hearing, None);
    }

    #[test]
    fn a_row_that_is_open_for_typing_stays_until_it_is_closed() {
        let (mut show, stop) = working();
        show.talk(1.0, true);
        assert_eq!(show.view(2.0).0.title, WAITING);
        show.hear(2.0, Some("to Omar"));
        show.hear(3.0, None);
        let hearing = show.view(4.0).0.hearing.unwrap();
        assert!(hearing.open && !hearing.mic && hearing.words.is_empty());
        show.finish(5.0, &stop, End::told("Sent.", true));
        assert_eq!(show.view(20.0).0.mode, Mode::Done, "the row does not vanish under the user's hands");
        show.talk(21.0, false);
        assert_eq!(show.view(60.0).0.mode, Mode::Rest);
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
        let said = std::sync::Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        show.ask(&stop, &asking(7), Box::new(move |answer| heard.lock().push(answer)));
        let card = show.view(1.2).0.card.unwrap();
        let buttons: Vec<(&str, i64)> = card.buttons.iter().map(|one| (one.title.as_str(), one.code)).collect();
        assert_eq!((card.id, card.beside), (7, Some(PLACE.area)));
        assert_eq!(buttons, [("Send", 1), ("Not now", 0)]);
        assert!(show.answer(1.2, 6).is_none());
        assert!(!show.agrees(1.2));
        show.answer(1.2, 7).unwrap()(Answer::Yes);
        assert!(show.answer(1.2, 7).is_none());
        assert!(show.agrees(1.5) && !show.agrees(9.0));
        assert_eq!(*said.lock(), [Answer::Yes]);
        assert!(show.view(1.3).0.card.is_none());
        show.ask(&stop, &Approval::question(9, "Which one?", &["Red".into(), "Blue".into()]), Box::new(|_| {}));
        let card = show.view(1.4).0.card.unwrap();
        let codes: Vec<Answer> = card.buttons.iter().map(|one| Answer::from_code(one.code)).collect();
        assert_eq!(codes, [Answer::Pick(0), Answer::Pick(1), Answer::Yes]);
        show.answered(1.4, 9);
        show.ask(&Stop::default(), &asking(8), Box::new(|_| {}));
        assert!(show.view(1.4).0.card.is_none());
    }

    #[test]
    fn it_names_what_the_bar_must_not_cover() {
        let (mut show, stop) = working();
        assert!(show.view(0.9).0.avoid.is_empty());
        show.aim(1.0, &PLACE);
        let avoid = show.view(1.1).0.avoid;
        assert_eq!(avoid.len(), 2);
        assert_eq!(avoid[1], PLACE.area);
        show.pointer.press(2.0);
        assert_eq!(show.view(4.0).0.avoid.len(), 2);
        show.ask(&stop, &asking(3), Box::new(|_| {}));
        show.asks_at = Some([500.0, 500.0, 300.0, 200.0]);
        assert_eq!(show.view(4.1).0.avoid.len(), 3);
        show.answered(4.2, 3);
        show.aim(5.0, &Place { area: [0.0, 0.0, 1440.0, 800.0], ..PLACE });
        assert_eq!(show.view(5.1).0.avoid.len(), 1);
        show.finish(6.0, &stop, End::told("Done.", true));
        assert!(show.view(6.1).0.avoid.is_empty());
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
        Saved { path: path.into(), written: "mark".into(), before: None, from: None }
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
        show.begin(41.0, &Stop::default());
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
        let stop = Stop::default();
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
        let second = Stop::default();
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
