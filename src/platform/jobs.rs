use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

use super::shell;

const RUNNING: usize = if cfg!(target_os = "android") { 3 } else { 6 };
const KEPT_JOBS: usize = 24;
const KEPT_BYTES: usize = if cfg!(target_os = "android") { 1 << 20 } else { 4 << 20 };
const PIPES: Duration = Duration::from_secs(2);
const LAST_CALL: Duration = Duration::from_secs(2);
const GLANCE: Duration = Duration::from_millis(100);
const REDRAW: Duration = Duration::from_secs(1);
const NOTED: usize = 160;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    Finished,
    Failed(String),
    Stopped,
}

#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    dropped: usize,
}

impl Output {
    fn add(&mut self, piece: &[u8]) {
        self.bytes.extend_from_slice(piece);
        if self.bytes.len() > KEPT_BYTES {
            let quarter = KEPT_BYTES / 4;
            self.bytes.drain(quarter..quarter * 2);
            self.dropped += quarter;
        }
    }

    fn total(&self) -> usize {
        self.bytes.len() + self.dropped
    }

    fn text(&self) -> String {
        if self.dropped == 0 {
            return String::from_utf8_lossy(&self.bytes).into_owned();
        }
        let (start, end) = self.bytes.split_at(KEPT_BYTES / 4);
        let (start, end) = (String::from_utf8_lossy(start), String::from_utf8_lossy(end));
        format!("{start}\n[{} bytes in the middle were not kept]\n{end}", self.dropped)
    }

    fn since(&self, seen: usize) -> String {
        let fresh = self.total().saturating_sub(seen).min(self.bytes.len());
        String::from_utf8_lossy(&self.bytes[self.bytes.len() - fresh..]).into_owned()
    }
}

pub struct Job {
    pub id: u64,
    pub key: String,
    pub command: String,
    process: u32,
    output: Mutex<Output>,
    state: Mutex<State>,
    changed: Condvar,
    open: AtomicUsize,
    told: AtomicUsize,
    stopping: AtomicBool,
    aside: AtomicBool,
}

static JOBS: Mutex<Vec<Arc<Job>>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);
static WAKE: OnceLock<crate::agent::Wake> = OnceLock::new();

pub fn wake_with(wake: crate::agent::Wake) {
    let _ = WAKE.set(wake);
}

fn wake() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

#[cfg(unix)]
fn alone(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn alone(_: &mut Command) {}

#[cfg(unix)]
fn end_group(process: u32, now: bool) {
    let signal = if now { libc::SIGKILL } else { libc::SIGTERM };
    unsafe {
        libc::kill(-(process as i32), signal);
    }
}

#[cfg(windows)]
fn end_group(process: u32, _: bool) {
    let mut end = Command::new("taskkill");
    let _ = super::without_console(&mut end).args(["/T", "/F", "/PID", &process.to_string()]).output();
}

fn follow(job: &Arc<Job>, stream: Option<impl Read + Send + 'static>) {
    let Some(mut stream) = stream else {
        return;
    };
    job.open.fetch_add(1, Ordering::SeqCst);
    let job = job.clone();
    std::thread::spawn(move || {
        let mut piece = [0u8; 8192];
        let mut drawn = Instant::now();
        while let Ok(size @ 1..) = stream.read(&mut piece) {
            job.output.lock().add(&piece[..size]);
            job.changed.notify_all();
            if job.aside.load(Ordering::Relaxed) && drawn.elapsed() > REDRAW {
                drawn = Instant::now();
                wake();
            }
        }
        job.open.fetch_sub(1, Ordering::SeqCst);
        job.changed.notify_all();
    });
}

fn see_out(job: Arc<Job>, mut child: Child) {
    std::thread::spawn(move || {
        let end = child.wait();
        let ended = Instant::now();
        while job.open.load(Ordering::SeqCst) > 0 && ended.elapsed() < PIPES {
            std::thread::sleep(Duration::from_millis(20));
        }
        let state = match end {
            _ if job.stopping.load(Ordering::SeqCst) => State::Stopped,
            Ok(status) if status.success() => State::Finished,
            Ok(status) => State::Failed(status.to_string()),
            Err(problem) => State::Failed(problem.to_string()),
        };
        *job.state.lock() = state;
        job.changed.notify_all();
        wake();
    });
}

pub fn start(command: &str, folder: Option<&Path>) -> Result<Arc<Job>, String> {
    let busy = running();
    if busy.len() >= RUNNING {
        let names: Vec<String> = busy.iter().map(|job| format!("{} ({})", job.id, job.short())).collect();
        return Err(format!(
            "{RUNNING} commands are running already, so this one was not started. Stop one of them first: {}",
            names.join(", ")
        ));
    }
    let mut process = shell::shell(command);
    if let Some(folder) = folder {
        process.current_dir(folder);
    }
    alone(&mut process);
    let mut child = process
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The command could not start: {e}"))?;
    let job = Arc::new(Job {
        id: NEXT.fetch_add(1, Ordering::SeqCst),
        key: uuid::Uuid::new_v4().to_string(),
        command: command.to_string(),
        process: child.id(),
        output: Mutex::default(),
        state: Mutex::new(State::Running),
        changed: Condvar::new(),
        open: AtomicUsize::new(0),
        told: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
        aside: AtomicBool::new(false),
    });
    follow(&job, child.stdout.take());
    follow(&job, child.stderr.take());
    see_out(job.clone(), child);
    let mut jobs = JOBS.lock();
    if jobs.len() >= KEPT_JOBS
        && let Some(oldest) = jobs.iter().position(|job| job.state() != State::Running)
    {
        jobs.remove(oldest);
    }
    jobs.push(job.clone());
    Ok(job)
}

pub fn all() -> Vec<Arc<Job>> {
    JOBS.lock().clone()
}

pub fn running() -> Vec<Arc<Job>> {
    JOBS.lock().iter().filter(|job| job.state() == State::Running).cloned().collect()
}

pub fn find(id: u64) -> Option<Arc<Job>> {
    JOBS.lock().iter().find(|job| job.id == id).cloned()
}

pub fn keyed(key: &str) -> Option<Arc<Job>> {
    JOBS.lock().iter().find(|job| job.key == key).cloned()
}

pub fn stop_all() {
    for job in running() {
        job.stopping.store(true, Ordering::SeqCst);
        end_group(job.process, true);
    }
}

impl Job {
    pub fn state(&self) -> State {
        self.state.lock().clone()
    }

    pub fn short(&self) -> String {
        let line = self.command.split_whitespace().collect::<Vec<_>>().join(" ");
        let start: String = line.chars().take(NOTED / 2).collect();
        if start.len() < line.len() { format!("{start}…") } else { start }
    }

    pub fn text(&self) -> String {
        self.output.lock().text()
    }

    pub fn last_line(&self) -> String {
        let text = {
            let output = self.output.lock();
            output.since(output.total().saturating_sub(NOTED * 16))
        };
        let line = text.lines().rev().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
        line.chars().filter(|c| !c.is_control()).take(NOTED).collect()
    }

    pub fn fresh(&self) -> String {
        let output = self.output.lock();
        let seen = self.told.swap(output.total(), Ordering::SeqCst);
        if seen == 0 { output.text() } else { output.since(seen) }
    }

    pub fn wait(&self, limit: Duration, until: &str, stop: impl Fn() -> bool) {
        let started = Instant::now();
        let until = until.trim().to_lowercase();
        let mut looked = 0;
        let mut there = || {
            let output = self.output.lock();
            if until.is_empty() || output.total() == looked {
                return false;
            }
            let fresh = output.since(looked.saturating_sub(until.len() * 4));
            looked = output.total();
            fresh.to_lowercase().contains(&until)
        };
        while self.state() == State::Running && started.elapsed() < limit && !stop() && !there() {
            let mut state = self.state.lock();
            if *state == State::Running {
                self.changed.wait_for(&mut state, GLANCE);
            }
        }
    }

    pub fn end(self: &Arc<Self>) {
        if self.state() != State::Running || self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        end_group(self.process, false);
        let job = self.clone();
        std::thread::spawn(move || {
            job.wait(LAST_CALL, "", || false);
            if job.state() == State::Running {
                end_group(job.process, true);
            }
        });
    }

    pub fn aside(self: &Arc<Self>) {
        if self.state() != State::Running || self.aside.swap(true, Ordering::SeqCst) {
            return;
        }
        let job = self.clone();
        std::thread::spawn(move || {
            let stop = Arc::new(AtomicBool::new(false));
            let stay = crate::background::stay(&job.short(), "Running a command", "Running", &stop);
            job.wait(Duration::MAX, "", || stop.load(Ordering::Relaxed));
            if stop.load(Ordering::Relaxed) {
                job.end();
            }
            drop(stay);
            let title = match job.state() {
                State::Finished => "A command finished",
                State::Failed(_) => "A command failed",
                State::Running | State::Stopped => return,
            };
            crate::notify::command_ended(title, &job.short(), &job.last_line());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(20);

    #[cfg(unix)]
    #[test]
    fn a_command_goes_on_in_the_background_until_it_is_stopped() {
        let folder = crate::testutil::TempDir::new();
        let job = start("pwd; echo ready; sleep 60; echo never", Some(folder.path())).unwrap();
        job.wait(LONG, "READY", || false);
        assert_eq!(job.state(), State::Running);
        let place = folder.path().file_name().unwrap().to_string_lossy().into_owned();
        assert!(job.fresh().contains(&place));
        assert_eq!(job.fresh(), "");
        assert_eq!(job.last_line(), "ready");
        job.end();
        job.wait(LONG, "", || false);
        assert_eq!(job.state(), State::Stopped);
        assert!(!job.text().contains("never") && find(job.id).is_some() && keyed(&job.key).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn what_a_command_prints_and_how_it_ends_is_kept_in_order() {
        let job = start("echo one; echo two >&2; exit 3", None).unwrap();
        job.wait(LONG, "", || false);
        assert!(matches!(job.state(), State::Failed(_)));
        let text = job.text();
        assert!(text.contains("one") && text.contains("two"), "{text}");
        let stopped = start("sleep 30", None).unwrap();
        stopped.wait(LONG, "", || true);
        assert_eq!(stopped.state(), State::Running);
        stopped.end();
    }

    #[test]
    fn a_huge_output_keeps_its_start_and_its_end() {
        let mut output = Output::default();
        output.add(b"first line\n");
        let block = vec![b'x'; 64 * 1024];
        while output.dropped == 0 {
            output.add(&block);
        }
        output.add(b"last line");
        let text = output.text();
        assert!(text.starts_with("first line") && text.ends_with("last line"));
        assert!(text.contains("were not kept") && output.bytes.len() <= KEPT_BYTES);
        assert_eq!(output.since(output.total() - 9), "last line");
    }
}
