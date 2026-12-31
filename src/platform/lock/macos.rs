use std::path::{Path, PathBuf};
use std::process::Command;

use crate::bounds::Lock;

const DEVICES: &str = r#"(literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty") (literal "/dev/ptmx") (regex #"^/dev/ttys[0-9]+$") (regex #"^/dev/fd/")"#;
const OPEN_ONLY_BY_ROOT: &str = r#"(allow process-exec* (literal "/bin/ps") (literal "/usr/bin/top") (with no-sandbox))"#;

struct Profile {
    text: String,
    places: Vec<PathBuf>,
}

impl Profile {
    fn rule(&mut self, what: &str, places: impl IntoIterator<Item = PathBuf>) {
        let mut named = String::new();
        for place in places {
            named.push_str(&format!(" (subpath (param \"P{}\"))", self.places.len()));
            self.places.push(place);
        }
        if !named.is_empty() {
            self.text.push_str(&format!("({what}{named})"));
        }
    }

    fn add(&mut self, text: &str) {
        self.text.push_str(text);
    }
}

fn passing() -> Vec<PathBuf> {
    let own = std::env::temp_dir().canonicalize().ok();
    let own = own.map(|path| path.parent().filter(|above| above.starts_with("/private/var/folders")).map_or(path.clone(), Path::to_path_buf));
    own.into_iter().chain(["/private/tmp".into(), "/private/var/tmp".into()]).collect()
}

fn profile(lock: &Lock) -> Option<Profile> {
    let mut profile = Profile { text: "(version 1)(allow default)".into(), places: Vec::new() };
    if let Some(inside) = &lock.inside {
        profile.add("(deny file-write*)");
        profile.rule("allow file-write*", passing().into_iter().chain([inside.clone()]).chain(lock.also.clone()));
        profile.add(&format!("(allow file-write* {DEVICES})"));
        profile.rule("deny file-write*", lock.guarded.clone());
        profile.rule("deny file-read-data file-write*", lock.hidden.clone());
        let covered = |place: &&PathBuf| lock.hidden.iter().any(|hidden| place.starts_with(hidden));
        profile.rule("allow file-read* file-write*", std::iter::once(inside).chain(&lock.also).filter(covered).cloned());
        profile.add("(deny job-creation)");
        profile.add(OPEN_ONLY_BY_ROOT);
        if !lock.apps {
            profile.add("(deny lsopen)(deny appleevent-send)");
        }
    } else if lock.never.is_empty() {
        return None;
    }
    profile.rule("deny file-write*", lock.never.clone());
    Some(profile)
}

pub fn locked(shell: Command, lock: &Lock) -> Command {
    let Some(profile) = profile(lock) else {
        return shell;
    };
    let mut locked = Command::new("/usr/bin/sandbox-exec");
    for (at, place) in profile.places.iter().enumerate() {
        let mut named = std::ffi::OsString::from(format!("P{at}="));
        named.push(place);
        locked.arg("-D").arg(named);
    }
    locked.arg("-p").arg(&profile.text).arg(shell.get_program()).args(shell.get_args());
    for (name, value) in shell.get_envs() {
        if let Some(value) = value {
            locked.env(name, value);
        }
    }
    locked
}
