use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::device::human_bytes;
use crate::models::{ModelId, ModelInfo, safe_filename};
use crate::net::{self, Failure, LOST};
use crate::paths;

const WORKERS: usize = 4;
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

#[derive(serde::Serialize, serde::Deserialize)]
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

pub fn download_model(
    model: &ModelInfo,
    progress: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    waiting: &AtomicBool,
) -> Result<PathBuf, String> {
    let dest = crate::models::local_path(model);
    let partial = paths::models_dir().join(format!("{}.partial", safe_filename(&model.filename)));
    let mut rounds = 0;
    loop {
        waiting.store(false, Ordering::Relaxed);
        let result = download_to(
            &model.url,
            model.size_bytes,
            &dest,
            &partial,
            progress.clone(),
            total.clone(),
            cancel.clone(),
        );
        match result {
            Err(err) if err.starts_with(LOST) && rounds < WAIT_ROUNDS => rounds += 1,
            other => return other,
        }
        waiting.store(true, Ordering::Relaxed);
        for _ in 0..WAIT_STEPS {
            if cancel.load(Ordering::Relaxed) {
                let _ = std::fs::remove_file(&partial);
                let mut state = partial.as_os_str().to_os_string();
                state.push(".json");
                let _ = std::fs::remove_file(state);
                return Err("Cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

fn download_to(
    url: &str,
    size_hint: Option<u64>,
    dest: &Path,
    partial: &Path,
    progress: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
) -> Result<PathBuf, String> {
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

    let state_path = {
        let mut name = partial.as_os_str().to_os_string();
        name.push(".json");
        PathBuf::from(name)
    };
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
        discard();
        return Err("Cancelled".into());
    }

    let expected_sha = resume.sha256.clone().or(sha256);
    let result = if ranged {
        resume.save(&state_path)?;
        download_chunked_parallel(
            url,
            partial,
            &state_path,
            resume,
            progress.clone(),
            cancel.clone(),
        )
    } else {
        download_resumable_single(url, partial, len, progress.clone(), cancel.clone())
    };

    if cancel.load(Ordering::Relaxed) {
        discard();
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
        let actual = file_sha256(partial, &cancel)?;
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
    if let Ok(resp) = agent.head(url).call()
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

fn download_chunked_parallel(
    url: &str,
    dest: &Path,
    state_path: &Path,
    resume: Resume,
    progress: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let len = resume.len;
    progress.store(resume.done_bytes(), Ordering::Relaxed);
    let pending: Vec<usize> = (0..len.div_ceil(CHUNK_BYTES) as usize)
        .filter(|i| !resume.done.contains(i))
        .collect();
    let total_chunks = pending.len();
    let pending = &pending;
    let resume = parking_lot::Mutex::new(resume);
    let resume = &resume;
    let next_chunk = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicBool::new(false));
    let error_slot = Arc::new(parking_lot::Mutex::new(None::<String>));
    let worker_count = WORKERS.min(total_chunks.max(1));

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            let url = url.to_string();
            let dest = dest.to_path_buf();
            let next_chunk = next_chunk.clone();
            let failed = failed.clone();
            let error_slot = error_slot.clone();
            let progress = progress.clone();
            let cancel = cancel.clone();

            scope.spawn(move || {
                let mut agent = build_agent();
                let mut file = match std::fs::OpenOptions::new().write(true).open(&dest) {
                    Ok(f) => f,
                    Err(e) => {
                        failed.store(true, Ordering::Relaxed);
                        let mut slot = error_slot.lock();
                        if slot.is_none() {
                            *slot = Some(format!("Cannot open file: {e}"));
                        }
                        return;
                    }
                };
                let mut buf = vec![0u8; BUF];

                loop {
                    if cancel.load(Ordering::Relaxed) || failed.load(Ordering::Relaxed) {
                        break;
                    }
                    let slot = next_chunk.fetch_add(1, Ordering::Relaxed);
                    let Some(&idx) = pending.get(slot) else {
                        break;
                    };
                    let start = idx as u64 * CHUNK_BYTES;
                    let end = (start + CHUNK_BYTES - 1).min(len - 1);

                    if let Err(err) = download_chunk_with_retries(
                        &mut agent, &url, &mut file, &mut buf, start, end, &progress, &cancel,
                        &failed,
                    ) {
                        failed.store(true, Ordering::Relaxed);
                        let mut slot = error_slot.lock();
                        if slot.is_none() {
                            *slot = Some(err);
                        }
                        break;
                    }
                    if file.sync_data().is_ok() {
                        let mut state = resume.lock();
                        state.done.insert(idx);
                        let _ = state.save(state_path);
                    }
                }
                let _ = file.flush();
            });
        }
    });

    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if let Some(err) = error_slot.lock().clone() {
        return Err(err);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn download_chunk_with_retries(
    agent: &mut ureq::Agent,
    url: &str,
    file: &mut std::fs::File,
    buf: &mut [u8],
    start: u64,
    end: u64,
    progress: &Arc<AtomicU64>,
    cancel: &Arc<AtomicBool>,
    failed: &Arc<AtomicBool>,
) -> Result<(), String> {
    let expected = end - start + 1;
    let mut got: u64 = 0;
    let mut attempt: u32 = 0;

    while got < expected {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        if failed.load(Ordering::Relaxed) {
            return Err("Stopped".into());
        }

        let cur_start = start + got;
        let range = format!("bytes={cur_start}-{end}");
        let req_res = agent.get(url).set("Range", &range).call();

        let resp = match req_res {
            Ok(r) => r,
            Err(e) => {
                let failure = Failure::from(e);
                attempt += 1;
                if !failure.temporary() || attempt > MAX_CHUNK_RETRIES {
                    return Err(lost(cur_start, failure));
                }
                *agent = build_agent();
                sleep_backoff(attempt, cancel);
                continue;
            }
        };

        let status = resp.status();
        if status != 206 && !(status == 200 && cur_start == 0) {
            attempt += 1;
            if attempt > MAX_CHUNK_RETRIES {
                return Err(format!("HTTP {status} for range {range}"));
            }
            *agent = build_agent();
            sleep_backoff(attempt, cancel);
            continue;
        }

        if let Err(e) = file.seek(SeekFrom::Start(cur_start)) {
            return Err(format!("Seek failed: {e}"));
        }

        let mut reader = resp.into_reader();
        let mut read_failed = false;

        while got < expected {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".into());
            }
            if failed.load(Ordering::Relaxed) {
                return Err("Stopped".into());
            }
            let remain = (expected - got) as usize;
            let want = remain.min(buf.len());
            match reader.read(&mut buf[..want]) {
                Ok(0) => {
                    read_failed = true;
                    break;
                }
                Ok(n) => {
                    file.write_all(&buf[..n])
                        .map_err(|e| format!("Write failed: {e}"))?;
                    got += n as u64;
                    progress.fetch_add(n as u64, Ordering::Relaxed);
                    attempt = 0;
                }
                Err(_) => {
                    read_failed = true;
                    break;
                }
            }
        }

        if got < expected && read_failed {
            attempt += 1;
            if attempt > MAX_CHUNK_RETRIES {
                return Err(lost(start + got, Failure::Offline));
            }
            *agent = build_agent();
            sleep_backoff(attempt, cancel);
        }
    }

    Ok(())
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
        let mut req = agent.get(url);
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
                sleep_backoff(attempt, &cancel);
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
            sleep_backoff(attempt, &cancel);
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
        sleep_backoff(attempt, &cancel);
    }

    file.flush().map_err(|e| e.to_string())
}

fn sleep_backoff(attempt: u32, cancel: &Arc<AtomicBool>) {
    let ms = (attempt as u64 * 1500).min(10_000);
    let steps = (ms / 150).max(1);
    for _ in 0..steps {
        if cancel.load(Ordering::Relaxed) {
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
            Arc::default(),
            Arc::default(),
            Arc::default(),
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
