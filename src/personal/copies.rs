use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::Document;
use crate::crypto::VaultKey;
use crate::storage::write_atomic;

const FOLDER: &str = "papers";

fn path(dir: &Path, id: &str) -> PathBuf {
    let name: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    dir.join(FOLDER).join(format!("{name}.enc"))
}

pub fn here(dir: &Path, id: &str) -> bool {
    path(dir, id).exists()
}

pub fn save(dir: &Path, id: &str, bytes: &[u8], key: &VaultKey) -> Result<(), String> {
    std::fs::create_dir_all(dir.join(FOLDER)).map_err(|e| e.to_string())?;
    write_atomic(&path(dir, id), &key.encrypt(bytes)?).map_err(|e| e.to_string())
}

pub fn read(dir: &Path, id: &str, key: &VaultKey) -> Result<Arc<[u8]>, String> {
    let sealed = std::fs::read(path(dir, id)).map_err(|_| "The copy of this document is not on this device".to_string())?;
    key.decrypt(&sealed).map(Into::into)
}

pub fn save_new(dir: &Path, papers: &[Document], key: &VaultKey) -> Result<(), String> {
    let copies = papers.iter().flat_map(|paper| &paper.copies);
    copies
        .filter(|copy| !copy.bytes.is_empty() && !here(dir, &copy.id))
        .try_for_each(|copy| save(dir, &copy.id, &copy.bytes, key))
}

pub fn prune(dir: &Path, papers: &[Document]) {
    let Ok(files) = std::fs::read_dir(dir.join(FOLDER)) else {
        return;
    };
    let kept: HashSet<PathBuf> = papers.iter().flat_map(|paper| &paper.copies).map(|copy| path(dir, &copy.id)).collect();
    for file in files.flatten().map(|file| file.path()).filter(|file| !kept.contains(file)) {
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod tests {
    use super::super::Copy;
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn a_copy_is_locked_on_disk_and_goes_away_with_its_document() {
        let (dir, key) = (TempDir::new(), VaultKey::from_bytes([3; 32]));
        let copy = Copy::new("id.jpg", b"a private scan".to_vec().into());
        let id = copy.id.clone();
        let papers = [Document { copies: vec![copy], ..Document::default() }];
        save_new(dir.path(), &papers, &key).unwrap();
        let sealed = std::fs::read(path(dir.path(), &id)).unwrap();
        assert!(!sealed.windows(7).any(|part| part == b"private"));
        assert_eq!(&read(dir.path(), &id, &key).unwrap()[..], b"a private scan");
        assert!(read(dir.path(), &id, &VaultKey::from_bytes([4; 32])).is_err());
        prune(dir.path(), &papers);
        assert!(here(dir.path(), &id));
        prune(dir.path(), &[]);
        assert!(!here(dir.path(), &id));
    }
}
