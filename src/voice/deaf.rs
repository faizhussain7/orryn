use std::path::Path;

pub enum Whisper {}

pub struct Impression {
    pub languages: Vec<(&'static str, f32)>,
    pub silence: f32,
}

pub struct Written {
    pub text: String,
    pub trust: f32,
}

impl Whisper {
    pub fn load(_: &Path, _: i32) -> Option<Self> {
        None
    }

    pub fn listen(&self, _: &[f32]) -> Option<Impression> {
        match *self {}
    }

    pub fn write(&self, _: &Impression, _: &str) -> Option<Written> {
        match *self {}
    }
}
