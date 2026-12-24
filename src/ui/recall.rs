use rune::{El, Tx};

use super::settings::rows::line;
use super::theme::{Kind, Pal, button};
use super::{App, Sheet};
use crate::device::human_bytes;
use crate::meaning;
use crate::models::parts::Setup;

const TITLE: &str = "Search by meaning";

impl App {
    pub(super) fn watch_recall(&mut self, tx: &mut Tx) -> bool {
        let getting = matches!(meaning::shared().now(), Setup::Getting(_));
        if getting {
            tx.wake_after(std::time::Duration::from_millis(250));
        }
        let typed = match self.sheet {
            Some(Sheet::Palette) => &self.palette.text,
            Some(Sheet::History) => &self.history_search.text,
            _ => "",
        };
        if !self.frozen {
            self.recall.want(typed, &self.state, &self.wake());
        }
        self.recall.changed() || getting
    }

    pub(super) fn learn_chats(&self) {
        if !self.frozen {
            meaning::shared().learn(&self.state);
        }
    }

    fn get_meaning(&mut self, tx: &mut Tx) {
        meaning::shared().get(self.state.clone(), self.wake());
        self.tap(tx);
        tx.request_poll();
    }
}

pub fn setting(app: &App, pal: &Pal) -> El {
    let (now, size) = match app.frozen {
        true => (Setup::Missing, human_bytes(meaning::SIZE)),
        false => (meaning::shared().now(), human_bytes(meaning::SIZE)),
    };
    let (hint, control) = match now {
        Setup::Ready => (
            "Finds the right chats, file parts and memories even when the words differ".to_string(),
            button(pal, "meaning-remove", "Remove", Kind::Danger).on_press(|app: &mut App, tx: &mut Tx| {
                meaning::shared().remove();
                app.say(format!("Freed {}", human_bytes(meaning::SIZE)), tx);
            }),
        ),
        Setup::Getting(part) => (
            format!("{}% of {size}", (part * 100.0) as u32),
            button(pal, "meaning-stop", "Cancel", Kind::Secondary).on_press(|_: &mut App| meaning::shared().files.stop()),
        ),
        other => (
            match other {
                Setup::Failed(problem) => problem,
                _ => format!("Finds chats, file parts and memories even when the words differ, in many languages. {size} once"),
            },
            button(pal, "meaning-get", "Download", Kind::Secondary)
                .on_press(|app: &mut App, tx: &mut Tx| app.get_meaning(tx)),
        ),
    };
    line(pal, TITLE, hint, control)
}

pub fn offer(app: &App, pal: &Pal) -> Option<El> {
    let now = if app.frozen { Setup::Missing } else { meaning::shared().now() };
    (now != Setup::Ready).then(|| setting(app, pal).key("meaning-offer").radius(14.0).fill(pal.card))
}
