//! Systems without voice support yet.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use parking_lot::Mutex;

use super::audio::{Kind, Levels, Queue};
use super::listen::Input;

pub struct Sound;

impl Sound {
    pub fn clean(&self) -> bool {
        false
    }

    pub fn kind(&self) -> Kind {
        Kind::Both
    }

    pub fn rate(&self) -> i32 {
        0
    }

    pub fn stale(&self) -> bool {
        false
    }

    pub fn open(_: Kind, _: Sender<Input>, _: Arc<Mutex<Queue>>, _: Levels) -> Result<Self, String> {
        Err("Talking is not available on this system yet".into())
    }
}
