use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use parking_lot::Mutex;
use serde::Deserialize;

use crate::agent::Wake;
use crate::models::{Handle, download_file};

pub fn supported() -> bool {
    static OFFERED: LazyLock<bool> = LazyLock::new(|| {
        cfg!(any(target_os = "macos", target_os = "windows"))
            || cfg!(target_os = "android") && crate::platform::updates::offered()
    });
    *OFFERED
}

const RELEASES: &str = "https://api.github.com/repos/faizhussain7/orryn/releases?per_page=15";
const KEPT_FOR_LATER: bool = cfg!(target_os = "android");
const SUMS: &str = "SHA256SUMS.txt";
const LARGEST: u64 = 600 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available(String),
    Downloading(String, u8),
    Installing(String),
    Ready(String),
    Failed(String),
}

impl Phase {
    fn working(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading(..) | Self::Installing(_))
    }

    fn busy(&self) -> bool {
        self.working() || matches!(self, Self::Ready(_))
    }
}

static WANTED: AtomicBool = AtomicBool::new(false);
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

pub fn want() {
    WANTED.store(true, Ordering::Release);
    if let Some(wake) = WAKE.lock().as_ref() {
        wake();
    }
}

pub fn wanted() -> bool {
    WANTED.load(Ordering::Acquire)
}

pub fn answered() {
    WANTED.store(false, Ordering::Release);
}

pub fn ready(wake: Wake) {
    *WAKE.lock() = Some(wake);
}

#[cfg(target_os = "android")]
pub fn watch(on: bool, alone: bool) {
    crate::platform::updates::watch(on && supported(), alone);
}

#[cfg(not(target_os = "android"))]
pub fn watch(_on: bool, _alone: bool) {}

#[cfg(target_os = "android")]
pub fn look(alone: bool) {
    if !supported() {
        return;
    }
    let Ok(Some(release)) = latest() else {
        return;
    };
    let wake: Wake = Arc::new(|| {});
    let kept = alone
        && free()
        && allowed(true).is_ok()
        && fetch(&release, &work_dir(), &Updater::default(), &wake).is_ok_and(|file| later(&file));
    if !kept {
        crate::notify::update_available(&release.version);
    }
}

#[cfg(target_os = "android")]
fn free() -> bool {
    crate::platform::updates::free()
}

#[cfg(not(target_os = "android"))]
fn free() -> bool {
    true
}

#[cfg(target_os = "android")]
fn later(file: &Path) -> bool {
    crate::platform::updates::later(&file.to_string_lossy())
}

#[derive(Debug, Clone)]
struct Release {
    version: String,
    file: String,
    url: String,
    sums: String,
}

#[derive(Default)]
struct Shared {
    phase: Phase,
    alone: bool,
    release: Option<Release>,
    changed: bool,
}

#[derive(Clone, Default)]
pub struct Updater {
    shared: Arc<Mutex<Shared>>,
}

impl Updater {
    pub fn phase(&self) -> Phase {
        self.shared.lock().phase.clone()
    }

    pub fn changed(&self) -> bool {
        std::mem::take(&mut self.shared.lock().changed)
    }

    pub fn at_rest(&self) -> bool {
        !self.shared.lock().phase.working()
    }

    pub fn unseen(&self) -> bool {
        let shared = self.shared.lock();
        shared.alone && shared.phase.working()
    }

    pub fn clear(&self) -> Option<u64> {
        let mut shared = self.shared.lock();
        if shared.phase.working() {
            return None;
        }
        if KEPT_FOR_LATER && matches!(shared.phase, Phase::Ready(_)) {
            shared.phase = Phase::Idle;
            shared.changed = true;
        }
        let freed = kept();
        remove(&work_dir()).then_some(freed)
    }

    fn set(&self, phase: Phase, wake: &Wake) {
        {
            let mut shared = self.shared.lock();
            shared.phase = phase;
            shared.changed = true;
        }
        wake();
    }

    pub fn check(&self, quiet: bool, alone: bool, wake: Wake) {
        if !supported() || self.shared.lock().phase.busy() {
            return;
        }
        self.set(Phase::Checking, &wake);
        let this = self.clone();
        let _ = std::thread::Builder::new()
            .name("orryn-update-check".into())
            .spawn(move || match latest() {
                Ok(Some(release)) => {
                    let version = release.version.clone();
                    this.shared.lock().release = Some(release);
                    this.set(Phase::Available(version.clone()), &wake);
                    if quiet && alone && free() && allowed(true).is_ok() {
                        this.start(true, wake);
                    } else if quiet {
                        crate::notify::ask_once();
                        crate::notify::update_available(&version);
                    }
                }
                Ok(None) => this.set(Phase::Current, &wake),
                Err(_) if quiet => this.set(Phase::Idle, &wake),
                Err(error) => this.set(Phase::Failed(error), &wake),
            });
    }

    fn advance(&self, phase: Phase, wake: &Wake) {
        if !self.shared.lock().alone {
            crate::notify::updating(&phase);
        }
        self.set(phase, wake);
    }

    pub fn install(&self, wake: Wake) {
        self.start(false, wake);
    }

    fn start(&self, alone: bool, wake: Wake) {
        let release = {
            let mut shared = self.shared.lock();
            let kept = KEPT_FOR_LATER && matches!(shared.phase, Phase::Ready(_));
            if shared.phase.busy() && !kept {
                return;
            }
            shared.alone = alone;
            shared.release.clone()
        };
        let Some(release) = release else {
            return;
        };
        self.set(Phase::Downloading(release.version.clone(), 0), &wake);
        let this = self.clone();
        let _ = std::thread::Builder::new()
            .name("orryn-update".into())
            .spawn(move || {
                let work = work_dir();
                if !alone {
                    crate::notify::ask_once();
                }
                this.advance(Phase::Downloading(release.version.clone(), 0), &wake);
                let result = allowed(alone)
                    .and_then(|()| fetch(&release, &work, &this, &wake))
                    .and_then(|file| {
                        #[cfg(target_os = "android")]
                        if alone {
                            return later(&file).then_some(false).ok_or_else(String::new);
                        }
                        this.advance(Phase::Installing(release.version.clone()), &wake);
                        install(&file, &work).map(|()| true)
                    });
                if result == Ok(true) {
                    remove(&work);
                }
                match result {
                    Ok(_) => this.advance(Phase::Ready(release.version.clone()), &wake),
                    Err(_) if alone => this.set(Phase::Available(release.version.clone()), &wake),
                    Err(error) => this.advance(Phase::Failed(error), &wake),
                }
            });
    }

    pub fn finish(&self, wake: &Wake) -> bool {
        match swap() {
            Ok(()) => true,
            Err(error) => {
                self.set(Phase::Failed(error), wake);
                false
            }
        }
    }

    pub fn leaving(&self) {
        if matches!(self.phase(), Phase::Ready(_)) {
            let _ = swap();
        }
    }
}

fn work_dir() -> PathBuf {
    crate::paths::app_root().join("update")
}

pub fn kept() -> u64 {
    weight(&work_dir())
}

fn weight(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let about = entry.metadata().ok()?;
            Some(if about.is_dir() { weight(&entry.path()) } else { about.len() })
        })
        .sum()
}

fn remove(dir: &Path) -> bool {
    std::fs::remove_dir_all(dir).is_ok() || !dir.exists()
}

fn waiting(file: &str, current: Option<[u64; 3]>) -> bool {
    file.split('-')
        .nth(1)
        .filter(|version| file == asset_name(version))
        .and_then(number)
        > current
}

static FETCHING: Mutex<()> = Mutex::new(());

pub fn tidy() {
    let Some(_alone) = FETCHING.try_lock() else {
        return;
    };
    if !cfg!(any(
        target_os = "macos",
        target_os = "windows",
        target_os = "android"
    )) {
        return;
    }
    let current = number(env!("CARGO_PKG_VERSION"));
    let work = work_dir();
    let ready = std::fs::read_dir(&work)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| waiting(&entry.file_name().to_string_lossy(), current));
    if !ready {
        remove(&work);
    }
    #[cfg(target_os = "macos")]
    if let Ok((_, fresh, old)) = places() {
        let _ = std::fs::remove_dir_all(fresh);
        let _ = std::fs::remove_dir_all(old);
    }
    if !cfg!(target_os = "windows") {
        return;
    }
    #[cfg(target_os = "windows")]
    crate::platform::list_version();
    let Some(entries) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .and_then(|dir| std::fs::read_dir(dir).ok())
    else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().ends_with(".orryn-old") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Deserialize)]
struct ListedRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ListedAsset>,
}

#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    browser_download_url: String,
}

fn asset_name(version: &str) -> String {
    let arm = std::env::consts::ARCH == "aarch64";
    if cfg!(target_os = "android") {
        format!("Orryn-{version}-android-arm64.apk")
    } else if cfg!(target_os = "windows") {
        let arch = if arm { "arm64" } else { "x64" };
        format!("Orryn-{version}-windows-{arch}.zip")
    } else {
        let arch = if arm { "arm64" } else { "x86_64" };
        format!("Orryn-{version}-macos-{arch}.dmg")
    }
}

fn number(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let number = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(number)
}

static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| crate::net::builder(15, 60).https_only(true).build());

fn text(url: &str) -> Result<String, String> {
    crate::net::call(AGENT.get(url))
        .map_err(|error| error.to_string())?
        .into_string()
        .map_err(|_| crate::net::LOST.to_string())
}

fn latest() -> Result<Option<Release>, String> {
    let listed: Vec<ListedRelease> = serde_json::from_str(&text(RELEASES)?)
        .map_err(|_| "The update list could not be read".to_string())?;
    Ok(newest(listed, env!("CARGO_PKG_VERSION")))
}

fn newest(listed: Vec<ListedRelease>, current: &str) -> Option<Release> {
    let current = number(current)?;
    listed
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = release.tag_name.trim_start_matches('v').to_string();
            let found = number(&version).filter(|found| *found > current)?;
            let file = asset_name(&version);
            let url = |name: &str| {
                release
                    .assets
                    .iter()
                    .find(|asset| asset.name == name)
                    .map(|asset| asset.browser_download_url.clone())
            };
            Some((
                found,
                Release {
                    url: url(&file)?,
                    sums: url(SUMS)?,
                    version,
                    file,
                },
            ))
        })
        .max_by_key(|(found, _)| *found)
        .map(|(_, release)| release)
}

fn expected(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == file && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

fn fetch(
    release: &Release,
    work: &Path,
    updater: &Updater,
    wake: &Wake,
) -> Result<PathBuf, String> {
    let wanted = expected(&text(&release.sums)?, &release.file)
        .ok_or("The release has no checksum for this download")?;
    let _one = FETCHING.lock();
    let path = work.join(&release.file);
    if sum(&path).is_some_and(|found| found == wanted) {
        return Ok(path);
    }
    let storage = |_| "Not enough space to download the update".to_string();
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(storage)?;

    if !release.url.starts_with("https://") {
        return Err("The update address is not secure".into());
    }
    let handle = Handle::default();
    let found = std::thread::scope(|scope| {
        let work = scope.spawn(|| download_file(&release.url, &path, &handle));
        let mut shown = 0u8;
        while !work.is_finished() {
            let total = handle.total.load(Ordering::Relaxed);
            if total > LARGEST {
                handle.stop.store(true, Ordering::Relaxed);
            }
            let done = handle.downloaded.load(Ordering::Relaxed);
            let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
            if percent != shown {
                shown = percent;
                updater.advance(Phase::Downloading(release.version.clone(), percent), wake);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        work.join()
            .unwrap_or_else(|_| Err("The update could not be downloaded".into()))
    })
    .map_err(|error| error.replace(" · download again to resume", ""))?;
    if found != wanted {
        let _ = std::fs::remove_file(&path);
        return Err("The download did not match its checksum".into());
    }
    Ok(path)
}

fn sum(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

#[cfg(target_os = "macos")]
fn places() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|_| "Orryn could not find itself")?;
    let app = exe
        .ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or("Updates work only in the installed app")?;
    let parent = app.parent().ok_or("Orryn could not find its folder")?;
    Ok((
        app.to_path_buf(),
        parent.join(".Orryn-new.app"),
        parent.join(".Orryn-old.app"),
    ))
}

#[cfg(target_os = "macos")]
fn allowed(_alone: bool) -> Result<(), String> {
    let (app, _, _) = places()?;
    let place = app.to_string_lossy();
    if place.contains("/AppTranslocation/") || place.starts_with("/Volumes/") {
        return Err("Move Orryn to Applications, open it from there, then update".into());
    }
    Ok(())
}

#[cfg(target_os = "android")]
fn allowed(alone: bool) -> Result<(), String> {
    if crate::platform::updates::allowed(alone) {
        Ok(())
    } else {
        Err("Allow Orryn to install apps in Android settings, then try again".into())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn allowed(_alone: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "macos")]
fn swap() -> Result<(), String> {
    let (app, fresh, old) = places()?;
    let blocked = "Orryn could not replace itself. Install the new version from GitHub";
    if !fresh.is_dir() {
        return Err("The update is no longer there. Try again".into());
    }
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(&app, &old).map_err(|_| blocked)?;
    if std::fs::rename(&fresh, &app).is_err() {
        let _ = std::fs::rename(&old, &app);
        return Err(blocked.into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn swap() -> Result<(), String> {
    Ok(())
}

#[cfg(target_os = "android")]
fn install(file: &Path, _work: &Path) -> Result<(), String> {
    crate::platform::updates::install(&file.to_string_lossy())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run(command: &mut std::process::Command) -> Result<(), String> {
    match crate::platform::without_console(command).output() {
        Ok(output) if output.status.success() => Ok(()),
        _ => Err("The update could not be unpacked".into()),
    }
}

#[cfg(target_os = "macos")]
fn unpack(app: &Path, fresh: &Path) -> Result<(), String> {
    use std::process::Command;

    let _ = std::fs::remove_dir_all(fresh);
    run(Command::new("/usr/bin/ditto").arg(app).arg(fresh))?;
    run(Command::new("/usr/bin/xattr").arg("-cr").arg(fresh))?;
    run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(fresh))
        .map_err(|_| "The update is damaged, so Orryn did not install it. Try again".into())
}

#[cfg(target_os = "macos")]
fn install(image: &Path, work: &Path) -> Result<(), String> {
    use std::process::Command;

    let (app, fresh, _) = places()?;
    let mount = work.join("mount");
    std::fs::create_dir_all(&mount).map_err(|_| "The update could not be unpacked")?;
    run(Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(image))?;
    let copied = unpack(&mount.join("Orryn.app"), &fresh);
    let _ = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&mount));
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(&fresh);
    } else if same_maker(&app, &fresh) {
        crate::crypto::VaultKey::hand_over(&fresh);
    }
    copied
}

#[cfg(target_os = "macos")]
fn same_maker(app: &Path, fresh: &Path) -> bool {
    use std::process::Command;

    let Ok(told) = Command::new("/usr/bin/codesign").args(["-d", "-r-"]).arg(app).output() else {
        return false;
    };
    let told = String::from_utf8_lossy(&told.stdout);
    let Some(rule) = told.lines().find_map(|line| line.strip_prefix("designated => ")) else {
        return false;
    };
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(format!("-R={rule}"))
        .arg(fresh))
    .is_ok()
}

#[cfg(target_os = "windows")]
fn install(archive: &Path, work: &Path) -> Result<(), String> {
    use std::process::Command;

    let exe = std::env::current_exe().map_err(|_| "Orryn could not find itself")?;
    let dir = exe.parent().ok_or("Orryn could not find its folder")?;
    let files = work.join("files");
    std::fs::create_dir_all(&files).map_err(|_| "The update could not be unpacked")?;
    let tar = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from)
        .join("System32")
        .join("tar.exe");
    run(Command::new(tar)
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&files))?;
    if !files.join("orryn.exe").is_file() {
        return Err("The download does not contain Orryn".into());
    }

    let mut replaced: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for entry in std::fs::read_dir(&files)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let target = if entry.file_name() == "orryn.exe" {
                exe.clone()
            } else {
                dir.join(entry.file_name())
            };
            let mut backup = target.clone().into_os_string();
            backup.push(".orryn-old");
            let backup = PathBuf::from(backup);
            let _ = std::fs::remove_file(&backup);
            if target.exists() {
                std::fs::rename(&target, &backup)?;
            }
            replaced.push((target.clone(), backup));
            std::fs::copy(entry.path(), &target)?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (target, backup) in replaced {
            if backup.exists() {
                let _ = std::fs::remove_file(&target);
                let _ = std::fs::rename(&backup, &target);
            }
        }
        return Err("Orryn could not replace itself. Move it to a folder you can write to".into());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
fn install(_file: &Path, _work: &Path) -> Result<(), String> {
    Err("Updates are not available on this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(tag: &str, draft: bool, version: &str) -> ListedRelease {
        let asset = |name: String| ListedAsset {
            browser_download_url: format!("https://example.com/{name}"),
            name,
        };
        ListedRelease {
            tag_name: tag.into(),
            draft,
            prerelease: false,
            assets: vec![asset(asset_name(version)), asset(SUMS.into())],
        }
    }

    #[test]
    fn only_a_whole_newer_download_is_kept_for_later() {
        let current = Some([7, 0, 0]);
        for (version, kept) in [("7.0.1", true), ("8.0.0", true), ("7.0.0", false), ("6.1.1", false)] {
            let file = asset_name(version);
            assert_eq!(waiting(&file, current), kept, "{file}");
            assert!(!waiting(&format!("{file}.partial"), current), "{file}");
        }
        assert!(!waiting("mount", current));
    }

    #[test]
    fn a_downloaded_update_can_be_weighed_and_removed() {
        let home = crate::testutil::TempDir::new();
        let dir = home.path().join("update");
        std::fs::create_dir_all(dir.join("files")).unwrap();
        std::fs::write(dir.join("a.zip"), [0; 700]).unwrap();
        std::fs::write(dir.join("files/b"), [0; 300]).unwrap();
        assert_eq!(weight(&dir), 1000);
        assert!(remove(&dir));
        assert_eq!(weight(&dir), 0);
        assert!(remove(&dir));
    }

    #[test]
    fn an_update_that_comes_by_itself_stays_out_of_sight_until_it_is_ready() {
        let updater = Updater::default();
        for (alone, phase, unseen) in [
            (true, Phase::Downloading("9.0.0".into(), 40), true),
            (true, Phase::Installing("9.0.0".into()), true),
            (true, Phase::Ready("9.0.0".into()), false),
            (true, Phase::Available("9.0.0".into()), false),
            (false, Phase::Downloading("9.0.0".into(), 40), false),
        ] {
            *updater.shared.lock() = Shared { phase, alone, ..Default::default() };
            assert_eq!(updater.unseen(), unseen);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_key_only_goes_to_an_app_from_the_same_maker() {
        let (ls, cat) = (Path::new("/bin/ls"), Path::new("/bin/cat"));
        assert!(same_maker(ls, ls));
        assert!(!same_maker(ls, cat));
        assert!(!same_maker(&std::env::current_exe().unwrap(), ls));
    }

    #[test]
    fn an_update_is_not_removed_while_it_is_used() {
        let updater = Updater::default();
        for phase in [
            Phase::Checking,
            Phase::Downloading("8.0.0".into(), 40),
            Phase::Installing("8.0.0".into()),
        ] {
            updater.shared.lock().phase = phase;
            assert_eq!(updater.clear(), None);
            assert!(!updater.at_rest());
        }
    }

    #[test]
    fn picks_the_newest_published_release() {
        let releases = vec![
            listed("v0.6.0", false, "0.6.0"),
            listed("v0.10.0", false, "0.10.0"),
            listed("v0.9.0", false, "0.9.0"),
            listed("v0.11.0", true, "0.11.0"),
        ];
        assert_eq!(newest(releases, "0.7.0").unwrap().version, "0.10.0");
        assert!(newest(vec![listed("v0.7.0", false, "0.7.0")], "0.7.0").is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_app_with_a_finder_tag_can_still_be_installed() {
        use std::process::Command;

        let home = crate::testutil::TempDir::new();
        let dir = home.path().join("update");
        let (app, fresh) = (dir.join("Orryn.app"), dir.join(".Orryn-new.app"));
        let inside = app.join("Contents/MacOS");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::copy("/usr/bin/true", inside.join("orryn")).unwrap();
        std::fs::write(
            app.join("Contents/Info.plist"),
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>orryn</string><key>CFBundleIdentifier</key><string>test.orryn</string></dict></plist>",
        )
        .unwrap();
        run(Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(&app)).unwrap();
        let tag = format!("{}10{}", "0".repeat(16), "0".repeat(46));
        run(Command::new("/usr/bin/xattr").args(["-wx", "com.apple.FinderInfo", &tag]).arg(&app)).unwrap();
        let tagged = run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&app));
        let done = unpack(&app, &fresh);
        std::fs::write(fresh.join("Contents/Info.plist"), "changed").unwrap();
        let changed = unpack(&fresh, &dir.join("again.app"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(tagged.is_err(), "the tag no longer matters, so this test proves nothing");
        assert_eq!(done, Ok(()));
        assert!(changed.is_err(), "a changed app was accepted");
    }

    #[test]
    fn reads_the_checksum_for_one_file() {
        let hash = "a".repeat(64);
        let sums = format!("{hash}  Orryn.dmg\n");
        assert_eq!(expected(&sums, "Orryn.dmg"), Some(hash));
        assert_eq!(expected(&sums, "Orryn.zip"), None);
    }
}
