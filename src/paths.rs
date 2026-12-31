use std::path::PathBuf;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn app_root() -> PathBuf {
    let base = crate::platform::status::files_dir()
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("orryn-mfhapps"));
    let root = base.join("orryn");
    let _ = std::fs::create_dir_all(&root);
    root
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn app_root() -> PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = dirs::data_local_dir()
            .map(|d| d.join("Orryn"))
            .unwrap_or_else(|| std::env::temp_dir().join("orryn-mfhapps"));
        migrate_from_temp(&root);
        let _ = std::fs::create_dir_all(&root);
        root
    })
    .clone()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn migrate_from_temp(root: &std::path::Path) {
    if !cfg!(any(target_os = "macos", target_os = "windows")) || root.exists() {
        return;
    }
    let old = std::env::temp_dir().join("orryn-mfhapps");
    if old.is_dir() && old != root {
        let _ = std::fs::rename(old, root);
    }
}

pub fn models_dir() -> PathBuf {
    let dir = app_root().join("models");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn kept_root() -> PathBuf {
    if cfg!(test) { std::env::temp_dir().join("orryn-tests") } else { app_root() }
}

pub fn data_dir() -> PathBuf {
    let dir = kept_root().join("data");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn bench_dir() -> PathBuf {
    let dir = kept_root().join("bench");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
