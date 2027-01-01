use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Serialize, de::DeserializeOwned};

use crate::crypto::VaultKey;

pub const MEMORIES_ENC: &str = "memories.enc";
pub const SESSIONS_ENC: &str = "sessions.enc";
pub const SERVERS_ENC: &str = "servers.enc";
pub const SERVERS_PLAIN: &str = "servers.json";
pub const CLOUDS_ENC: &str = "clouds.enc";
pub const CLOUDS_PLAIN: &str = "clouds.json";
pub const SPENT_ENC: &str = "spent.enc";
pub const SPENT_PLAIN: &str = "spent.json";
pub const DEVICES_ENC: &str = "devices.enc";
pub const DEVICES_PLAIN: &str = "devices.json";
pub const PROJECTS_ENC: &str = "projects.enc";
pub const PROJECTS_PLAIN: &str = "projects.json";
pub const TIES_ENC: &str = "ties.enc";
pub const TIES_PLAIN: &str = "ties.json";
pub const GRAVES_ENC: &str = "graves.enc";
pub const GRAVES_PLAIN: &str = "graves.json";
pub const TAKING_ENC: &str = "taking.enc";
pub const TAKING_PLAIN: &str = "taking.json";
pub const TASKS_ENC: &str = "tasks.enc";
pub const TASKS_PLAIN: &str = "tasks.json";
pub const WAYS_ENC: &str = "ways.enc";
pub const WAYS_PLAIN: &str = "ways.json";
pub const STARTERS_ENC: &str = "starters.enc";
pub const STARTERS_PLAIN: &str = "starters.json";
pub const AHEAD_ENC: &str = "ahead.enc";
pub const AHEAD_PLAIN: &str = "ahead.json";
pub const NUDGES_ENC: &str = "nudges.enc";
pub const NUDGES_PLAIN: &str = "nudges.json";
pub const PROFILE_ENC: &str = "profile.enc";
pub const PROFILE_PLAIN: &str = "profile.json";
pub const PEOPLE_ENC: &str = "people.enc";
pub const PEOPLE_PLAIN: &str = "people.json";
pub const PAPERS_ENC: &str = "papers.enc";
pub const PAPERS_PLAIN: &str = "papers.json";
pub const MEMORIES_PLAIN: &str = "memories.json";
pub const SESSIONS_PLAIN: &str = "sessions.json";

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = path.with_file_name(name);

    let result = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub fn picture_path(dir: &Path, id: &str) -> PathBuf {
    let name: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    dir.join("pictures").join(format!("{name}.enc"))
}

pub fn save_picture(dir: &Path, id: &str, bytes: &[u8], key: &VaultKey) -> Result<(), String> {
    let path = picture_path(dir, id);
    std::fs::create_dir_all(dir.join("pictures")).map_err(|e| e.to_string())?;
    write_atomic(&path, &key.encrypt(bytes)?).map_err(|e| e.to_string())
}

pub fn prune_pictures(dir: &Path, kept: &std::collections::HashSet<&str>) {
    let Ok(files) = std::fs::read_dir(dir.join("pictures")) else {
        return;
    };
    for file in files.flatten() {
        let path = file.path();
        let wanted = path
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(|name| kept.contains(name));
        if !wanted {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub struct Loaded<T> {
    pub items: Vec<T>,
    pub locked: bool,
    pub warning: Option<String>,
}

pub fn load_vault<T: Serialize + DeserializeOwned>(
    dir: &Path,
    enc_name: &str,
    plain_name: &str,
    key: &Result<VaultKey, String>,
) -> Loaded<T> {
    let mut loaded = read_encrypted::<T>(dir, enc_name, key);
    let plain = dir.join(plain_name);
    if loaded.locked || !plain.exists() {
        return loaded;
    }
    let Ok(key) = key else {
        return loaded;
    };

    if loaded.items.is_empty() {
        let parsed = std::fs::read(&plain)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<T>>(&b).ok());
        let Some(items) = parsed else {
            return loaded;
        };
        let saved = save_vault(dir, enc_name, &items, key);
        loaded.items = items;
        if saved.is_err() {
            return loaded;
        }
    }
    if !read_encrypted::<T>(dir, enc_name, &Ok(key.clone())).locked && dir.join(enc_name).exists() {
        let _ = std::fs::remove_file(plain);
    }
    loaded
}

pub fn save_vault<T: Serialize>(
    dir: &Path,
    enc_name: &str,
    items: &[T],
    key: &VaultKey,
) -> Result<(), String> {
    let json = serde_json::to_vec(items).map_err(|e| e.to_string())?;
    let blob = key.encrypt(&json)?;
    write_atomic(&dir.join(enc_name), &blob).map_err(|e| e.to_string())
}

fn read_encrypted<T: DeserializeOwned>(
    dir: &Path,
    name: &str,
    key: &Result<VaultKey, String>,
) -> Loaded<T> {
    let empty = |locked, warning| Loaded {
        items: Vec::new(),
        locked,
        warning,
    };
    let path = dir.join(name);
    let blob = match std::fs::read(&path) {
        Ok(blob) => blob,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return empty(false, None),
        Err(e) => return empty(true, Some(format!("Couldn't read {name}: {e}"))),
    };
    let key = match key {
        Ok(key) => key,
        Err(e) => {
            return empty(
                true,
                Some(format!(
                    "Vault locked ({e}). Your data is untouched; restart to retry."
                )),
            );
        }
    };
    let parsed = key
        .decrypt(&blob)
        .and_then(|plain| serde_json::from_slice::<Vec<T>>(&plain).map_err(|e| e.to_string()));
    match parsed {
        Ok(items) => Loaded {
            items,
            locked: false,
            warning: None,
        },
        Err(_) => match set_aside(&path) {
            Ok(kept) => empty(
                false,
                Some(format!(
                    "{name} was damaged. A copy was kept as {}.",
                    kept.file_name().unwrap_or_default().to_string_lossy()
                )),
            ),
            Err(e) => empty(true, Some(format!("{name} is damaged: {e}"))),
        },
    }
}

fn set_aside(path: &Path) -> std::io::Result<PathBuf> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".corrupt-{}",
        chrono::Utc::now().timestamp_millis()
    ));
    let kept = path.with_file_name(name);
    std::fs::rename(path, &kept)?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn key() -> Result<VaultKey, String> {
        Ok(VaultKey::from_bytes([1; 32]))
    }

    fn load(dir: &Path, key: &Result<VaultKey, String>) -> Loaded<String> {
        load_vault(dir, MEMORIES_ENC, MEMORIES_PLAIN, key)
    }

    #[test]
    fn plaintext_is_migrated_then_removed() {
        let dir = TempDir::new();
        std::fs::write(dir.path().join(MEMORIES_PLAIN), br#"["likes tea"]"#).unwrap();
        let loaded = load(dir.path(), &key());
        assert_eq!(loaded.items, ["likes tea"]);
        assert!(!dir.path().join(MEMORIES_PLAIN).exists());
        let blob = std::fs::read(dir.path().join(MEMORIES_ENC)).unwrap();
        assert!(!blob.windows(9).any(|w| w == b"likes tea"));
        assert_eq!(load(dir.path(), &key()).items, ["likes tea"]);
    }

    #[test]
    fn a_damaged_file_is_kept_not_overwritten() {
        let dir = TempDir::new();
        std::fs::write(dir.path().join(MEMORIES_ENC), b"not a valid vault file").unwrap();
        let loaded = load(dir.path(), &key());
        assert!(loaded.items.is_empty() && !loaded.locked && loaded.warning.is_some());
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .expect("damaged copy");
        assert_eq!(
            std::fs::read(kept.path()).unwrap(),
            b"not a valid vault file"
        );
    }

    #[test]
    fn without_a_key_the_file_stays_locked_in_place() {
        let dir = TempDir::new();
        save_vault(
            dir.path(),
            MEMORIES_ENC,
            &["a".to_string()],
            &key().unwrap(),
        )
        .unwrap();
        let before = std::fs::read(dir.path().join(MEMORIES_ENC)).unwrap();
        let loaded = load(dir.path(), &Err("denied".into()));
        assert!(loaded.locked && loaded.warning.is_some());
        assert_eq!(
            std::fs::read(dir.path().join(MEMORIES_ENC)).unwrap(),
            before
        );
    }
}
