use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::device::human_bytes;
use crate::models::{ModelId, ModelInfo, safe_filename};
use crate::net::{self, Failure, LOST};
use crate::paths;

const MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));
const START_CONNECTIONS: usize = if MOBILE { 4 } else { 8 };
const MAX_CONNECTIONS: usize = if MOBILE { 64 } else { 128 };
const MAX_OPEN: usize = if MOBILE { 96 } else { 192 };
const LIMITED_SHARE: u64 = 512 * 1024;
const TUNE_EVERY: Duration = Duration::from_secs(2);
const TUNE_HOLD: Duration = Duration::from_secs(30);
const TUNE_GAIN: f64 = 1.08;
const SAVE_EVERY: Duration = Duration::from_secs(3);
const CHUNK_BYTES: u64 = if cfg!(test) {
    1024 * 1024
} else {
    16 * 1024 * 1024
};
const BUF: usize = 256 * 1024;
const MB: u64 = 1024 * 1024;
const MAX_CHUNK_RETRIES: u32 = if cfg!(test) { 1 } else { 8 };
const WAIT_ROUNDS: u32 = 40;
const WAIT_STEPS: u32 = 100;

static CONNECTIONS: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicUsize = AtomicUsize::new(0);
static BUCKET: Mutex<Option<(f64, Instant)>> = Mutex::new(None);

pub fn configure(connections: usize, bytes_per_second: u64) {
    CONNECTIONS.store(connections.min(MAX_CONNECTIONS), Ordering::Relaxed);
    LIMIT.store(bytes_per_second, Ordering::Relaxed);
}

#[derive(Clone, Default)]
pub struct Handle {
    pub downloaded: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub connections: Arc<AtomicUsize>,
    pub waiting: Arc<AtomicBool>,
    pub stop: Arc<AtomicBool>,
    pub keep: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub model: ModelId,
    pub downloaded: u64,
    pub total: u64,
    pub done: bool,
    pub error: Option<String>,
    pub speed_bps: u64,
    pub cancelled: bool,
    pub waiting: bool,
    pub connections: usize,
}

impl DownloadProgress {
    pub fn ratio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }

    pub fn percent(&self) -> u32 {
        (self.ratio() * 100.0).round() as u32
    }
}

fn build_agent() -> ureq::Agent {
    net::builder(25, 45).redirects(10).build()
}

fn lost(at: u64, failure: Failure) -> String {
    if failure.temporary() {
        format!("{LOST} at {}: {failure}", human_bytes(at))
    } else {
        failure.to_string()
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Resume {
    url: String,
    len: u64,
    chunk: u64,
    sha256: Option<String>,
    done: BTreeSet<usize>,
}

impl Resume {
    fn chunk_len(&self, idx: usize) -> u64 {
        self.chunk.min(self.len - idx as u64 * self.chunk)
    }

    fn done_bytes(&self) -> u64 {
        self.done.iter().map(|&i| self.chunk_len(i)).sum()
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::storage::write_atomic(path, &json).map_err(|e| e.to_string())
    }

    fn load(
        path: &Path,
        partial: &Path,
        url: &str,
        len: u64,
        sha256: &Option<String>,
    ) -> Option<Self> {
        let state: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        let same = state.url == url
            && state.len == len
            && state.chunk == CHUNK_BYTES
            && (sha256.is_none() || state.sha256 == *sha256)
            && state
                .done
                .iter()
                .all(|&i| (i as u64) < len.div_ceil(CHUNK_BYTES))
            && std::fs::metadata(partial).ok()?.len() == len;
        same.then_some(state)
    }
}

fn partial_path(model: &ModelInfo) -> PathBuf {
    paths::models_dir().join(format!("{}.partial", safe_filename(&model.filename)))
}

fn state_path(partial: &Path) -> PathBuf {
    let mut name = partial.as_os_str().to_os_string();
    name.push(".json");
    PathBuf::from(name)
}

pub fn resumable(model: &ModelInfo) -> bool {
    let partial = partial_path(model);
    partial.exists() && state_path(&partial).exists()
}

pub fn download_model(model: &ModelInfo, handle: &Handle) -> Result<PathBuf, String> {
    let dest = crate::models::local_path(model);
    let partial = partial_path(model);
    let mut rounds = 0;
    loop {
        handle.waiting.store(false, Ordering::Relaxed);
        match download_to(&model.url, model.size_bytes, &dest, &partial, handle) {
            Err(err) if err.starts_with(LOST) && rounds < WAIT_ROUNDS => rounds += 1,
            other => return other,
        }
        handle.waiting.store(true, Ordering::Relaxed);
        for _ in 0..WAIT_STEPS {
            if handle.stop.load(Ordering::Relaxed) {
                if !handle.keep.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_file(&partial);
                    let _ = std::fs::remove_file(state_path(&partial));
                }
                return Err("Cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

pub fn download_file(url: &str, dest: &Path, handle: &Handle) -> Result<String, String> {
    let partial = dest.with_extension("partial");
    download_to(url, None, dest, &partial, handle)?;
    file_sha256(dest, &handle.stop)
}

fn download_to(
    url: &str,
    size_hint: Option<u64>,
    dest: &Path,
    partial: &Path,
    handle: &Handle,
) -> Result<PathBuf, String> {
    let Handle {
        downloaded: progress,
        total,
        stop: cancel,
        keep,
        ..
    } = handle;
    if let Ok(meta) = dest.metadata()
        && meta.len() > 0
    {
        total.store(meta.len(), Ordering::Relaxed);
        progress.store(meta.len(), Ordering::Relaxed);
        return Ok(dest.to_path_buf());
    }

    let agent = build_agent();
    let (linked_size, sha256) = linked_metadata(url);
    let len = linked_size
        .or_else(|| resolve_size(&agent, url))
        .or(size_hint)
        .ok_or_else(|| "Could not determine file size".to_string())?;
    total.store(len, Ordering::Relaxed);

    let state_path = state_path(partial);
    let discard = || {
        let _ = std::fs::remove_file(partial);
        let _ = std::fs::remove_file(&state_path);
    };

    let ranged = len > 2 * MB && probe_range(&agent, url)?;
    let resumed = if ranged {
        Resume::load(&state_path, partial, url, len, &sha256)
    } else {
        None
    };

    let resume = match resumed {
        Some(state) => state,
        None => {
            let folder = partial.parent().unwrap_or(Path::new("."));
            if let Some(free) = free_bytes_reliable(folder)
                && len + 128 * MB > free
            {
                return Err(format!(
                    "Not enough storage · need {} · free {}",
                    human_bytes(len),
                    human_bytes(free)
                ));
            }
            discard();
            let file =
                std::fs::File::create(partial).map_err(|e| format!("Cannot create file: {e}"))?;
            let _ = file.set_len(len);
            Resume {
                url: url.to_string(),
                len,
                chunk: CHUNK_BYTES,
                sha256: sha256.clone(),
                done: BTreeSet::new(),
            }
        }
    };

    if cancel.load(Ordering::Relaxed) {
        if !(ranged && keep.load(Ordering::Relaxed)) {
            discard();
        }
        return Err("Cancelled".into());
    }

    let expected_sha = resume.sha256.clone().or(sha256);
    let result = if ranged {
        resume.save(&state_path)?;
        download_parallel(url, partial, &state_path, resume, handle)
    } else {
        download_resumable_single(url, partial, len, progress.clone(), cancel.clone())
    };

    if cancel.load(Ordering::Relaxed) {
        if !(ranged && keep.load(Ordering::Relaxed)) {
            discard();
        }
        return Err("Cancelled".into());
    }
    if let Err(err) = result {
        if ranged {
            return Err(format!("{err} · download again to resume"));
        }
        discard();
        return Err(err);
    }

    if let Ok(meta) = std::fs::metadata(partial)
        && meta.len() != len
    {
        discard();
        return Err(format!(
            "Incomplete file ({} / {})",
            human_bytes(meta.len()),
            human_bytes(len)
        ));
    }

    if let Some(expected) = &expected_sha {
        let actual = match file_sha256(partial, cancel) {
            Ok(actual) => actual,
            Err(err) => {
                if cancel.load(Ordering::Relaxed) && !keep.load(Ordering::Relaxed) {
                    discard();
                }
                return Err(err);
            }
        };
        if actual != *expected {
            discard();
            return Err("Checksum mismatch · the download was corrupted, try again".into());
        }
    }

    std::fs::rename(partial, dest).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&state_path);
    progress.store(len, Ordering::Relaxed);
    Ok(dest.to_path_buf())
}

fn linked_metadata(url: &str) -> (Option<u64>, Option<String>) {
    let agent = net::builder(25, 45).redirects(0).build();
    let mut current = url.to_string();
    for _ in 0..5 {
        let Ok(resp) = agent.head(&current).call() else {
            break;
        };
        let size = resp.header("X-Linked-Size").and_then(|v| v.parse().ok());
        let sha = resp.header("X-Linked-Etag").and_then(parse_sha256);
        if sha.is_some() {
            return (size, sha);
        }
        let Some(next) = resp.header("Location") else {
            break;
        };
        let host_end = current
            .find("://")
            .and_then(|i| current[i + 3..].find('/').map(|j| i + 3 + j))
            .unwrap_or(current.len());
        let origin = &current[..host_end];
        if next.starts_with('/') && !next.starts_with("//") {
            current = format!("{origin}{next}");
        } else if next.starts_with(&format!("{origin}/")) {
            current = next.to_string();
        } else {
            break;
        }
    }
    (None, None)
}

fn parse_sha256(etag: &str) -> Option<String> {
    let hex = etag.trim().trim_start_matches("W/").trim_matches('"');
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

fn file_sha256(path: &Path, cancel: &Arc<AtomicBool>) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BUF];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn free_bytes_reliable(path: &Path) -> Option<u64> {
    if let Some(v) = free_bytes(path)
        && v > 0
    {
        return Some(v);
    }
    free_bytes(Path::new("/data"))
        .or_else(|| free_bytes(Path::new("/data/data")))
        .filter(|v| *v > 0)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn free_bytes(path: &Path) -> Option<u64> {
    fs4::available_space(path).ok()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn free_bytes(path: &Path) -> Option<u64> {
    #[cfg(target_os = "android")]
    {
        use std::ffi::CString;
        let c_path = CString::new(path.to_string_lossy().as_bytes()).ok()?;
        unsafe {
            let mut stat: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
                let avail = stat.f_bavail as u64 * stat.f_frsize as u64;
                if avail > 0 {
                    return Some(avail);
                }
            }
        }
    }
    let _ = path;
    None
}

fn resolve_size(agent: &ureq::Agent, url: &str) -> Option<u64> {
    if let Ok(resp) = agent.head(url).set("Accept-Encoding", "identity").call()
        && let Some(v) = header_size(&resp)
    {
        return Some(v);
    }
    if let Ok(resp) = agent.get(url).set("Range", "bytes=0-0").call() {
        if let Some(cr) = resp.header("Content-Range")
            && let Some(total) = cr.split('/').nth(1)
            && let Ok(n) = total.trim().parse::<u64>()
            && n > 0
        {
            return Some(n);
        }
        if let Some(v) = header_size(&resp) {
            return Some(v);
        }
    }
    None
}

fn header_size(resp: &ureq::Response) -> Option<u64> {
    resp.header("X-Linked-Size")
        .or_else(|| resp.header("Content-Length"))
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
}

fn probe_range(agent: &ureq::Agent, url: &str) -> Result<bool, String> {
    match net::call(agent.get(url).set("Range", "bytes=0-0")) {
        Ok(resp) => Ok(resp.status() == 206 || resp.header("Content-Range").is_some()),
        Err(failure) => Err(lost(0, failure)),
    }
}

#[cfg(unix)]
fn write_at(file: &File, bytes: &[u8], at: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, at)
}

#[cfg(windows)]
fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> std::io::Result<()> {
    while !bytes.is_empty() {
        let written = std::os::windows::fs::FileExt::seek_write(file, bytes, at)?;
        if written == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
        at += written as u64;
    }
    Ok(())
}

fn throttle(bytes: usize, stopped: impl Fn() -> bool) {
    let limit = LIMIT.load(Ordering::Relaxed);
    if limit == 0 {
        return;
    }
    let rate = limit as f64;
    let mut wait = {
        let mut bucket = BUCKET.lock();
        let now = Instant::now();
        let (credit, at) = bucket.get_or_insert((0.0, now));
        let earned = now.duration_since(*at).as_secs_f64() * rate;
        *credit = (*credit + earned).min(rate * 0.25) - bytes as f64;
        *at = now;
        (-*credit / rate).max(0.0)
    };
    while wait > 0.0 && !stopped() && LIMIT.load(Ordering::Relaxed) == limit {
        let step = wait.min(0.1);
        std::thread::sleep(Duration::from_secs_f64(step));
        wait -= step;
    }
    if LIMIT.load(Ordering::Relaxed) != limit {
        *BUCKET.lock() = None;
    }
}

struct Tuner {
    target: usize,
    previous: usize,
    best: f64,
    bytes: u64,
    at: Instant,
    hold: Option<Instant>,
}

impl Tuner {
    fn new(bytes: u64) -> Self {
        Self {
            target: START_CONNECTIONS,
            previous: START_CONNECTIONS,
            best: 0.0,
            bytes,
            at: Instant::now(),
            hold: None,
        }
    }

    fn back_off(&mut self, active: usize) {
        self.target = active.max(1);
        self.previous = self.target;
        self.best = 0.0;
        self.hold = Some(Instant::now() + TUNE_HOLD);
    }

    fn target(&mut self, bytes: u64) -> usize {
        let holding = self.hold.is_some_and(|until| Instant::now() < until);
        let fixed = CONNECTIONS.load(Ordering::Relaxed);
        let limit = LIMIT.load(Ordering::Relaxed);
        let ceiling = if limit == 0 {
            MAX_CONNECTIONS
        } else {
            ((limit / LIMITED_SHARE) as usize).clamp(1, MAX_CONNECTIONS)
        };
        if fixed > 0 {
            let wanted = if holding { self.target } else { fixed };
            return wanted.min(ceiling);
        }
        let elapsed = self.at.elapsed();
        if elapsed >= TUNE_EVERY {
            let rate = bytes.saturating_sub(self.bytes) as f64 / elapsed.as_secs_f64();
            self.bytes = bytes;
            self.at = Instant::now();
            if rate > 0.0 && !holding {
                self.step(rate);
            }
        }
        self.target.min(ceiling)
    }

    fn step(&mut self, rate: f64) {
        if self.hold.take().is_some() || rate > self.best * TUNE_GAIN {
            self.best = rate;
            self.previous = self.target;
            self.target = (self.target * 2).min(MAX_CONNECTIONS);
        } else {
            self.target = self.previous;
            self.hold = Some(Instant::now() + TUNE_HOLD);
        }
    }
}

struct Pool<'a> {
    url: &'a str,
    file: File,
    len: u64,
    state_path: &'a Path,
    state: Mutex<(Resume, Instant)>,
    queue: Mutex<VecDeque<usize>>,
    active: AtomicUsize,
    target: AtomicUsize,
    troubled: AtomicBool,
    failed: AtomicBool,
    error: Mutex<Option<String>>,
    handle: &'a Handle,
}

impl Pool<'_> {
    fn stopped(&self) -> bool {
        self.handle.stop.load(Ordering::Relaxed) || self.failed.load(Ordering::Relaxed)
    }

    fn fail(&self, error: String) {
        self.error.lock().get_or_insert(error);
        self.failed.store(true, Ordering::Relaxed);
    }

    fn leave(&self) -> bool {
        OPEN.fetch_sub(1, Ordering::Relaxed);
        self.active.fetch_sub(1, Ordering::AcqRel) == 1
    }

    fn surplus(&self) -> bool {
        let target = self.target.load(Ordering::Relaxed);
        let left = self
            .active
            .try_update(Ordering::AcqRel, Ordering::Acquire, |active| {
                (active > target).then(|| active - 1)
            })
            .is_ok();
        if left {
            OPEN.fetch_sub(1, Ordering::Relaxed);
        }
        left
    }

    fn work(&self) {
        let mut agent = build_agent();
        let mut buf = vec![0u8; BUF];
        let mut direct = None;
        loop {
            if self.stopped() {
                self.leave();
                return;
            }
            if self.surplus() {
                return;
            }
            let Some(idx) = self.queue.lock().pop_front() else {
                self.leave();
                return;
            };
            let start = idx as u64 * CHUNK_BYTES;
            let end = (start + CHUNK_BYTES - 1).min(self.len - 1);
            let mut got = 0;
            if let Err(error) = self.fetch(&mut agent, &mut direct, &mut buf, start, end, &mut got)
            {
                self.handle.downloaded.fetch_sub(got, Ordering::Relaxed);
                self.queue.lock().push_front(idx);
                if self.stopped() {
                    self.leave();
                } else if !error.starts_with(LOST) {
                    self.fail(error);
                    self.leave();
                } else {
                    self.troubled.store(true, Ordering::Relaxed);
                    if self.leave() {
                        self.fail(error);
                    }
                }
                return;
            }
            let due = {
                let (state, saved) = &mut *self.state.lock();
                state.done.insert(idx);
                (saved.elapsed() >= SAVE_EVERY).then(|| {
                    *saved = Instant::now();
                    state.clone()
                })
            };
            if let Some(state) = due
                && self.file.sync_data().is_ok()
            {
                let _ = state.save(self.state_path);
            }
        }
    }

    fn fetch(
        &self,
        agent: &mut ureq::Agent,
        direct: &mut Option<String>,
        buf: &mut [u8],
        start: u64,
        end: u64,
        got: &mut u64,
    ) -> Result<(), String> {
        let expected = end - start + 1;
        let mut attempt: u32 = 0;
        while *got < expected {
            if self.stopped() {
                return Err("Stopped".into());
            }
            let from = start + *got;
            let range = format!("bytes={from}-{end}");
            let target = direct.as_deref().unwrap_or(self.url);
            let failure = match agent.get(target).set("Range", &range).call() {
                Ok(resp) if resp.status() == 206 || resp.status() == 200 && from == 0 => {
                    if direct.is_none() && resp.get_url() != self.url {
                        *direct = Some(resp.get_url().to_string());
                    }
                    let before = *got;
                    self.read(resp, buf, start, expected, got)?;
                    if *got >= expected {
                        break;
                    }
                    if *got > before {
                        attempt = 0;
                    }
                    Failure::Offline
                }
                _ if direct.take().is_some() => continue,
                Ok(resp) => return Err(format!("HTTP {} for range {range}", resp.status())),
                Err(error) => Failure::from(error),
            };
            attempt += 1;
            let tries = if self.active.load(Ordering::Relaxed) > 1 {
                MAX_CHUNK_RETRIES.min(2)
            } else {
                MAX_CHUNK_RETRIES
            };
            if !failure.temporary() || attempt > tries {
                return Err(lost(start + *got, failure));
            }
            *agent = build_agent();
            sleep_backoff(attempt, || self.stopped());
        }
        Ok(())
    }

    fn read(
        &self,
        resp: ureq::Response,
        buf: &mut [u8],
        start: u64,
        expected: u64,
        got: &mut u64,
    ) -> Result<(), String> {
        let mut reader = resp.into_reader();
        while *got < expected {
            if self.stopped() {
                return Err("Stopped".into());
            }
            let want = ((expected - *got) as usize).min(buf.len());
            let n = match reader.read(&mut buf[..want]) {
                Ok(0) | Err(_) => return Ok(()),
                Ok(n) => n,
            };
            write_at(&self.file, &buf[..n], start + *got)
                .map_err(|e| format!("Write failed: {e}"))?;
            *got += n as u64;
            self.handle
                .downloaded
                .fetch_add(n as u64, Ordering::Relaxed);
            throttle(n, || self.stopped());
        }
        Ok(())
    }
}

fn download_parallel(
    url: &str,
    partial: &Path,
    state_path: &Path,
    resume: Resume,
    handle: &Handle,
) -> Result<(), String> {
    let len = resume.len;
    handle
        .downloaded
        .store(resume.done_bytes(), Ordering::Relaxed);
    let queue = (0..len.div_ceil(CHUNK_BYTES) as usize)
        .filter(|i| !resume.done.contains(i))
        .collect();
    let file = File::options()
        .write(true)
        .open(partial)
        .map_err(|e| format!("Cannot open file: {e}"))?;
    let pool = Pool {
        url,
        file,
        len,
        state_path,
        state: Mutex::new((resume, Instant::now())),
        queue: Mutex::new(queue),
        active: AtomicUsize::new(0),
        target: AtomicUsize::new(1),
        troubled: AtomicBool::new(false),
        failed: AtomicBool::new(false),
        error: Mutex::new(None),
        handle,
    };
    let mut tuner = Tuner::new(handle.downloaded.load(Ordering::Relaxed));

    std::thread::scope(|scope| {
        while !pool.stopped() {
            let active = pool.active.load(Ordering::Acquire);
            let left = pool.queue.lock().len();
            if left == 0 && active == 0 {
                break;
            }
            if pool.troubled.swap(false, Ordering::Relaxed) {
                tuner.back_off(active);
            }
            let target = tuner.target(handle.downloaded.load(Ordering::Relaxed));
            pool.target.store(target, Ordering::Relaxed);
            for added in 0..target.saturating_sub(active).min(left) {
                if active + added > 0 && OPEN.load(Ordering::Relaxed) >= MAX_OPEN {
                    break;
                }
                OPEN.fetch_add(1, Ordering::Relaxed);
                pool.active.fetch_add(1, Ordering::AcqRel);
                scope.spawn(|| pool.work());
            }
            handle
                .connections
                .store(pool.active.load(Ordering::Relaxed), Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    handle.connections.store(0, Ordering::Relaxed);

    if pool.file.sync_data().is_ok() {
        let _ = pool.state.lock().0.save(state_path);
    }
    if handle.stop.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    match pool.error.into_inner() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn download_resumable_single(
    url: &str,
    dest: &Path,
    len: u64,
    progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let mut agent = build_agent();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(dest)
        .map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; BUF];
    let mut downloaded: u64 = 0;
    let mut attempt: u32 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let mut req = agent.get(url).set("Accept-Encoding", "identity");
        if downloaded > 0 {
            req = req.set("Range", &format!("bytes={downloaded}-"));
        }
        let resp = match req.call() {
            Ok(r) => r,
            Err(e) => {
                let failure = Failure::from(e);
                attempt += 1;
                if !failure.temporary() || attempt > MAX_CHUNK_RETRIES {
                    return Err(lost(downloaded, failure));
                }
                agent = build_agent();
                sleep_backoff(attempt, || cancel.load(Ordering::Relaxed));
                continue;
            }
        };
        let status = resp.status();
        if !(200..300).contains(&status) {
            attempt += 1;
            if attempt > MAX_CHUNK_RETRIES {
                return Err(format!("HTTP {status} from download host"));
            }
            agent = build_agent();
            sleep_backoff(attempt, || cancel.load(Ordering::Relaxed));
            continue;
        }
        if status == 200 && downloaded > 0 {
            downloaded = 0;
            progress.store(0, Ordering::Relaxed);
            file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
            file.set_len(0).map_err(|e| e.to_string())?;
        }

        let mut reader = resp.into_reader();
        let mut interrupted = false;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    downloaded += n as u64;
                    progress.store(downloaded, Ordering::Relaxed);
                    throttle(n, || cancel.load(Ordering::Relaxed));
                    attempt = 0;
                }
                Err(_) => {
                    interrupted = true;
                    break;
                }
            }
        }

        if !interrupted && (len == 0 || downloaded >= len) {
            break;
        }
        attempt += 1;
        if attempt > MAX_CHUNK_RETRIES {
            return Err(lost(downloaded, Failure::Offline));
        }
        agent = build_agent();
        sleep_backoff(attempt, || cancel.load(Ordering::Relaxed));
    }

    file.flush().map_err(|e| e.to_string())
}

fn sleep_backoff(attempt: u32, stopped: impl Fn() -> bool) {
    let ms = (attempt as u64 * 1500).min(10_000);
    let steps = (ms / 150).max(1);
    for _ in 0..steps {
        if stopped() {
            return;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    fn serve(
        data: Arc<Vec<u8>>,
        sha: String,
        cut_off: Arc<AtomicBool>,
        served: Arc<AtomicU64>,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (data, sha) = (data.clone(), sha.clone());
                let (cut_off, served) = (cut_off.clone(), served.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream);
                    let mut request = String::new();
                    let mut range = None;
                    reader.read_line(&mut request).ok();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        let lower = line.to_ascii_lowercase();
                        if let Some(v) = lower.strip_prefix("range: bytes=") {
                            let (a, b) = v.trim().split_once('-').unwrap();
                            range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().ok()));
                        }
                    }
                    let head = request.starts_with("HEAD");
                    let mut out = reader.into_inner();
                    let (status, from, to) = match range {
                        Some((a, b)) => ("206 Partial Content", a, b.unwrap_or(data.len() - 1) + 1),
                        None => ("200 OK", 0, data.len()),
                    };
                    if cut_off.load(Ordering::Relaxed) && from >= 2 * CHUNK_BYTES as usize {
                        let _ = out.write_all(
                            b"HTTP/1.1 503 Down\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                        return;
                    }
                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\n\
                         X-Linked-Etag: \"{sha}\"\r\nX-Linked-Size: {}\r\nConnection: close\r\n\r\n",
                        to - from,
                        to - 1,
                        data.len(),
                        data.len()
                    );
                    let _ = out.write_all(header.as_bytes());
                    if !head {
                        served.fetch_add((to - from) as u64, Ordering::Relaxed);
                        let _ = out.write_all(&data[from..to]);
                    }
                });
            }
        });
        url
    }

    fn sample() -> Arc<Vec<u8>> {
        Arc::new((0..5 * MB as usize).map(|i| (i % 251) as u8).collect())
    }

    fn digest(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn fetch(url: &str, dir: &Path) -> Result<PathBuf, String> {
        download_to(
            url,
            None,
            &dir.join("model.gguf"),
            &dir.join("model.gguf.partial"),
            &Handle::default(),
        )
    }

    #[test]
    fn resumes_after_a_failure_and_verifies() {
        let dir = TempDir::new();
        let data = sample();
        let cut_off = Arc::new(AtomicBool::new(true));
        let served = Arc::new(AtomicU64::new(0));
        let url = serve(data.clone(), digest(&data), cut_off.clone(), served.clone());

        assert!(fetch(&url, dir.path()).unwrap_err().contains("resume"));
        assert!(dir.path().join("model.gguf.partial.json").exists());

        cut_off.store(false, Ordering::Relaxed);
        served.store(0, Ordering::Relaxed);
        let path = fetch(&url, dir.path()).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), *data);
        assert!(
            served.load(Ordering::Relaxed) < data.len() as u64,
            "should not refetch everything"
        );
        assert!(!dir.path().join("model.gguf.partial.json").exists());
    }

    #[test]
    fn rejects_a_file_with_the_wrong_checksum() {
        let dir = TempDir::new();
        let url = serve(
            sample(),
            digest(b"something else"),
            Arc::default(),
            Arc::default(),
        );
        assert!(fetch(&url, dir.path()).unwrap_err().contains("Checksum"));
        assert!(!dir.path().join("model.gguf").exists());
        assert!(!dir.path().join("model.gguf.partial").exists());
    }
}
