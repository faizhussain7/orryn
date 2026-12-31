use std::io::Read;
use std::path::Path;
use std::process::ExitStatus;

use crate::bounds::{Bounds, Lock};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod plain;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(unix)]
pub use plain::Hold;
#[cfg(target_os = "windows")]
pub use windows::Hold;

type Stream = Box<dyn Read + Send>;

pub struct Begun {
    pub streams: [Option<Stream>; 2],
    pub hold: Hold,
    pub end: Box<dyn FnOnce() -> std::io::Result<ExitStatus> + Send>,
}

pub fn begin(command: &str, folder: Option<&Path>, bounds: &Bounds) -> Result<Begun, String> {
    #[cfg(unix)]
    return plain::begin(command, folder, bounds);
    #[cfg(target_os = "windows")]
    return windows::begin(command, folder, bounds);
}

pub fn holds(lock: &Lock) -> bool {
    #[cfg(target_os = "macos")]
    return lock.inside.is_some();
    #[cfg(target_os = "windows")]
    return windows::holds(lock);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = lock;
        false
    }
}

#[cfg(all(test, any(target_os = "macos", target_os = "windows")))]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::platform::jobs::{Job, State, start};

    const LONG: Duration = Duration::from_secs(60);

    struct Places {
        whole: PathBuf,
        inside: PathBuf,
        outside: PathBuf,
    }

    impl Places {
        fn new() -> Self {
            let name = uuid::Uuid::new_v4().simple().to_string();
            let whole = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/lock-tests").join(name);
            let [inside, outside] = ["inside", "outside"].map(|name| {
                std::fs::create_dir_all(whole.join(name)).unwrap();
                whole.join(name).canonicalize().unwrap()
            });
            Self { whole, inside, outside }
        }

        fn lock(&self) -> Lock {
            Lock { inside: Some(self.inside.clone()), ..Lock::default() }
        }

        fn ends(&self, command: &str, lock: Lock) -> std::sync::Arc<Job> {
            let job = start(command, Some(&self.inside), &Bounds { lock, memory: None }).unwrap();
            job.wait(LONG, "", || false);
            job
        }
    }

    impl Drop for Places {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.whole);
        }
    }

    #[test]
    fn a_locked_command_changes_files_only_in_its_folder() {
        let places = Places::new();
        assert!(holds(&places.lock()));
        let made = places.ends("echo hello > made.txt; mkdir deep; echo two > deep/more.txt", places.lock());
        assert_eq!(made.state(), State::Finished, "{}", made.text());
        assert!(places.inside.join("made.txt").exists() && places.inside.join("deep/more.txt").exists());
        places.ends("echo hello > ../outside/made.txt", places.lock());
        assert!(!places.outside.join("made.txt").exists());
        std::fs::write(places.outside.join("kept.txt"), "kept").unwrap();
        let read = places.ends("cat ../outside/kept.txt; rm ../outside/kept.txt", places.lock());
        assert!(read.text().contains("kept") && places.outside.join("kept.txt").exists(), "{}", read.text());
        places.ends("echo hello > ../outside/made.txt", Lock::default());
        assert!(places.outside.join("made.txt").exists());
    }

    #[test]
    fn a_folder_the_user_allowed_is_open_to_a_locked_command() {
        let places = Places::new();
        let lock = Lock { also: vec![places.outside.clone()], ..places.lock() };
        let made = places.ends("echo hello > ../outside/made.txt", lock);
        assert!(places.outside.join("made.txt").exists(), "{}", made.text());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_is_hidden_or_closed_stays_so() {
        let places = Places::new();
        std::fs::write(places.outside.join("key"), "secret words").unwrap();
        let hidden = Lock { hidden: vec![places.outside.clone()], ..places.lock() };
        let read = places.ends("cat ../outside/key; ls ../outside", hidden);
        assert!(!read.text().contains("secret words") && matches!(read.state(), State::Failed(_)), "{}", read.text());
        let closed = Lock { never: vec![places.outside.clone()], ..Lock::default() };
        places.ends("echo hello > ../outside/made.txt", closed);
        assert!(!places.outside.join("made.txt").exists());
        let own = places.inside.join("own");
        std::fs::create_dir(&own).unwrap();
        let guarded = Lock { guarded: vec![own.clone()], ..places.lock() };
        places.ends("echo hello > own/made.txt", guarded);
        assert!(!own.join("made.txt").exists());
    }

    #[test]
    fn a_command_that_uses_too_much_memory_is_stopped() {
        let places = Places::new();
        let greedy = if cfg!(windows) {
            "$all = @(); while ($true) { $all += ,(New-Object byte[] 20000000); [Array]::Clear($all[-1], 0, 20000000) }"
        } else {
            "x=$(head -c 900000000 /dev/zero | tr '\\0' 'a'); sleep 30"
        };
        let job = start(greedy, Some(&places.inside), &Bounds { lock: Lock::default(), memory: Some(300 << 20) }).unwrap();
        job.wait(LONG, "", || false);
        let State::Failed(how) = job.state() else {
            panic!("{:?} {}", job.state(), job.last_line());
        };
        assert!(how.contains("300.0 MB"), "{how}");
    }
}
