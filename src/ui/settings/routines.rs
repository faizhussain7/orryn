use chrono::{DateTime, Local, TimeZone};
use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::{Kit, Switch, TextArea};

use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, pill};
use super::super::{App, MOBILE, icons};
use super::rows::{card, group, named, switch};
use crate::personal::dates;
use crate::routines::{DAYS, EVERY_DAY, Routine, Start, Watch, clock, keep, minutes, put, span};

const GAPS: [u32; 6] = [15, 30, 60, 120, 240, 480];
const EVENING: u16 = 21 * 60;

#[derive(Clone, Copy, Default, PartialEq)]
enum Sort {
    #[default]
    Name,
    Time,
    Date,
    Again,
    Change,
    Work,
}

const SORTS: [(Sort, &str); 6] = [
    (Sort::Name, "When I say its name"),
    (Sort::Time, "At a time"),
    (Sort::Date, "On a date"),
    (Sort::Again, "Again and again"),
    (Sort::Change, "When something changes"),
    (Sort::Work, "After Orryn changes files"),
];

struct Idea {
    name: &'static str,
    ask: &'static str,
    note: &'static str,
    sort: Sort,
}

const IDEAS: [Idea; 7] = [
    Idea { name: "Good morning", ask: "What is on my calendar today, and how much battery do I have?", note: "", sort: Sort::Name },
    Idea { name: "Good night", ask: "What is the first thing on my calendar tomorrow? Then wish me good night.", note: "", sort: Sort::Name },
    Idea { name: "Leaving home", ask: "What is my next event, and where is it?", note: "", sort: Sort::Name },
    Idea { name: "Evening review", ask: "Ask me what went well today, then help me pick one thing for tomorrow.", note: "", sort: Sort::Time },
    Idea { name: "Stand up and stretch", ask: "", note: "A short reminder every 2 hours", sort: Sort::Again },
    Idea { name: "Something new", ask: "", note: "Hear about it when a page, a file or a folder changes", sort: Sort::Change },
    Idea {
        name: "Check the work",
        ask: "Read the changed files again and correct any mistake. If they are code, run the project's tests and fix what fails.",
        note: "",
        sort: Sort::Work,
    },
];

pub struct Draft {
    id: String,
    sort: Sort,
    name: TextEdit,
    ask: TextEdit,
    time: TextEdit,
    date: TextEdit,
    watched: TextEdit,
    served: Option<Watch>,
    place: TextEdit,
    gap: u32,
    days: u8,
    device: Option<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Self::new(&Routine::default())
    }
}

impl Draft {
    pub fn sample() -> Self {
        Self::idea(&IDEAS[3])
    }

    pub fn new(routine: &Routine) -> Self {
        let mut draft = Self {
            id: routine.id.clone(),
            sort: Sort::Name,
            name: TextEdit::new(routine.name.clone()),
            ask: TextEdit::new(routine.ask.clone()),
            time: TextEdit::new(routine.at.map(clock).unwrap_or_default()),
            date: TextEdit::default(),
            watched: TextEdit::default(),
            served: None,
            place: TextEdit::default(),
            gap: 120,
            days: if routine.days == 0 { EVERY_DAY } else { routine.days },
            device: routine.device.clone(),
        };
        draft.sort = match &routine.start {
            Start::Time if routine.at.is_none() => Sort::Name,
            Start::Time => Sort::Time,
            Start::Once(at) => {
                if let Some(at) = Local.timestamp_opt(*at, 0).single() {
                    draft.date = TextEdit::new(dates::shown(at.date_naive()));
                    draft.time = TextEdit::new(at.format("%H:%M").to_string());
                }
                Sort::Date
            }
            Start::Every(gap) => {
                draft.gap = *gap;
                Sort::Again
            }
            Start::Change(watch @ Watch::Service { .. }) => {
                draft.served = Some(watch.clone());
                Sort::Change
            }
            Start::Change(watch) => {
                let command = matches!(watch, Watch::Command(_));
                draft.watched = TextEdit::new(format!("{}{}", if command { "$ " } else { "" }, watch.of()));
                Sort::Change
            }
            Start::Work(place) => {
                draft.place = TextEdit::new(place.clone());
                Sort::Work
            }
        };
        draft
    }

    fn idea(idea: &Idea) -> Self {
        let mut draft = Self::new(&Routine { name: idea.name.into(), ask: idea.ask.into(), ..Routine::default() });
        draft.sort = idea.sort;
        if idea.sort == Sort::Time {
            draft.time = TextEdit::new(clock(EVENING));
        }
        draft
    }

    fn time(&self) -> Result<u16, &'static str> {
        minutes(&self.time.text).ok_or("Write the time like 7:30 or 9 pm")
    }

    fn start(&self, now: DateTime<Local>) -> Result<Start, String> {
        Ok(match self.sort {
            Sort::Name | Sort::Time => Start::Time,
            Sort::Date => {
                let day = dates::coming(&self.date.text, now.date_naive()).ok_or("Write the date like 31 March")?;
                let at = crate::routines::local(day, self.time()?).ok_or("Write the date like 31 March")?;
                if at <= now {
                    return Err("That time is over already".into());
                }
                Start::Once(at.timestamp())
            }
            Sort::Again => Start::Every(self.gap),
            Sort::Change => Start::Change(match &self.served {
                Some(served) => served.clone(),
                None => Watch::read(&self.watched.text).ok_or("Write what to look at")?,
            }),
            Sort::Work => Start::Work(self.place.text.trim().trim_end_matches('/').to_string()),
        })
    }

    fn routine(&self, now: DateTime<Local>) -> Result<Routine, String> {
        let (name, ask) = (self.name.text.trim(), self.ask.text.trim());
        if name.is_empty() {
            return Err("Give it a name".into());
        }
        if ask.is_empty() && matches!(self.sort, Sort::Name | Sort::Work) {
            return Err("Write what Orryn does".into());
        }
        if self.days == 0 && matches!(self.sort, Sort::Time | Sort::Again) {
            return Err("Pick at least one day".into());
        }
        let mut made = Routine::new(name, ask, self.start(now)?.settled()?);
        if !self.id.is_empty() {
            made.id = self.id.clone();
        }
        made.at = if self.sort == Sort::Time { Some(self.time()?) } else { None };
        made.days = self.days;
        made.device = self.device.clone().filter(|_| self.sort != Sort::Work && !ask.is_empty());
        Ok(made)
    }
}

fn edit(app: &mut App) -> &mut Draft {
    app.draft.get_or_insert_with(Draft::default)
}

fn save(app: &mut App, tx: &mut Tx) {
    let Some(made) = app.draft.as_ref().map(|draft| draft.routine(Local::now())) else {
        return;
    };
    match made {
        Ok(made) => {
            app.draft = None;
            tx.blur();
            change(app, tx, |all| put(all, made));
        }
        Err(problem) => app.say(problem, tx),
    }
}

fn change(app: &mut App, tx: &mut Tx, act: impl FnOnce(&mut Vec<Routine>)) {
    {
        let mut state = app.state.write();
        act(&mut state.settings.routines);
        state.save_settings();
    }
    keep::hurry();
    app.tap(tx);
    tx.request_poll();
}

fn flip(app: &mut App, routine: &Routine, tx: &mut Tx) {
    let on = !routine.on;
    if on && matches!(routine.start, Start::Once(at) if at <= Local::now().timestamp()) {
        app.draft = Some(Draft::new(routine));
        return app.say("That date is over. Pick a new one", tx);
    }
    let one = Routine { on, ..routine.clone() };
    change(app, tx, |all| {
        if on {
            put(all, one);
        } else if let Some(known) = all.iter_mut().find(|known| known.id == one.id) {
            *known = one;
        }
    });
}

fn run(app: &mut App, routine: &Routine, tx: &mut Tx) {
    if routine.device.is_none() {
        app.new_chat(tx);
        app.send(routine.ask.clone(), tx);
        return;
    }
    let wake = app.wake();
    keep::run_now(routine, &app.state, &wake);
    app.say("Sent to your other device", tx);
}

fn picks(pills: impl IntoIterator<Item = El>) -> El {
    row().w_full().gap(6.0).flex_wrap().children(pills)
}

fn words(pal: &Pal, kit: &Kit, key: &'static str, title: &'static str, edit: &TextEdit, hint: &'static str, at: fn(&mut Draft) -> &mut TextEdit) -> El {
    let input = entry(edit, hint).label(title).on_edit(move |app: &mut App| at(self::edit(app))).on_submit(|app: &mut App, tx| save(app, tx));
    named(pal, title, field(pal, edit, input.build(kit).key(key)).w_full())
}

fn days(pal: &Pal, draft: &Draft) -> El {
    picks(DAYS.into_iter().enumerate().map(|(at, day)| {
        pill(pal, format!("day-{day}"), &day[..1], draft.days & (1 << at) != 0).size(38.0, 38.0).px(0.0).center().label(day).on_press(
            move |app: &mut App, tx: &mut Tx| {
                edit(app).days ^= 1 << at;
                app.tap(tx);
            },
        )
    }))
}

fn gaps(pal: &Pal, draft: &Draft) -> El {
    let own = (!GAPS.contains(&draft.gap)).then_some(draft.gap);
    picks(GAPS.into_iter().chain(own).map(|gap| {
        pill(pal, format!("gap-{gap}"), span(gap), draft.gap == gap).on_press(move |app: &mut App, tx: &mut Tx| {
            edit(app).gap = gap;
            app.tap(tx);
        })
    }))
}

fn places(pal: &Pal, draft: &Draft, devices: &[(String, String)]) -> El {
    let here = (None, if MOBILE { "This phone" } else { "This computer" }.to_string());
    let all = std::iter::once(here).chain(devices.iter().map(|(id, name)| (Some(id.clone()), name.clone())));
    picks(all.map(|(id, name)| {
        pill(pal, format!("on-{}", id.as_deref().unwrap_or("here")), name, draft.device == id).on_press(move |app: &mut App, tx: &mut Tx| {
            edit(app).device.clone_from(&id);
            app.tap(tx);
        })
    }))
}

fn served_by(pal: &Pal, watch: &Watch) -> El {
    let line = row()
        .w_full()
        .min_h(48.0)
        .pl(16.0)
        .pr(8.0)
        .gap(10.0)
        .radius(16.0)
        .center_y()
        .fill(pal.raised.alpha(0.6))
        .child(icon(&icons::PLUG, 17.0).color(pal.accent).shrink())
        .child(label(watch.name(), 14.0, pal.text).grow(1.0).min_w(0.0).truncate())
        .child(
            icon_button(pal, "routine-unserve", &icons::CLOSE, "Look at something else")
                .on_press(|app: &mut App| edit(app).served = None),
        );
    named(pal, "What to look at", line)
}

fn form(pal: &Pal, kit: &Kit, draft: &Draft, devices: &[(String, String)]) -> El {
    let time = || words(pal, kit, "routine-time", "Time", &draft.time, "7:30", |draft| &mut draft.time);
    let mut body = col()
        .key("routine-form")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .child(words(pal, kit, "routine-name", "Name", &draft.name, "Good morning", |draft| &mut draft.name))
        .child(named(
            pal,
            "When",
            picks(SORTS.into_iter().map(|(sort, title)| {
                pill(pal, format!("when-{title}"), title, draft.sort == sort).on_press(move |app: &mut App, tx: &mut Tx| {
                    edit(app).sort = sort;
                    app.tap(tx);
                })
            })),
        ));
    body = match draft.sort {
        Sort::Name => body,
        Sort::Time => body.child(time()).child(days(pal, draft)),
        Sort::Date => body.child(words(pal, kit, "routine-date", "Date", &draft.date, "31 March", |draft| &mut draft.date)).child(time()),
        Sort::Again => body.child(named(pal, "Every", gaps(pal, draft))).child(days(pal, draft)),
        Sort::Change if let Some(served) = &draft.served => body.child(served_by(pal, served)),
        Sort::Change => body.child(words(
            pal,
            kit,
            "routine-watched",
            "What to look at. A link, a file, a folder, or $ and a command",
            &draft.watched,
            "example.com/jobs",
            |draft| &mut draft.watched,
        )),
        Sort::Work => body.child(words(
            pal,
            kit,
            "routine-place",
            "Only for files in this folder or with this ending. Empty means all",
            &draft.place,
            "Documents/shop or *.rs",
            |draft| &mut draft.place,
        )),
    };
    let needed = matches!(draft.sort, Sort::Name | Sort::Work);
    body = body.child(named(
        pal,
        if needed { "What Orryn does" } else { "What Orryn does. Leave it empty to only get a notification" },
        field(
            pal,
            &draft.ask,
            TextArea::new(&draft.ask)
                .placeholder("What is on my calendar today?")
                .on_edit(|app: &mut App| &mut edit(app).ask)
                .build(kit)
                .key("routine-ask"),
        )
        .w_full()
        .px(16.0)
        .min_h(84.0),
    ));
    if !devices.is_empty() && draft.sort != Sort::Work && !draft.ask.text.trim().is_empty() {
        body = body.child(named(pal, "Where it runs", places(pal, draft, devices)));
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .child(button(pal, "routine-save", "Save", Kind::Primary).on_press(save))
            .child(button(pal, "routine-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.draft = None;
                tx.blur();
            })),
    )
}

fn one(pal: &Pal, kit: &Kit, routine: &Routine, device: Option<&str>) -> El {
    let id = &routine.id;
    let (ran, edited, dropped, flipped) = (routine.clone(), routine.clone(), id.clone(), routine.clone());
    let when = device.map_or_else(|| routine.when(), |device| format!("{}, on {device}", routine.when()));
    let mut about = col()
        .key(format!("routine-edit-{id}"))
        .role("button")
        .label(format!("Edit {}", routine.name))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .on_press(move |app: &mut App| app.draft = Some(Draft::new(&edited)))
        .child(label(routine.name.clone(), 14.0, if routine.on { pal.text } else { pal.muted }).truncate());
    if !routine.ask.is_empty() {
        about = about.child(label(routine.ask.clone(), 12.5, pal.muted).w_full().truncate());
    }
    about = about.child(label(when, 12.5, pal.accent).w_full().truncate());
    if let Some(problem) = keep::trouble(id).filter(|_| routine.on) {
        about = about.child(label(problem, 12.5, pal.danger).w_full().wrap().max_lines(2));
    }
    let mut line = row().key(format!("routine-{id}")).w_full().min_h(64.0).pl(16.0).pr(12.0).py(10.0).gap(8.0).center_y().child(about);
    if !routine.ask.is_empty() {
        line = line.child(
            icon_button(pal, format!("routine-run-{id}"), &icons::PLAY, "Run now").on_press(move |app: &mut App, tx: &mut Tx| run(app, &ran, tx)),
        );
    }
    line.child(icon_button(pal, format!("routine-drop-{id}"), &icons::TRASH, "Delete routine").on_press(move |app: &mut App, tx: &mut Tx| {
        change(app, tx, |all| all.retain(|one| one.id != dropped));
    }))
    .child(
        Switch::new(routine.on)
            .label(routine.name.clone())
            .hide_label()
            .on_toggle_tx(move |app: &mut App, tx: &mut Tx| flip(app, &flipped, tx))
            .build(kit)
            .key(format!("routine-on-{id}")),
    )
}

fn closed(pal: &Pal, kit: &Kit, on: bool) -> El {
    let note = if MOBILE {
        "Links, files and commands are then looked at about every 15 minutes. Android may start a routine a little late to save battery."
    } else {
        "Orryn opens for a moment without a window, does what is due and closes again. Links, files and commands are then looked at about every 15 minutes."
    };
    group(
        pal,
        "",
        note,
        [switch(pal, kit, "Run routines when Orryn is closed", "", on, |settings| settings.run_closed = !settings.run_closed)],
    )
}

fn ideas(pal: &Pal, routines: &[Routine]) -> Option<El> {
    let left: Vec<&'static Idea> = IDEAS.iter().filter(|idea| !routines.iter().any(|routine| routine.name == idea.name)).collect();
    if left.is_empty() {
        return None;
    }
    let rows = left.into_iter().map(|idea| {
        row()
            .key(format!("routine-idea-{}", idea.name))
            .role("button")
            .label(format!("Add {}", idea.name))
            .focusable(true)
            .w_full()
            .min_h(56.0)
            .px(16.0)
            .py(10.0)
            .gap(12.0)
            .center_y()
            .hover(pal.raised.alpha(0.5))
            .press_fill(pal.raised)
            .on_press(move |app: &mut App| app.draft = Some(Draft::idea(idea)))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(label(idea.name, 14.0, pal.text))
                    .child(label(if idea.note.is_empty() { idea.ask } else { idea.note }, 12.5, pal.muted).w_full().wrap()),
            )
            .child(icon(&icons::PLUS, 16.0).color(pal.muted).shrink())
    });
    Some(group(pal, "Ideas", "", rows))
}

pub fn page(app: &App, pal: &Pal, kit: &Kit) -> Vec<El> {
    let (routines, on, devices) = {
        let state = app.state.read();
        let devices: Vec<(String, String)> = state.computers().map(|one| (one.id.clone(), one.name.clone())).collect();
        (state.settings.routines.clone(), state.settings.run_closed, devices)
    };
    let mut parts = vec![
        label(
            "Tell Orryn what to do and when: at a time, on a date, again and again, or when something changes. Or give it a short name and say the name.",
            14.0,
            pal.secondary,
        )
        .w_full()
        .wrap(),
    ];
    match &app.draft {
        Some(draft) => parts.push(card(pal, [form(pal, kit, draft, &devices)])),
        None => parts.push(button(pal, "routine-new", "New routine", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| {
            app.draft = Some(Draft::default());
            tx.focus("routine-name", false);
        })),
    }
    if !routines.is_empty() {
        let device = |routine: &Routine| devices.iter().find(|(id, _)| Some(id) == routine.device.as_ref()).map(|(_, name)| name.as_str());
        parts.push(group(pal, "Yours", "", routines.iter().map(|routine| one(pal, kit, routine, device(routine)))));
    }
    if routines.iter().any(Routine::timed) {
        parts.push(closed(pal, kit, on));
    }
    if app.draft.is_none() {
        parts.extend(ideas(pal, &routines));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 30, 15, 0, 0).unwrap()
    }

    #[test]
    fn every_kind_of_routine_opens_in_the_form_and_saves_the_same() {
        let later = Local.with_ymd_and_hms(2027, 1, 31, 9, 30, 0).unwrap().timestamp();
        let starts = [
            Start::Once(later),
            Start::Every(45),
            Start::Change(Watch::Page("https://example.com/jobs".into())),
            Start::Change(Watch::Command("git status".into())),
            Start::Work("*.rs".into()),
        ];
        for start in starts {
            let one = Routine::new("One", "Do it", start);
            assert_eq!(Draft::new(&one).routine(now()), Ok(one));
        }
        for at in [None, Some(450)] {
            let one = Routine { at, days: 0b001_1111, device: Some("mac".into()), ..Routine::new("One", "Do it", Start::Time) };
            assert_eq!(Draft::new(&one).routine(now()), Ok(one));
        }
    }

    #[test]
    fn what_is_missing_is_told() {
        let told = |sort, change: fn(&mut Draft)| {
            let mut draft = Draft::idea(&Idea { name: "One", ask: "", note: "", sort });
            draft.time = TextEdit::new("14:00");
            change(&mut draft);
            draft.routine(now()).map(|made| made.when()).unwrap_or_else(|problem| problem)
        };
        assert_eq!(told(Sort::Name, |_| {}), "Write what Orryn does");
        assert_eq!(told(Sort::Change, |_| {}), "Write what to look at");
        assert_eq!(told(Sort::Date, |_| {}), "Write the date like 31 March");
        assert_eq!(told(Sort::Date, |draft| draft.date = TextEdit::new("30 December")), "That time is over already");
        assert_eq!(told(Sort::Time, |draft| draft.time = TextEdit::new("soon")), "Write the time like 7:30 or 9 pm");
        assert_eq!(told(Sort::Again, |draft| draft.days = 0), "Pick at least one day");
        assert_eq!(told(Sort::Again, |_| {}), "Every 2 hours");
    }
}
