use std::sync::Arc;

use parking_lot::{MappedMutexGuard, Mutex, MutexGuard};

use crate::agent::Wake;

#[derive(Default)]
pub enum Got<T> {
    #[default]
    Nothing,
    Busy,
    Here(T),
    Problem(String),
}

struct Slot<T> {
    got: Got<T>,
    news: bool,
}

pub struct Fetch<T>(Arc<Mutex<Slot<T>>>);

impl<T> Default for Fetch<T> {
    fn default() -> Self {
        Self::of(Got::Nothing)
    }
}

impl<T> Fetch<T> {
    pub fn of(got: Got<T>) -> Self {
        Self(Arc::new(Mutex::new(Slot { got, news: false })))
    }

    pub fn now(&self) -> MappedMutexGuard<'_, Got<T>> {
        MutexGuard::map(self.0.lock(), |slot| &mut slot.got)
    }

    pub fn changed(&self) -> bool {
        std::mem::take(&mut self.0.lock().news)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

impl<T: Send + 'static> Fetch<T> {
    pub fn start(&mut self, wake: Wake, work: impl FnOnce() -> Result<T, String> + Send + 'static) {
        *self = Self::of(Got::Busy);
        let slot = self.0.clone();
        let _ = std::thread::Builder::new().name("orryn-fetch".into()).spawn(move || {
            let got = work().map_or_else(Got::Problem, Got::Here);
            *slot.lock() = Slot { got, news: true };
            wake();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_request_is_not_replaced_by_an_older_answer() {
        let (send, wait) = std::sync::mpsc::channel::<()>();
        let (told, done) = std::sync::mpsc::channel();
        let wake = || -> Wake {
            let told = Mutex::new(told.clone());
            Arc::new(move || {
                let _ = told.lock().send(());
            })
        };
        let mut fetch = Fetch::default();
        fetch.start(wake(), move || {
            let _ = wait.recv();
            Ok("old")
        });
        fetch.start(wake(), || Ok("new"));
        done.recv().unwrap();
        send.send(()).unwrap();
        done.recv().unwrap();
        assert!(matches!(*fetch.now(), Got::Here("new")));
        assert!(fetch.changed() && !fetch.changed());
    }
}
