use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::agent::Wake;

pub const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "windows"));

const RELEASES: &str = "https://api.github.com/repos/faizhussain7/orryn/releases?per_page=15";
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
    fn busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading(..) | Self::Installing(_) | Self::Ready(_)
        )
    }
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

    fn set(&self, phase: Phase, wake: &Wake) {
        {
            let mut shared = self.shared.lock();
            shared.phase = phase;
            shared.changed = true;
        }
        wake();
    }

    pub fn check(&self, quiet: bool, wake: Wake) {
        if !SUPPORTED || self.shared.lock().phase.busy() {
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
                    this.set(Phase::Available(version), &wake);
                }
                Ok(None) => this.set(Phase::Current, &wake),
                Err(_) if quiet => this.set(Phase::Idle, &wake),
                Err(error) => this.set(Phase::Failed(error), &wake),
            });
    }

    pub fn install(&self, wake: Wake) {
        let release = {
            let shared = self.shared.lock();
            if shared.phase.busy() {
                return;
            }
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
                let result = fetch(&release, &work, &this, &wake).and_then(|file| {
                    this.set(Phase::Installing(release.version.clone()), &wake);
                    install(&file, &work)
                });
                let _ = std::fs::remove_dir_all(&work);
                match result {
                    Ok(()) => this.set(Phase::Ready(release.version.clone()), &wake),
                    Err(error) => this.set(Phase::Failed(error), &wake),
                }
            });
    }
}

fn work_dir() -> PathBuf {
    crate::paths::app_root().join("update")
}

pub fn tidy() {
    if !SUPPORTED {
        return;
    }
    let _ = std::fs::remove_dir_all(work_dir());
    if !cfg!(target_os = "windows") {
        return;
    }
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
    assets: Vec<ListedAsset>,
}

#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    browser_download_url: String,
}

fn asset_name(version: &str) -> String {
    let arm = std::env::consts::ARCH == "aarch64";
    if cfg!(target_os = "windows") {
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

fn agent() -> ureq::Agent {
    crate::net::builder(15, 60).https_only(true).build()
}

fn text(url: &str) -> Result<String, String> {
    crate::net::call(agent().get(url))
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
        .filter(|release| !release.draft)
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
    let storage = |_| "Not enough space to download the update".to_string();
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work).map_err(storage)?;
    let path = work.join(&release.file);

    let response =
        crate::net::call(agent().get(&release.url)).map_err(|error| error.to_string())?;
    let total = response
        .header("content-length")
        .and_then(|length| length.parse::<u64>().ok())
        .unwrap_or(0);
    let mut reader = response.into_reader().take(LARGEST);
    let mut file = File::create(&path).map_err(storage)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let (mut done, mut shown) = (0u64, 0u8);
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|_| crate::net::LOST.to_string())?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(storage)?;
        hash.update(&buffer[..read]);
        done += read as u64;
        let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
        if percent != shown {
            shown = percent;
            updater.set(Phase::Downloading(release.version.clone(), percent), wake);
        }
    }
    let found: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if found != wanted {
        return Err("The download did not match its checksum".into());
    }
    Ok(path)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run(command: &mut std::process::Command) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    match command.output() {
        Ok(output) if output.status.success() => Ok(()),
        _ => Err("The update could not be unpacked".into()),
    }
}

#[cfg(target_os = "macos")]
fn install(image: &Path, work: &Path) -> Result<(), String> {
    use std::process::Command;

    let exe = std::env::current_exe().map_err(|_| "Orryn could not find itself")?;
    let app = exe
        .ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
        .ok_or("Updates work only in the installed app")?;
    let place = app.to_string_lossy();
    if place.contains("/AppTranslocation/") || place.starts_with("/Volumes/") {
        return Err("Move Orryn to Applications, open it from there, then update".into());
    }
    let parent = app.parent().ok_or("Orryn could not find its folder")?;
    let fresh = parent.join(".Orryn-new.app");
    let old = parent.join(".Orryn-old.app");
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
    let _ = std::fs::remove_dir_all(&fresh);
    let copied = run(Command::new("/usr/bin/ditto")
        .arg(mount.join("Orryn.app"))
        .arg(&fresh))
    .and_then(|()| {
        run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&fresh))
    });
    let _ = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-force"])
        .arg(&mount));

    let blocked = "Orryn could not replace itself. Install the new version from GitHub";
    let swapped = copied.and_then(|()| {
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(app, &old).map_err(|_| blocked)?;
        if std::fs::rename(&fresh, app).is_err() {
            let _ = std::fs::rename(&old, app);
            return Err(blocked.into());
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&fresh);
    let _ = std::fs::remove_dir_all(&old);
    swapped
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

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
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
            assets: vec![asset(asset_name(version)), asset(SUMS.into())],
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

    #[test]
    fn reads_the_checksum_for_one_file() {
        let hash = "a".repeat(64);
        let sums = format!("{hash}  Orryn.dmg\n");
        assert_eq!(expected(&sums, "Orryn.dmg"), Some(hash));
        assert_eq!(expected(&sums, "Orryn.zip"), None);
    }
}
