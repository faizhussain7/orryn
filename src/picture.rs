use std::path::{Path, PathBuf};
use std::time::Duration;

const MOST_BYTES: u64 = 10_000_000;
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
const KINDS: &[&str] = if cfg!(target_os = "android") {
    &["png", "jpg", "jpeg", "gif", "webp"]
} else {
    &["png", "jpg", "jpeg", "gif"]
};

fn ending(path: &Path) -> String {
    path.extension()
        .map(|end| end.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn kind(bytes: &[u8]) -> Option<&'static str> {
    let found = match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "webp",
        _ => return None,
    };
    KINDS.contains(&found).then_some(found)
}

pub fn local(asked: &str) -> bool {
    ["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp"]
        .contains(&ending(Path::new(asked.trim())).as_str())
}

fn folder() -> Result<PathBuf, String> {
    let folder = crate::paths::data_dir().join("notice-pictures");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let stale = old
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT));
        if stale {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(folder)
}

pub fn find(asked: &str, web: bool) -> Result<PathBuf, String> {
    let asked = asked.trim();
    let bytes = if local(asked) {
        let path = crate::files::picture(asked)?;
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > MOST_BYTES {
            return Err("That picture is too large for a notification".into());
        }
        vec![std::fs::read(&path).map_err(|e| e.to_string())?]
    } else if web {
        crate::web::find_images(asked, 4)
            .into_iter()
            .map(|image| image.bytes.to_vec())
            .collect()
    } else {
        return Err("Web search is off in Settings, so no picture could be looked up".into());
    };
    if bytes.is_empty() {
        return Err(format!("No picture of {asked} was found"));
    }
    let (end, bytes) = bytes
        .into_iter()
        .filter(|bytes| bytes.len() as u64 <= MOST_BYTES)
        .find_map(|bytes| kind(&bytes).map(|end| (end, bytes)))
        .ok_or("That kind of picture cannot be shown in a notification")?;
    let path = folder()?.join(format!("{}.{end}", uuid::Uuid::new_v4()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
