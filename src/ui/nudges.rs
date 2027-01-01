use std::time::{Duration, Instant};

use rune::{El, Tx, col, icon, row};

use super::settings::Page;
use super::theme::{Kind, Pal, button, label};
use super::{App, Sheet, Tab, open_drawer};
use crate::nudges::{self, Facts, Nudge, Reply};
use crate::personal::expiry;

const PAUSE: Duration = Duration::from_secs(3);
const LOOK_AGAIN: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct Reminder {
    open: Option<Nudge>,
    calm: Option<Instant>,
    looked: Option<Instant>,
    dates: Option<(bool, Instant)>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn title(nudge: Nudge) -> &'static str {
    match nudge {
        Nudge::Personalize => "Personalize Orryn",
        Nudge::Sync => "Keep your devices the same",
        Nudge::Backup => "Make a backup",
        Nudge::Device => "Connect your other device",
        Nudge::Voice => "Talk instead of typing",
        Nudge::Cloud => "Add a bigger model",
        Nudge::Service => "Connect a service",
    }
}

fn why(nudge: Nudge) -> &'static str {
    match nudge {
        Nudge::Personalize => {
            "Add your name, the people close to you and your documents. Orryn then knows who it is talking to, and shows your ID or passport as soon as you ask."
        }
        Nudge::Sync => {
            "Your devices are connected, but they do not share anything yet. Choose what stays the same on both, like chats, memories or your documents."
        }
        Nudge::Backup => {
            "If this device is lost, your chats and documents go with it. A backup keeps them in one file that only your password opens."
        }
        Nudge::Device => {
            "Link your phone and your computer on your own network. Orryn can then find files, open apps and finish tasks on the other one."
        }
        Nudge::Voice => {
            "Have a conversation out loud, or say \"Hey Orryn\" from across the room. It needs one download, and your voice stays on this device."
        }
        Nudge::Cloud => {
            "That was a lot for the model on this device. A cloud model can take the heavy tasks. Some are free, and you decide what it may see."
        }
        Nudge::Service => {
            "Orryn cannot reach that account yet. Connect a service, and it can work with your notes, tasks, code and more."
        }
    }
}

pub fn page(nudge: Nudge) -> Page {
    match nudge {
        Nudge::Personalize => Page::Personalize,
        Nudge::Sync | Nudge::Device => Page::Devices,
        Nudge::Backup => Page::Backup,
        Nudge::Voice => Page::Voice,
        Nudge::Cloud => Page::Cloud,
        Nudge::Service => Page::Mcp,
    }
}

impl App {
    fn at_rest(&self) -> bool {
        let voice = &self.voice;
        let talking = voice.open || voice.panel || voice.floating || voice.dictating || voice.call;
        let working = crate::background::working();
        let mine = |session: &String| self.state.read().sessions.iter().any(|chat| chat.id == *session);
        let busy = self.chat.pending() || working.iter().any(mine) || crate::notes::on();
        let reading = self.viewer.is_some() || self.menu.is_some() || self.chat_menu.is_some() || self.editing.is_some();
        let elsewhere = self.tab != Tab::Chat || self.sheet.is_some() || self.compare.open || self.splash.is_some();
        !(talking || busy || reading || elsewhere) && self.composer.text.is_empty() && !self.extras.open
    }

    pub fn watch_nudges(&mut self, tx: &mut Tx) -> bool {
        if self.frozen {
            return false;
        }
        self.watch_dates(tx);
        let closed = self.reminder.open.filter(|_| !matches!(self.sheet, Some(Sheet::Nudge(_))));
        if let Some(nudge) = closed {
            self.answer_nudge(nudge, Reply::Later);
        }
        if !self.at_rest() {
            self.reminder.calm = None;
            return false;
        }
        let since = *self.reminder.calm.get_or_insert_with(Instant::now);
        let left = PAUSE.saturating_sub(since.elapsed());
        if !left.is_zero() {
            tx.wake_after(left);
            return false;
        }
        let cue = nudges::cued();
        let again = self.reminder.looked.is_none_or(|at| at.elapsed() >= LOOK_AGAIN);
        if cue.is_none() && !(self.chat.messages.is_empty() && again) {
            return false;
        }
        nudges::spent();
        self.reminder.looked = Some(Instant::now());
        let due = {
            let state = self.state.read();
            let may = state.settings.reminders && state.nudges.free(now());
            may.then(|| state.nudges.due(&Facts::of(&state, now()), cue, now())).flatten()
        };
        let Some(nudge) = due else {
            return false;
        };
        self.state.write().change_nudges(|nudges| nudges.shown_at = now());
        self.reminder.open = Some(nudge);
        self.drawer = open_drawer(super::DRAWER);
        self.sheet = Some(Sheet::Nudge(nudge));
        tx.blur();
        true
    }

    fn watch_dates(&mut self, tx: &mut Tx) {
        let needed = expiry::needed(&self.state);
        let left = self.reminder.dates.filter(|(known, _)| *known == needed).map(|(_, at)| expiry::EVERY.saturating_sub(at.elapsed()));
        if let Some(left) = left.filter(|left| !left.is_zero()) {
            if needed {
                tx.wake_after(left);
            }
            return;
        }
        self.reminder.dates = Some((needed, Instant::now()));
        expiry::watch(needed);
        if needed {
            let state = self.state.clone();
            std::thread::spawn(move || expiry::tend(&state, chrono::Local::now()));
            tx.wake_after(expiry::EVERY);
        }
    }

    fn answer_nudge(&mut self, nudge: Nudge, reply: Reply) {
        self.reminder.open = None;
        self.state.write().change_nudges(|nudges| nudges.answer(nudge, reply, now()));
    }

    fn reply_nudge(&mut self, nudge: Nudge, reply: Reply, tx: &mut Tx) {
        self.answer_nudge(nudge, reply);
        self.sheet = None;
        self.tap(tx);
        if reply == Reply::SetUp {
            self.open_setting(page(nudge), tx);
        }
    }
}

pub fn view(pal: &Pal, nudge: Nudge) -> El {
    let choice = |key: &'static str, words: &'static str, kind: Kind, reply: Reply| {
        button(pal, key, words, kind)
            .h(44.0)
            .radius(22.0)
            .on_press(move |app: &mut App, tx: &mut Tx| app.reply_nudge(nudge, reply, tx))
    };
    col()
        .w_full()
        .gap(20.0)
        .child(
            row()
                .w_full()
                .gap(16.0)
                .child(
                    row()
                        .size(44.0, 44.0)
                        .radius(14.0)
                        .center()
                        .shrink()
                        .fill(pal.accent.alpha(0.14))
                        .child(icon(page(nudge).glyph(), 21.0).color(pal.accent)),
                )
                .child(label(why(nudge), 14.0, pal.secondary).grow(1.0).min_w(0.0).wrap()),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(choice("nudge-yes", "Set up", Kind::Primary, Reply::SetUp).w_full())
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(choice("nudge-later", "Not now", Kind::Secondary, Reply::Later).grow(1.0).min_w(0.0))
                        .child(choice("nudge-never", "Don't ask again", Kind::Ghost, Reply::Never).grow(1.0).min_w(0.0)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use rune::{App as Window, Env, Runtime};

    use super::super::{sample_app, spec_from};
    use super::*;
    use crate::state::ChatSession;

    const ELSEWHERE: [Nudge; 3] = [Nudge::Device, Nudge::Service, Nudge::Cloud];

    fn started() -> Runtime<App> {
        let mut screen = Window::new(spec_from(sample_app)).headless_runtime((400.0, 800.0), Env::new(true, 1.0));
        screen.update(|app, _| {
            let mut state = app.state.write();
            state.sessions = (0..4).map(|at| ChatSession { id: at.to_string(), updated_at: now(), ..ChatSession::default() }).collect();
            state.change_nudges(|nudges| ELSEWHERE.into_iter().for_each(|one| nudges.answer(one, Reply::Never, 0)));
        });
        screen
    }

    fn rest(screen: &mut Runtime<App>) -> Option<Nudge> {
        screen.update(|app, tx| {
            app.frozen = false;
            app.watch_nudges(tx);
            app.reminder.calm = app.reminder.calm.and(Instant::now().checked_sub(PAUSE));
            app.reminder.looked = None;
            app.watch_nudges(tx);
            app.frozen = true;
        });
        shown(screen)
    }

    fn shown(screen: &mut Runtime<App>) -> Option<Nudge> {
        let mut found = None;
        screen.update(|app, _| found = if let Some(Sheet::Nudge(nudge)) = app.sheet { Some(nudge) } else { None });
        found
    }

    #[test]
    fn it_waits_for_a_calm_moment() {
        let busy: [(&str, fn(&mut App)); 4] = [
            ("typing", |app| app.composer = rune::TextEdit::new("Hello")),
            ("talking", |app| app.voice.open = true),
            ("another page", |app| app.tab = Tab::Settings),
            ("turned off", |app| app.state.write().settings.reminders = false),
        ];
        for (when, make) in busy {
            let mut screen = started();
            screen.update(|app, _| make(app));
            assert_eq!(rest(&mut screen), None, "{when}");
        }
        assert_eq!(rest(&mut started()), Some(Nudge::Personalize));
    }

    #[test]
    fn closing_it_means_not_now() {
        let mut screen = started();
        assert_eq!(rest(&mut screen), Some(Nudge::Personalize));
        screen.update(|app, _| app.sheet = None);
        assert_eq!(rest(&mut screen), None);
        let tomorrow = |app: &mut App| app.state.write().change_nudges(|nudges| nudges.shown_at = 0);
        screen.update(|app, _| tomorrow(app));
        assert_eq!(rest(&mut screen), None, "it waits two weeks");
        screen.update(|app, _| app.state.write().nudges = Default::default());
        screen.update(|app, tx| app.reply_nudge(Nudge::Personalize, Reply::SetUp, tx));
        screen.update(|app, _| assert!(app.setting == Some(Page::Personalize) && app.sheet.is_none()));
    }
}
