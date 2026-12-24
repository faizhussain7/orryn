use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

use crate::agent::Wake;
use crate::models::{Handle, download_file};

struct File {
    name: &'static str,
    from: &'static str,
    size: u64,
    sha256: &'static str,
    packed: bool,
}

const HEAR: &str = "ggml-small-q8_0.bin";
const PACK: &str = "sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05";
const SPEAK: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
const WAKE: &str = "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20";
const SPEECH: &str = "silero_vad.int8.onnx";

const BASIC: &[File] = &[
    File {
        name: SPEECH,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models",
        size: 212_860,
        sha256: "c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20",
        packed: false,
    },
    File {
        name: WAKE,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models",
        size: 32_885_699,
        sha256: "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6",
        packed: true,
    },
    File {
        name: SPEAK,
        from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models",
        size: 128_774_318,
        sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
        packed: true,
    },
    File {
        name: HEAR,
        from: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1",
        size: 264_464_607,
        sha256: "49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f",
        packed: false,
    },
];

const LANGUAGES: &[File] = &[File {
    name: PACK,
    from: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models",
    size: 292_313_120,
    sha256: "951b32409aade32bd525310bb39e9666773ba3fc611a39e817f620936d76c631",
    packed: true,
}];

pub fn folder() -> PathBuf {
    crate::paths::app_root().join("voice")
}

pub fn speech() -> PathBuf {
    folder().join(SPEECH)
}

pub fn hear() -> PathBuf {
    folder().join(HEAR)
}

pub fn pack() -> PathBuf {
    folder().join(PACK)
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

    fn url(&self) -> String {
        let end = if self.packed { ".tar.bz2" } else { "" };
        format!("{}/{}{end}", self.from, self.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setup {
    Missing,
    Getting(f32),
    Ready,
    Failed(String),
}

#[derive(Clone)]
pub struct Files {
    list: &'static [File],
    now: Arc<Mutex<Setup>>,
    whole: Arc<AtomicU64>,
    handle: Arc<Mutex<Option<Handle>>>,
}

fn unpack(archive: &Path, name: &str) -> Result<(), String> {
    let room = folder().join(format!("{name}.unpacking"));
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
    fn new(list: &'static [File]) -> Self {
        let files = Self { list, now: Arc::new(Mutex::new(Setup::Missing)), whole: Arc::default(), handle: Arc::default() };
        files.look();
        files
    }

    pub fn basic() -> Self {
        Self::new(BASIC)
    }

    pub fn languages() -> Self {
        Self::new(LANGUAGES)
    }

    fn look(&self) {
        let whole = self.list.iter().all(|file| file.place().exists());
        *self.now.lock() = if whole { Setup::Ready } else { Setup::Missing };
    }

    fn size(&self, here: bool) -> u64 {
        self.list.iter().filter(|file| file.place().exists() == here).map(|file| file.size).sum()
    }

    pub fn left(&self) -> u64 {
        if matches!(*self.now.lock(), Setup::Getting(_)) { self.whole.load(Ordering::Relaxed) } else { self.size(false) }
    }

    pub fn kept(&self) -> u64 {
        self.size(true)
    }

    pub fn ready(&self) -> bool {
        *self.now.lock() == Setup::Ready
    }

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
        let whole = self.whole.load(Ordering::Relaxed).max(1);
        Setup::Getting((before + here as f32 / whole as f32).min(1.0))
    }

    pub fn get(&self, wake: Wake) {
        {
            let mut now = self.now.lock();
            if matches!(*now, Setup::Getting(_) | Setup::Ready) {
                return;
            }
            self.whole.store(self.size(false), Ordering::Relaxed);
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
        let whole = self.whole.load(Ordering::Relaxed).max(1);
        let mut done = 0;
        for file in self.list.iter().filter(|file| !file.place().exists()) {
            let handle = Handle::default();
            {
                let mut now = self.now.lock();
                *self.handle.lock() = Some(handle.clone());
                *now = Setup::Getting(done as f32 / whole as f32);
            }
            let to = folder().join(format!("{}.download", file.name));
            let found = download_file(&file.url(), &to, &handle)?;
            if !found.eq_ignore_ascii_case(file.sha256) {
                let _ = std::fs::remove_file(&to);
                return Err("A voice file arrived damaged. Try again".into());
            }
            if file.packed {
                unpack(&to, file.name)?;
            } else {
                std::fs::rename(&to, file.place()).map_err(|e| e.to_string())?;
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
        for file in self.list {
            let place = file.place();
            let _ = if place.is_dir() { std::fs::remove_dir_all(place) } else { std::fs::remove_file(place) };
        }
        self.look();
    }
}
