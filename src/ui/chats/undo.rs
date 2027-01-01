use std::time::{Duration, Instant};

use rune::{El, Tx};

use super::super::App;
use super::super::theme::{Kind, Pal, button};
use crate::state::ChatSession;

const STAYS: Duration = Duration::from_secs(8);

pub struct Gone {
    chat: ChatSession,
    open: bool,
    until: Instant,
}

pub fn delete_chat(app: &mut App, id: &str, tx: &mut Tx) {
    app.forget_gone();
    app.chat.persist(&app.state);
    let taken = app.state.write().take_session(id);
    let Some(chat) = taken else {
        return app.say("This chat is not here any more", tx);
    };
    let open = app.chat.session_id == id;
    if open {
        app.chat.leave();
    }
    app.say("Chat deleted", tx);
    let until = Instant::now() + STAYS;
    if let Some((_, shown)) = &mut app.toast {
        *shown = until;
    }
    app.gone = Some(Gone { chat, open, until });
    tx.wake_after(STAYS);
    app.learn_chats();
}

pub fn button_back(app: &App, pal: &Pal) -> Option<El> {
    app.gone.as_ref()?;
    Some(button(pal, "chat-back", "Undo", Kind::Ghost).h(34.0).shrink().on_press(|app: &mut App, tx: &mut Tx| app.bring_back(tx)))
}

impl App {
    fn forget_gone(&mut self) {
        if let Some(gone) = self.gone.take() {
            self.state.read().clear_bench(&gone.chat.id);
        }
    }

    pub(in crate::ui) fn bring_back(&mut self, tx: &mut Tx) {
        let Some(gone) = self.gone.take() else {
            return;
        };
        let id = gone.chat.id.clone();
        self.state.write().return_session(gone.chat);
        self.toast = None;
        if gone.open && self.chat.messages.is_empty() && !self.chat.pending() {
            self.open_session(&id, tx);
        }
        self.learn_chats();
        self.tap(tx);
    }

    pub(in crate::ui) fn watch_gone(&mut self) -> bool {
        let over = self.gone.as_ref().is_some_and(|gone| Instant::now() >= gone.until || self.toast.is_none());
        if over {
            self.forget_gone();
        }
        over
    }
}
