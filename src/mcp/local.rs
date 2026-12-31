use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};

use super::wire::{self, Can, Era, MODERN, OLDER};
use super::{Fault, Link};

const QUIET: Duration = Duration::from_secs(8);
const START: Duration = Duration::from_secs(150);
const LONGEST: Duration = Duration::from_secs(300);
const BEAT: Duration = Duration::from_millis(150);
const GRACE: Duration = Duration::from_secs(2);
const LONGEST_LINE: u64 = 12 * 1024 * 1024;
const KEPT_WORDS: usize = 600;

type Waiting = Arc<Mutex<HashMap<u64, Sender<Value>>>>;

pub struct Local {
    child: Arc<Mutex<Child>>,
    input: Arc<Mutex<Option<ChildStdin>>>,
    waiting: Waiting,
    dead: Arc<AtomicBool>,
    last: Arc<Mutex<String>>,
    modern: bool,
    can: Can,
    next: AtomicU64,
}

#[cfg(target_os = "windows")]
const ENDINGS: &[&str] = &[".exe", ".cmd", ".bat", ".com"];
#[cfg(not(target_os = "windows"))]
const ENDINGS: &[&str] = &[""];

static FOLDERS: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let mut folders: Vec<PathBuf> = login_path().map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
    folders.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    if let Some(home) = dirs::home_dir() {
        folders.extend([".local/bin", ".cargo/bin", ".bun/bin", ".deno/bin"].map(|part| home.join(part)));
    }
    if cfg!(target_os = "macos") {
        folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    let mut known = std::collections::HashSet::new();
    folders.retain(|folder| folder.is_absolute() && known.insert(folder.clone()));
    folders
});

#[cfg(target_os = "windows")]
fn login_path() -> Option<String> {
    None
}

#[cfg(not(target_os = "windows"))]
fn login_path() -> Option<String> {
    const MARK: &str = "orryn-path:";
    const PATIENCE: Duration = Duration::from_secs(6);
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| shell.ends_with("/zsh") || shell.ends_with("/bash"))
        .unwrap_or_else(|| "/bin/zsh".into());
    let mut child = Command::new(shell)
        .args(["-lic", &format!("printf '\\n{MARK}%s\\n' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut output = child.stdout.take()?;
    let (send, read) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = output.read_to_string(&mut text);
        let _ = send.send(text);
    });
    let text = read.recv_timeout(PATIENCE).ok();
    let _ = child.kill();
    let _ = child.wait();
    text?.lines().find_map(|line| line.strip_prefix(MARK)).map(str::to_string)
}

fn at_home(text: &str) -> PathBuf {
    match (text.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    }
}

pub fn find(command: &str) -> Option<PathBuf> {
    let written = at_home(command);
    let endings = if written.extension().is_some() { &[""][..] } else { ENDINGS };
    let named = |base: &Path| {
        endings
            .iter()
            .map(|ending| {
                let mut path = base.as_os_str().to_os_string();
                path.push(ending);
                PathBuf::from(path)
            })
            .find(|path| path.is_file())
    };
    if written.components().count() > 1 {
        return named(&written);
    }
    FOLDERS.iter().find_map(|folder| named(&folder.join(&written)))
}

pub fn folders() -> &'static [PathBuf] {
    &FOLDERS
}

fn missing(command: &str) -> String {
    let needs = match command {
        "npx" | "node" | "npm" => "Install Node.js from nodejs.org",
        "uvx" | "uv" => "Install uv from docs.astral.sh/uv",
        "docker" => "Install Docker",
        "python" | "python3" => "Install Python from python.org",
        _ => "Install it or write its full path",
    };
    format!("{command} is not on this computer. {needs}, then try again")
}

impl Local {
    pub fn open(
        command: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
        stop: &AtomicBool,
    ) -> Result<Self, Fault> {
        let program = find(command).ok_or_else(|| Fault::Said(missing(command)))?;
        let mut run = Command::new(program);
        run.args(args.iter().map(|arg| at_home(arg)))
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Ok(path) = std::env::join_paths(FOLDERS.iter()) {
            run.env("PATH", path);
        }
        if let Some(home) = dirs::home_dir() {
            run.current_dir(home);
        }
        let mut child = crate::platform::without_console(&mut run)
            .spawn()
            .map_err(|error| Fault::Said(format!("{command} could not start: {error}")))?;
        let (input, output, errors) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let mut link = Self {
            child: Arc::new(Mutex::new(child)),
            input: Arc::new(Mutex::new(input)),
            waiting: Waiting::default(),
            dead: Arc::default(),
            last: Arc::default(),
            modern: true,
            can: Can::default(),
            next: AtomicU64::new(1),
        };
        link.listen(output);
        link.overhear(errors);
        (link.modern, link.can) = link.greet(stop)?;
        Ok(link)
    }

    fn listen(&self, output: Option<impl Read + Send + 'static>) {
        let (waiting, dead, input) = (self.waiting.clone(), self.dead.clone(), self.input.clone());
        std::thread::spawn(move || {
            let mut from = BufReader::new(output.into_iter().fold(Box::new(std::io::empty()) as Box<dyn Read + Send>, |_, one| Box::new(one)));
            let mut line = Vec::new();
            loop {
                line.clear();
                match (&mut from).take(LONGEST_LINE).read_until(b'\n', &mut line) {
                    Ok(1..) => {}
                    _ => break,
                }
                let Ok(message) = serde_json::from_slice::<Value>(&line) else {
                    continue;
                };
                if message.get("method").is_none() {
                    let id = message["id"].as_u64().or_else(|| message["id"].as_str()?.parse().ok());
                    if let Some(asker) = id.and_then(|id| waiting.lock().remove(&id)) {
                        let _ = asker.send(message);
                    }
                } else if let Some(reply) = wire::reply_to(&message) {
                    let _ = write(&input, &reply);
                }
            }
            dead.store(true, Ordering::Release);
            waiting.lock().clear();
        });
    }

    fn overhear(&self, errors: Option<impl Read + Send + 'static>) {
        let last = self.last.clone();
        std::thread::spawn(move || {
            for line in errors.into_iter().flat_map(|errors| BufReader::new(errors).lines()).map_while(Result::ok) {
                let mut last = last.lock();
                last.push_str(line.trim());
                last.push('\n');
                let long = last.len().saturating_sub(KEPT_WORDS * 4);
                if let Some(at) = last[..].char_indices().map(|(at, _)| at).find(|at| *at >= long).filter(|_| long > 0) {
                    last.drain(..at);
                }
            }
        });
    }

    fn died(&self) -> Fault {
        std::thread::sleep(BEAT);
        let last = self.last.lock();
        let words = wire::plain(&last, usize::MAX);
        let start = words.chars().count().saturating_sub(KEPT_WORDS);
        let words: String = words.chars().skip(start).collect();
        Fault::Said(if words.is_empty() {
            "The program stopped before it answered".into()
        } else {
            format!("The program stopped. It said: {words}")
        })
    }

    fn start(&self, body: &Value, id: u64) -> Result<Receiver<Value>, Fault> {
        let (send, read) = mpsc::channel();
        self.waiting.lock().insert(id, send);
        if self.dead.load(Ordering::Acquire) || write(&self.input, body).is_err() {
            self.waiting.lock().remove(&id);
            return Err(Fault::Gone);
        }
        Ok(read)
    }

    fn greet(&self, stop: &AtomicBool) -> Result<(bool, Can), Fault> {
        let id = self.id();
        let asked = self.start(&wire::request(id, "server/discover", json!({}), MODERN), id).map_err(|_| self.died())?;
        let begun = Instant::now();
        let mut hello: Option<Receiver<Value>> = None;
        let mut silent = false;
        while begun.elapsed() < START {
            if stop.load(Ordering::Relaxed) {
                return Err(Fault::Stopped);
            }
            if !silent {
                match asked.recv_timeout(BEAT) {
                    Ok(message) => {
                        let discovered = wire::result(&message);
                        let can = discovered.as_ref().map(Can::new).unwrap_or_default();
                        match wire::era(discovered)? {
                            Era::Modern => return Ok((true, can)),
                            Era::Older => silent = true,
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return Err(self.died()),
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
            if hello.is_none() && (silent || begun.elapsed() > QUIET) {
                let id = self.id();
                hello = Some(self.start(&wire::hello(id), id).map_err(|_| self.died())?);
            }
            match hello.as_ref().map(|hello| hello.recv_timeout(BEAT)) {
                Some(Ok(message)) => match wire::result(&message) {
                    Ok(welcome) => {
                        wire::agreed(&welcome)?;
                        write(&self.input, &wire::notice("notifications/initialized", json!({}))).map_err(|_| self.died())?;
                        return Ok((false, Can::older(&welcome)));
                    }
                    Err(fault) if silent => return Err(fault),
                    Err(_) => {}
                },
                Some(Err(RecvTimeoutError::Disconnected)) if silent => return Err(self.died()),
                _ => {}
            }
        }
        Err(Fault::Said("The program started but did not answer".into()))
    }

    fn id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }
}

fn write(input: &Mutex<Option<ChildStdin>>, message: &Value) -> std::io::Result<()> {
    let mut input = input.lock();
    let Some(input) = input.as_mut() else {
        return Err(std::io::ErrorKind::BrokenPipe.into());
    };
    input.write_all(format!("{message}\n").as_bytes())?;
    input.flush()
}

impl Link for Local {
    fn ask(
        &self,
        method: &str,
        params: Value,
        _: &[(String, String)],
        stop: &AtomicBool,
    ) -> Result<Value, Fault> {
        let id = self.id();
        let version = if self.modern { MODERN } else { OLDER[0] };
        let read = self.start(&wire::request(id, method, params, version), id)?;
        let begun = Instant::now();
        loop {
            match read.recv_timeout(BEAT) {
                Ok(message) => return wire::result(&message),
                Err(RecvTimeoutError::Disconnected) => return Err(self.died()),
                Err(RecvTimeoutError::Timeout) => {}
            }
            let stopped = stop.load(Ordering::Relaxed);
            if stopped || begun.elapsed() > LONGEST {
                self.waiting.lock().remove(&id);
                let _ = write(&self.input, &wire::notice("notifications/cancelled", json!({ "requestId": id })));
                return Err(if stopped { Fault::Stopped } else { Fault::Said("The program took too long to answer".into()) });
            }
        }
    }

    fn can(&self) -> Can {
        self.can
    }

    fn mirrors(&self) -> bool {
        false
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        self.input.lock().take();
        let child = self.child.clone();
        std::thread::spawn(move || {
            let begun = Instant::now();
            while begun.elapsed() < GRACE {
                if !matches!(child.lock().try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(BEAT);
            }
            let mut child = child.lock();
            let _ = child.kill();
            let _ = child.wait();
        });
    }
}
