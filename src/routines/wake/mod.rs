#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "macos")]
mod macos;
mod times;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;

use super::Routine;
use crate::state::SharedState;

#[cfg(target_os = "android")]
use android as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(target_os = "windows")]
use windows as system;

pub const LOOK: &str = "--routines";
pub const QUIETLY: &str = "--quietly";

static QUIET: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<times::Times>> = Mutex::new(None);

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
mod system {
    use super::times::Times;

    pub fn set(_: &Times) -> Result<(), String> {
        Ok(())
    }
}

pub fn quiet() -> bool {
    QUIET.load(Ordering::Acquire)
}

pub fn seen() -> bool {
    QUIET.swap(false, Ordering::AcqRel)
}

pub fn told(arg: &std::ffi::OsStr) -> bool {
    arg == LOOK || arg == QUIETLY
}

#[cfg(target_os = "android")]
pub fn plan_again(state: &SharedState) {
    *LAST.lock() = None;
    plan(state);
}

pub fn plan(state: &SharedState) {
    if cfg!(test) {
        return;
    }
    let times = {
        let settings = &state.read().settings;
        let routines: &[Routine] = if settings.run_closed { &settings.routines } else { &[] };
        times::Times::of(routines, chrono::Local::now())
    };
    let mut last = LAST.lock();
    if last.as_ref() == Some(&times) {
        return;
    }
    match system::set(&times) {
        Ok(()) => *last = Some(times),
        Err(problem) => eprintln!("orryn: routines cannot start while Orryn is closed: {problem}"),
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod alone {
    use std::fs::File;

    use super::*;

    static HELD: Mutex<Option<File>> = Mutex::new(None);

    fn open() -> Option<File> {
        let path = crate::paths::data_dir().join("running.lock");
        File::options().create(true).truncate(false).write(true).open(path).ok()
    }

    pub fn claim() -> bool {
        let Some(file) = open() else {
            return true;
        };
        let free = file.try_lock().is_ok();
        if free {
            *HELD.lock() = Some(file);
        }
        free
    }

    pub fn claim_in_time() {
        std::thread::spawn(|| {
            if let Some(file) = open().filter(|file| file.lock().is_ok()) {
                *HELD.lock() = Some(file);
            }
        });
    }

    pub fn let_go() {
        *HELD.lock() = None;
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use alone::{claim, claim_in_time};

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn command(args: &[String]) -> Option<i32> {
    QUIET.store(args.iter().any(|arg| arg == QUIETLY), Ordering::Release);
    if !args.iter().any(|arg| arg == LOOK) {
        return None;
    }
    if !claim() {
        return Some(0);
    }
    let settings = crate::state::saved_settings().filter(|settings| settings.run_closed);
    let needed = settings.is_some_and(|settings| super::keep::needs_a_chat(&settings));
    alone::let_go();
    if needed && let Err(problem) = system::open_quietly() {
        eprintln!("orryn: could not start for a routine: {problem}");
        return Some(1);
    }
    Some(0)
}
