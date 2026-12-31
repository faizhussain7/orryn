use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::house::{About, House};
use crate::state::AppSettings;
use crate::tools::{only_uses, uses_apps};

#[cfg(target_os = "windows")]
const TOOLS_KEEP: &[&str] = &["AppData/Local/npm-cache", "AppData/Local/pip/cache", "AppData/Local/NuGet", ".nuget", ".gradle", ".m2"];
#[cfg(not(target_os = "windows"))]
const TOOLS_KEEP: &[&str] = &[
    "Library/Caches",
    ".cache",
    ".npm",
    ".yarn",
    ".pnpm-store",
    "Library/pnpm",
    ".bun/install/cache",
    ".cargo/registry",
    ".cargo/git",
    ".cargo/.package-cache",
    ".cargo/.package-cache-mutate",
    ".gradle",
    ".m2",
    ".nuget",
    ".pub-cache",
    ".cocoapods",
    "go/pkg",
];

const STARTS_THINGS: &[&str] = &[
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".config/fish",
    ".gitconfig",
    ".config/git",
    "Library/LaunchAgents",
];

const SECRETS: &[(&str, &[&str])] = &[
    (".ssh", &["git", "ssh", "scp", "sftp", "rsync", "ssh-add", "ssh-keygen"]),
    (".gnupg", &["git", "gpg"]),
    (".git-credentials", &["git"]),
    (".netrc", &["git", "curl"]),
    (".aws", &["aws"]),
    (".azure", &["az"]),
    (".config/gcloud", &["gcloud"]),
    (".config/gh", &["gh", "git"]),
    (".kube", &["kubectl", "helm"]),
    (".docker", &["docker"]),
    ("Library/Keychains", &["git", "gh", "security"]),
    ("Library/Cookies", &[]),
    ("Library/Safari", &[]),
    ("Library/Application Support/Google/Chrome", &[]),
    ("Library/Application Support/Microsoft Edge", &[]),
    ("Library/Application Support/BraveSoftware", &[]),
    ("Library/Application Support/Firefox", &[]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Memory {
    Quarter,
    Half,
    Free,
}

impl Default for Memory {
    fn default() -> Self {
        if cfg!(target_os = "android") { Self::Quarter } else { Self::Half }
    }
}

impl Memory {
    pub const ALL: [(Self, &str); 3] = [(Self::Quarter, "A quarter"), (Self::Half, "Half"), (Self::Free, "No limit")];

    pub fn most(self) -> Option<u64> {
        static WHOLE: OnceLock<Option<u64>> = OnceLock::new();
        let whole = (*WHOLE.get_or_init(crate::device::all_memory))?;
        match self {
            Self::Quarter => Some(whole / 4),
            Self::Half => Some(whole / 2),
            Self::Free => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lock {
    pub inside: Option<PathBuf>,
    pub also: Vec<PathBuf>,
    pub guarded: Vec<PathBuf>,
    pub hidden: Vec<PathBuf>,
    pub never: Vec<PathBuf>,
    pub apps: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bounds {
    pub lock: Lock,
    pub memory: Option<u64>,
}

fn whole_project(folder: &Path, home: &Path) -> PathBuf {
    let project = folder.ancestors().take_while(|place| *place != home).find(|place| place.join(".git").exists());
    project.filter(|_| folder.starts_with(home)).unwrap_or(folder).to_path_buf()
}

fn ruled(house: &House, home: &Path, allow: bool) -> Vec<PathBuf> {
    let rules = house.rules().iter().filter(|rule| rule.about == About::Folder && rule.allow == allow);
    rules.map(|rule| home.join(&rule.name)).collect()
}

impl Lock {
    fn new(command: &str, folder: Option<PathBuf>, house: &House, open: bool) -> Self {
        let real = |path: PathBuf| path.canonicalize().unwrap_or(path);
        let Some(home) = crate::files::home().map(real) else {
            return Self::default();
        };
        let never = ruled(house, &home, false);
        if open {
            return Self { never, ..Self::default() };
        }
        let folder = folder.map_or_else(|| home.clone(), real);
        let hidden = SECRETS.iter().filter(|(_, owners)| !only_uses(command, owners));
        let kept = TOOLS_KEEP.iter().map(|name| home.join(name));
        Self {
            inside: Some(whole_project(&folder, &home)),
            also: kept.chain(ruled(house, &home, true)).chain(crate::bench::held(command)).collect(),
            guarded: STARTS_THINGS.iter().map(|name| home.join(name)).collect(),
            hidden: hidden.map(|(name, _)| home.join(name)).chain([crate::paths::app_root()]).collect(),
            never,
            apps: uses_apps(command),
        }
    }
}

impl Bounds {
    pub fn new(command: &str, folder: Option<PathBuf>, unlocked: bool, settings: &AppSettings) -> Self {
        let open = unlocked || !settings.lock_commands;
        Self { lock: Lock::new(command, folder, &settings.house, open), memory: settings.command_memory.most() }
    }

    pub fn by_hand(settings: &AppSettings) -> Self {
        Self { lock: Lock::new("", None, &settings.house, true), memory: settings.command_memory.most() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn a_command_in_a_part_of_a_project_may_change_the_whole_project() {
        let home = TempDir::new();
        let part = home.path().join("work/app/src/deep");
        std::fs::create_dir_all(&part).unwrap();
        assert_eq!(whole_project(&part, home.path()), part);
        std::fs::create_dir_all(home.path().join("work/app/.git")).unwrap();
        assert_eq!(whole_project(&part, home.path()), home.path().join("work/app"));
        std::fs::create_dir_all(home.path().join(".git")).unwrap();
        let plain = home.path().join("notes");
        assert_eq!(whole_project(&plain, home.path()), plain);
    }

    #[test]
    fn only_the_program_a_secret_belongs_to_may_read_it() {
        let hides = |command: &str, name: &str| {
            Lock::new(command, None, &House::default(), false).hidden.iter().any(|path| path.ends_with(name))
        };
        assert!(!hides("cd app && git push", ".ssh") && !hides("ssh server", ".ssh"));
        for other in ["cat ~/.ssh/id", "git status; cat ~/.ssh/id", "git log $(cat ~/.ssh/id)", "python3 a.py"] {
            assert!(hides(other, ".ssh"), "{other}");
        }
        assert!(hides("git push", ".aws"));
    }

    #[test]
    fn an_unlocked_command_still_keeps_to_the_rules_of_the_user() {
        let mut house = House::default();
        house.set(crate::house::HouseRule { about: About::Folder, name: "Documents/Taxes".into(), allow: false });
        let lock = Lock::new("brew install x", None, &house, true);
        assert!(lock.inside.is_none() && lock.hidden.is_empty());
        assert!(lock.never.len() == 1 && lock.never[0].ends_with("Documents/Taxes"));
    }

    #[test]
    fn the_memory_of_commands_is_a_part_of_what_the_device_has() {
        let (quarter, half) = (Memory::Quarter.most(), Memory::Half.most());
        assert_eq!(Memory::Free.most(), None);
        assert!(quarter.zip(half).is_none_or(|(quarter, half)| quarter > 0 && half / quarter == 2));
    }
}
