use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;

use super::{Handle, download_file};
use crate::agent::Wake;

pub struct Part {
    pub name: &'static str,
    pub from: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub packed: bool,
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
    folder: PathBuf,
    list: &'static [Part],
    now: Arc<Mutex<Setup>>,
    whole: Arc<AtomicU64>,
    handle: Arc<Mutex<Option<Handle>>>,
}

impl Part {
    fn url(&self) -> String {
        let end = if self.packed { ".tar.bz2" } else { "" };
        format!("{}/{}{end}", self.from, self.name)
    }
}

fn unpack(folder: &Path, archive: &Path, name: &str) -> Result<(), String> {
    let room = folder.join(format!("{name}.unpacking"));
    let _ = std::fs::remove_dir_all(&room);
    std::fs::create_dir_all(&room).map_err(|e| e.to_string())?;
    let packed = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    tar::Archive::new(bzip2::read::BzDecoder::new(std::io::BufReader::new(packed)))
        .unpack(&room)
        .map_err(|e| format!("The files could not be unpacked: {e}"))?;
    std::fs::rename(room.join(name), folder.join(name)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&room);
    let _ = std::fs::remove_file(archive);
    Ok(())
}

impl Files {
    pub fn new(folder: PathBuf, list: &'static [Part]) -> Self {
        let files = Self { folder, list, now: Arc::new(Mutex::new(Setup::Missing)), whole: Arc::default(), handle: Arc::default() };
        files.look();
        files
    }

    fn place(&self, part: &Part) -> PathBuf {
        self.folder.join(part.name)
    }

    fn look(&self) {
        let whole = self.list.iter().all(|part| self.place(part).exists());
        *self.now.lock() = if whole { Setup::Ready } else { Setup::Missing };
    }

    fn size(&self, here: bool) -> u64 {
        self.list.iter().filter(|part| self.place(part).exists() == here).map(|part| part.size).sum()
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
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        let whole = self.whole.load(Ordering::Relaxed).max(1);
        let mut done = 0;
        for file in self.list.iter().filter(|part| !self.place(part).exists()) {
            let handle = Handle::default();
            {
                let mut now = self.now.lock();
                *self.handle.lock() = Some(handle.clone());
                *now = Setup::Getting(done as f32 / whole as f32);
            }
            let to = self.folder.join(format!("{}.download", file.name));
            let found = download_file(&file.url(), &to, &handle)?;
            if !found.eq_ignore_ascii_case(file.sha256) {
                let _ = std::fs::remove_file(&to);
                return Err("A file arrived damaged. Try again".into());
            }
            if file.packed {
                unpack(&self.folder, &to, file.name)?;
            } else {
                std::fs::rename(&to, self.place(file)).map_err(|e| e.to_string())?;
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
        for part in self.list {
            let place = self.place(part);
            let _ = if place.is_dir() { std::fs::remove_dir_all(place) } else { std::fs::remove_file(place) };
        }
        self.look();
    }
}
