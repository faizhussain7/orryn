use parking_lot::Mutex;

use crate::agent::Turn;

static LIVE: Mutex<Vec<(String, u64, Turn)>> = Mutex::new(Vec::new());

pub struct Held {
    session: String,
    reply: u64,
    turn: Turn,
}

pub fn hold(session: &str, reply: u64, turn: &Turn) -> Held {
    LIVE.lock().push((session.to_string(), reply, turn.clone()));
    #[cfg(target_os = "android")]
    crate::platform::replies::start();
    Held {
        session: session.to_string(),
        reply,
        turn: turn.clone(),
    }
}

pub fn find(session: &str) -> Option<(u64, Turn)> {
    LIVE.lock()
        .iter()
        .rev()
        .find(|(id, _, turn)| id == session && !turn.cancelled())
        .map(|(_, reply, turn)| (*reply, turn.clone()))
}

pub fn stop_all() {
    for (_, _, turn) in LIVE.lock().iter() {
        turn.cancel();
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let idle = {
            let mut live = LIVE.lock();
            live.retain(|(session, reply, _)| session != &self.session || *reply != self.reply);
            live.is_empty()
        };
        if idle {
            let completed = !self.turn.cancelled();
            #[cfg(target_os = "android")]
            crate::platform::replies::stop(completed);
            #[cfg(not(target_os = "android"))]
            if completed {
                crate::notify::reply_ready();
            }
        }
    }
}
