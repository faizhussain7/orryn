use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

const RUN_TIME: Duration = Duration::from_secs(120);
const KEPT: usize = 1 << 20;
const SHOWN: usize = if cfg!(target_os = "android") {
    2_000
} else {
    5_000
};

#[cfg(target_os = "windows")]
const LOOKS: &[&str] = &[
    "dir",
    "ls",
    "get-childitem",
    "get-process",
    "get-service",
    "get-date",
    "get-volume",
    "get-psdrive",
    "get-computerinfo",
    "get-location",
    "get-item",
    "get-hotfix",
    "get-netipaddress",
    "get-netadapter",
    "get-startapps",
    "test-path",
    "whoami",
];
#[cfg(not(target_os = "windows"))]
const LOOKS: &[&str] = &[
    "ls", "pwd", "whoami", "id", "uname", "uptime", "df", "du", "wc", "stat", "ps", "cal",
    "sw_vers", "mdls", "mdfind", "vm_stat", "getprop",
];

const SIFTS: &[&str] = &["head", "tail", "sort-object", "select-object"];

pub fn only_looks(command: &str) -> bool {
    let mut parts = command.split('|');
    let first = parts.next().unwrap_or_default();
    looks_with(first, LOOKS) && parts.all(|part| looks_with(part, SIFTS))
}

fn looks_with(command: &str, allowed: &[&str]) -> bool {
    let first = command.split_whitespace().next().unwrap_or_default();
    allowed.contains(&first.to_lowercase().as_str())
        && !command.contains("//")
        && !(cfg!(target_os = "windows") && command.to_lowercase().contains(" -c"))
        && !command.contains("\\\\")
        && command.chars().all(|c| {
            c.is_alphanumeric()
                || " -_./~*:,'\"".contains(c)
                || (cfg!(target_os = "windows") && c == '\\')
        })
}

fn shell(command: &str) -> Command {
    #[cfg(target_os = "windows")]
    {
        super::windows::powershell(command)
    }
    #[cfg(target_os = "android")]
    {
        let mut shell = Command::new("/system/bin/sh");
        shell.args(["-c", command]);
        shell
    }
    #[cfg(target_os = "macos")]
    {
        let mut shell = Command::new("/bin/zsh");
        shell.args(["-lc", command]).env("LC_CTYPE", "UTF-8");
        shell
    }
}

#[derive(Default)]
struct Output {
    bytes: Mutex<Vec<u8>>,
    done: AtomicBool,
}

fn gather(stream: Option<impl Read + Send + 'static>) -> Arc<Output> {
    let output: Arc<Output> = Arc::default();
    let shared = output.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        if let Some(mut stream) = stream {
            while let Ok(size @ 1..) = stream.read(&mut chunk) {
                let mut bytes = shared.bytes.lock();
                bytes.extend_from_slice(&chunk[..size]);
                if bytes.len() > KEPT {
                    bytes.drain(KEPT / 4..KEPT / 2);
                }
            }
        }
        shared.done.store(true, Ordering::Release);
    });
    output
}

fn shortened(text: &str) -> String {
    let count = text.chars().count();
    if count <= SHOWN * 2 {
        return text.to_string();
    }
    let start: String = text.chars().take(SHOWN).collect();
    let end: String = text.chars().skip(count - SHOWN).collect();
    format!(
        "{start}\n[{} characters left out]\n{end}",
        count - SHOWN * 2
    )
}

pub fn risky(command: &str) -> bool {
    const ASK: &[&str] = &[
        "rm",
        "rmdir",
        "unlink",
        "shred",
        "srm",
        "del",
        "erase",
        "rd",
        "remove-item",
        "ri",
        "clear-content",
        "clear-recyclebin",
        "sudo",
        "su",
        "doas",
        "runas",
        "dd",
        "mkfs",
        "format",
        "format-volume",
        "clear-disk",
        "diskutil",
        "diskpart",
        "shutdown",
        "reboot",
        "halt",
        "stop-computer",
        "restart-computer",
        "kill",
        "killall",
        "pkill",
        "stop-process",
        "taskkill",
        "chmod",
        "chown",
        "icacls",
        "launchctl",
        "crontab",
        "schtasks",
        "csrutil",
        "spctl",
        "security",
        "reg",
        "set-executionpolicy",
        "eval",
        "invoke-expression",
        "iex",
        "curl",
        "wget",
        "nc",
        "ssh",
        "scp",
        "sftp",
        "rsync",
        "ftp",
        "telnet",
        "invoke-webrequest",
        "iwr",
        "irm",
        "invoke-restmethod",
        "start-bitstransfer",
        "-delete",
        "-encodedcommand",
    ];
    command
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .any(|word| ASK.contains(&word))
}

fn missing(command: &str) -> Option<String> {
    const SPECIAL: &[char] = &[
        '|', ';', '&', '$', '`', '*', '?', '[', '{', '\\', '\'', '"', '<', '>', '\n',
    ];
    let mut words = command.split_whitespace();
    if command.contains(SPECIAL) || !matches!(words.next(), Some("rm" | "rmdir")) {
        return None;
    }
    let home = crate::files::home()?;
    let gone = words
        .filter(|word| !word.starts_with('-'))
        .map(|name| home.join(name.strip_prefix("~/").unwrap_or(name)))
        .find(|path| path.symlink_metadata().is_err())?;
    let parts: Vec<_> = gone.iter().skip(1).collect();
    let near = (0..parts.len())
        .map(|from| home.join(parts[from..].iter().collect::<std::path::PathBuf>()))
        .find(|path| path.exists());
    let advice = near.map_or_else(
        || "Look for the right path first.".to_string(),
        |path| format!("Did you mean {}?", path.display()),
    );
    Some(format!(
        "Nothing was deleted, because {} does not exist. {advice}",
        gone.display()
    ))
}

fn linux_only(text: &str) -> bool {
    cfg!(target_os = "macos")
        && [
            "illegal option",
            "invalid option",
            "illegal keyword",
            "unrecognized option",
            "illegal time format",
        ]
        .iter()
        .any(|sign| text.contains(sign))
}

pub fn run(command: &str, stop: &AtomicBool) -> Result<String, String> {
    if let Some(problem) = missing(command) {
        return Err(problem);
    }
    let mut process = shell(command);
    if let Some(home) = crate::files::home().filter(|home| std::fs::read_dir(home).is_ok()) {
        process.current_dir(home);
    }
    let mut child = process
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("The command could not start: {e}"))?;
    let (output, errors) = (gather(child.stdout.take()), gather(child.stderr.take()));
    let started = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break "finished".to_string(),
            Ok(Some(status)) => break format!("failed ({status})"),
            Ok(None) if started.elapsed() < RUN_TIME && !stop.load(Ordering::Relaxed) => {
                std::thread::sleep(Duration::from_millis(80));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break if stop.load(Ordering::Relaxed) {
                    "was stopped by the user".to_string()
                } else {
                    "was stopped after two minutes".to_string()
                };
            }
        }
    };
    let mut text = String::new();
    let waited = Instant::now();
    for stream in [output, errors] {
        while !stream.done.load(Ordering::Acquire) && waited.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        text.push_str(&String::from_utf8_lossy(&stream.bytes.lock()));
    }
    let text = shortened(text.trim());
    Ok(if text.is_empty() {
        format!("It {ended} and printed nothing.")
    } else {
        format!(
            "It {ended} and printed:\n```\n{}\n```{}",
            text.replace("```", "'''"),
            if linux_only(&text) {
                "\nThat option is from Linux. Use the BSD form that macOS has."
            } else {
                ""
            }
        )
    })
}
