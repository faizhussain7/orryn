use std::path::Path;
use std::process::Command;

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

pub(super) fn shell(command: &str) -> Command {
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
        if let Ok(path) = std::env::join_paths(crate::mcp::program_folders()) {
            shell.env("PATH", path);
        }
        shell
    }
}

pub fn shortened(text: &str, how: &str) -> String {
    let count = text.chars().count();
    if count <= SHOWN * 2 {
        return text.to_string();
    }
    let start: String = text.chars().take(SHOWN).collect();
    let end: String = text.chars().skip(count - SHOWN).collect();
    format!(
        "{start}\n[{} characters left out{how}]\n{end}",
        count - SHOWN * 2
    )
}

const RISKY: &[&str] = &[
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
    "truncate",
    "delete",
    "send",
];

const WRAPS: &[&str] = &[
    "sudo",
    "doas",
    "su",
    "runas",
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "fish",
    "cmd",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "perl",
    "ruby",
    "node",
    "deno",
    "bun",
    "php",
    "lua",
    "osascript",
    "swift",
    "awk",
    "source",
    ".",
    "npx",
    "env",
    "exec",
    "command",
    "builtin",
    "nohup",
    "time",
    "nice",
    "xargs",
    "find",
    "toybox",
    "busybox",
    "start",
    "start-process",
    "foreach-object",
    "where-object",
    "then",
    "do",
    "else",
    "elif",
    "if",
    "while",
    "until",
    "for",
    "case",
];

const CODE: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "fish",
    "cmd",
    "powershell",
    "pwsh",
    "python",
    "python3",
    "perl",
    "ruby",
    "node",
    "deno",
    "bun",
    "php",
    "lua",
    "osascript",
    "swift",
    "source",
    ".",
    "npx",
    "npm",
    "pip",
    "pip3",
    "brew",
    "make",
    "open",
    "start",
    "start-process",
    "am",
    "pm",
];

fn words(command: &str) -> Vec<String> {
    command
        .to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn heads(command: &str) -> Vec<String> {
    command
        .to_lowercase()
        .split(['|', ';', '&', '\n', '(', ')', '{', '}'])
        .filter_map(|part| {
            let plain = |word: &&str| {
                let name = word.split('=').next().unwrap_or_default();
                name.len() == word.len() || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
            };
            let head = part.split_whitespace().find(plain)?;
            let name = head.rsplit(['/', '\\']).next().unwrap_or(head);
            Some(name.trim_end_matches(".exe").to_string())
        })
        .collect()
}

fn hides(command: &str, heads: &[String]) -> bool {
    command.contains(['$', '`'])
        || heads.iter().any(|head| {
            WRAPS.contains(&head.as_str())
                || !head
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_.".contains(c))
        })
}

pub fn risky(command: &str) -> bool {
    let (heads, words) = (heads(command), words(command));
    let any = |found: &[String]| found.iter().any(|word| RISKY.contains(&word.as_str()));
    let git = heads.iter().any(|head| head == "git")
        && words
            .iter()
            .any(|word| matches!(word.as_str(), "push" | "reset" | "clean" | "restore"));
    git || any(&heads)
        || words
            .iter()
            .any(|word| word == "-delete" || word == "-encodedcommand")
        || hides(command, &heads) && any(&words)
}

pub fn only_uses(command: &str, programs: &[&str]) -> bool {
    let heads = heads(command);
    !command.contains(['$', '`', '<', '>'])
        && heads.iter().any(|head| programs.contains(&head.as_str()))
        && heads.iter().all(|head| head == "cd" || programs.contains(&head.as_str()))
}

pub fn uses_apps(command: &str) -> bool {
    only_uses(command, &["open", "osascript", "shortcuts", "echo", "sleep"])
}

pub fn runs_code(command: &str) -> bool {
    let heads = heads(command);
    hides(command, &heads)
        || heads.iter().any(|head| CODE.contains(&head.as_str()))
        || command
            .split_whitespace()
            .any(|word| word.starts_with("./") || word.starts_with(".\\"))
}

pub fn ruins(command: &str) -> bool {
    const WIPES: &[&str] = &[
        "mkfs",
        "format",
        "format-volume",
        "clear-disk",
        "diskpart",
        "diskutil",
        "dd",
    ];
    const DELETES: &[&str] = &[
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
        "-delete",
        "delete",
    ];
    const MAIN: &[&str] = &[
        "",
        ".",
        "..",
        "*",
        "~",
        "$home",
        "${home}",
        "$env:userprofile",
        "%userprofile%",
        "desktop",
        "documents",
        "downloads",
        "pictures",
        "movies",
        "music",
        "videos",
        "library",
        "applications",
        "dcim",
        "android",
        "onedrive",
    ];
    const ROOTS: &[&str] = &[
        "~/",
        "$home/",
        "${home}/",
        "$env:userprofile/",
        "%userprofile%/",
        "/storage/emulated/0/",
        "/storage/emulated/0",
        "/sdcard/",
        "/sdcard",
    ];
    let (heads, words) = (heads(command), words(command));
    let hidden = hides(command, &heads);
    let has = |list: &[&str]| {
        heads.iter().any(|word| list.contains(&word.as_str()))
            || hidden && words.iter().any(|word| list.contains(&word.as_str()))
    };
    if has(WIPES) {
        return true;
    }
    if !has(DELETES) && !words.iter().any(|word| word == "-delete") {
        return false;
    }
    let home = crate::files::home()
        .map(|home| home.to_string_lossy().to_lowercase().replace('\\', "/"))
        .unwrap_or_default();
    command
        .to_lowercase()
        .replace('\\', "/")
        .split(|c: char| c.is_whitespace() || "'\"();|&`".contains(c))
        .filter(|word| !word.is_empty())
        .any(|word| {
            let path = word.trim_end_matches("/*").trim_end_matches('/');
            let inside = if !home.is_empty() && path.starts_with(&home) {
                path[home.len()..].trim_start_matches('/')
            } else {
                ROOTS
                    .iter()
                    .find_map(|root| path.strip_prefix(root))
                    .unwrap_or(path)
            };
            let drive = path.len() == 2 && path.ends_with(':');
            let shallow = path.starts_with('/') && path.matches('/').count() <= 2;
            drive || MAIN.contains(&inside) || shallow && !path.starts_with("/tmp/")
        })
}

pub fn missing(command: &str, folder: &Path) -> Option<String> {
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
        .map(|name| name.strip_prefix("~/").map_or_else(|| folder.join(name), |name| home.join(name)))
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

pub fn linux_only(text: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::{risky, ruins, runs_code};

    #[test]
    fn plain_work_is_not_taken_for_a_risky_command() {
        for command in [
            "mkdir -p notes && echo hello > notes/format.txt",
            "cat ~/security/delete-me.txt | grep send",
            "date +%Y",
            "cp a.txt b.txt; ls",
            "git status",
        ] {
            assert!(!risky(command), "{command}");
        }
    }

    #[test]
    fn risky_commands_are_found_wherever_they_hide() {
        for command in [
            "rm notes.txt",
            "ls; /bin/rm notes.txt",
            "A=1 rm notes.txt",
            "\\rm notes.txt",
            "if true; then rm notes.txt; fi",
            "bash -c 'rm notes.txt'",
            "x=rm; $x notes.txt",
            "find . -name a -exec rm {} +",
            "ls | xargs rm",
            ">out rm notes.txt",
            "'rm' notes.txt",
            "git push",
            "curl https://a.com",
        ] {
            assert!(risky(command), "{command}");
        }
        assert!(runs_code("python3 a.py") && runs_code("./a") && !runs_code("mkdir a"));
    }

    #[test]
    fn only_a_wipe_still_asks_in_full_auto() {
        for command in [
            "rm -rf /",
            "rm -rf ~",
            "rm -rf ~/*",
            "rm -rf ~/Documents/",
            "rm -rf *",
            "rm -rf \"$HOME\"",
            "sudo rm -rf /System",
            "find ~ -delete",
            "cd ~ && rm -rf Downloads",
            "diskutil eraseDisk APFS a disk2",
            "bash -c 'rm -rf ~'",
        ] {
            assert!(ruins(command), "{command}");
        }
        for command in [
            "rm notes.txt",
            "rm -rf ~/Documents/old/build",
            "rm -rf /tmp/work",
            "ls ~",
            "curl https://a.com",
        ] {
            assert!(!ruins(command), "{command}");
        }
    }
}
