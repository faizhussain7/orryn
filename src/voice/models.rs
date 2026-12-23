//! The voice files. They are only downloaded after the user turns voice on, and every file is
//! checked against a known fingerprint before it is unpacked.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use parking_lot::Mutex;

use crate::agent::Wake;
use crate::models::{Handle, download_file};

const BASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

struct File {
    group: &'static str,
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

const HEAR: &str = "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05";
const SPEAK: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
const WAKE: &str = "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20";
const SPEECH: &str = "silero_vad.int8.onnx";

const FILES: [File; 4] = [
    File {
        group: "asr-models",
        name: SPEECH,
        size: 212_860,
        sha256: "c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20",
    },
    File {
        group: "kws-models",
        name: WAKE,
        size: 32_885_699,
        sha256: "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6",
    },
    File {
        group: "tts-models",
        name: SPEAK,
        size: 128_774_318,
        sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
    },
    File {
        group: "asr-models",
        name: HEAR,
        size: 292_313_120,
        sha256: "951b32409aade32bd525310bb39e9666773ba3fc611a39e817f620936d76c631",
    },
];

pub fn folder() -> PathBuf {
    crate::paths::app_root().join("voice")
}

pub fn speech() -> PathBuf {
    folder().join(SPEECH)
}

pub fn hear() -> PathBuf {
    folder().join(HEAR)
}

pub fn speak() -> PathBuf {
    folder().join(SPEAK)
}

pub fn wake() -> PathBuf {
    folder().join(WAKE)
}

impl File {
    fn place(&self) -> PathBuf {
        folder().join(self.name)
    }

    fn packed(&self) -> bool {
        self.name != SPEECH
    }
}

pub fn total() -> u64 {
    FILES.iter().map(|file| file.size).sum()
}

pub fn ready() -> bool {
    FILES.iter().all(|file| file.place().exists())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setup {
    Missing,
    /// How much is here, from 0 to 1.
    Getting(f32),
    Ready,
    Failed(String),
}

#[derive(Clone)]
pub struct Files {
    now: Arc<Mutex<Setup>>,
    handle: Arc<Mutex<Option<Handle>>>,
}

impl Default for Files {
    fn default() -> Self {
        let now = if ready() { Setup::Ready } else { Setup::Missing };
        Self {
            now: Arc::new(Mutex::new(now)),
            handle: Arc::default(),
        }
    }
}

fn unpack(archive: &Path, name: &str) -> Result<(), String> {
    let room = folder().join("unpacking");
    let _ = std::fs::remove_dir_all(&room);
    std::fs::create_dir_all(&room).map_err(|e| e.to_string())?;
    let packed = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(packed)))
        .unpack(&room)
        .map_err(|e| format!("The voice files could not be unpacked: {e}"))?;
    std::fs::rename(room.join(name), folder().join(name)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&room);
    let _ = std::fs::remove_file(archive);
    Ok(())
}

impl Files {
    pub fn now(&self) -> Setup {
        let now = self.now.lock().clone();
        let Setup::Getting(before) = now else {
            return now;
        };
        let here = self
            .handle
            .lock()
            .as_ref()
            .map_or(0, |handle| handle.downloaded.load(Ordering::Relaxed));
        Setup::Getting((before + here as f32 / total() as f32).min(1.0))
    }

    pub fn get(&self, wake: Wake) {
        {
            let mut now = self.now.lock();
            if matches!(*now, Setup::Getting(_) | Setup::Ready) {
                return;
            }
            *now = Setup::Getting(0.0);
        }
        let files = self.clone();
        std::thread::spawn(move || {
            let end = match files.fetch() {
                Ok(()) => Setup::Ready,
                Err(e) if e == "Cancelled" => Setup::Missing,
                Err(e) => Setup::Failed(e),
            };
            *files.now.lock() = end;
            *files.handle.lock() = None;
            wake();
        });
    }

    fn fetch(&self) -> Result<(), String> {
        std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
        let mut done = 0;
        for file in &FILES {
            *self.handle.lock() = None;
            *self.now.lock() = Setup::Getting(done as f32 / total() as f32);
            if !file.place().exists() {
                let handle = Handle::default();
                *self.handle.lock() = Some(handle.clone());
                let end = if file.packed() { ".tar.bz2" } else { "" };
                let url = format!("{BASE}/{}/{}{end}", file.group, file.name);
                let to = folder().join(format!("{}.download", file.name));
                let found = download_file(&url, &to, &handle)?;
                if !found.eq_ignore_ascii_case(file.sha256) {
                    let _ = std::fs::remove_file(&to);
                    return Err("A voice file arrived damaged. Try again".into());
                }
                if file.packed() {
                    unpack(&to, file.name)?;
                } else {
                    std::fs::rename(&to, file.place()).map_err(|e| e.to_string())?;
                }
            }
            done += file.size;
        }
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(handle) = self.handle.lock().as_ref() {
            handle.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn remove(&self) {
        let _ = std::fs::remove_dir_all(folder());
        *self.now.lock() = Setup::Missing;
    }
}
