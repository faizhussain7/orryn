use std::path::Path;

use super::{Root, allowed, root_of};

const NAMES: &[&str] = &["AGENTS.md", "CLAUDE.md"];
const DEEPEST: usize = 12;
const MOST: usize = if cfg!(target_os = "android") { 2_500 } else { 8_000 };

pub struct Ways {
    pub path: String,
    pub text: String,
}

fn told(root: &Root, folder: &Path) -> Option<Ways> {
    NAMES.iter().find_map(|name| {
        let path = folder.join(name);
        let real = path.canonicalize().ok().filter(|real| real.starts_with(&root.path) && real.is_file())?;
        let text = std::fs::read_to_string(real).ok()?;
        let text = text.trim();
        let start: String = text.chars().take(MOST).collect();
        let text = if start.len() < text.len() { format!("{start}\n[The rest is in the file]") } else { start };
        (!text.is_empty()).then(|| Ways { path: root.shown(&path), text })
    })
}

fn above(root: &Root, place: &Path) -> Vec<Ways> {
    let start = if place.is_dir() { Some(place) } else { place.parent() };
    let mut found = Vec::new();
    for folder in start.into_iter().flat_map(Path::ancestors).take(DEEPEST) {
        if folder == root.path || !folder.starts_with(&root.path) {
            break;
        }
        found.extend(told(root, folder));
        if folder.join(".git").exists() {
            break;
        }
    }
    found.reverse();
    found
}

pub fn ways(asked: &str) -> Vec<Ways> {
    let Ok((root, asked)) = root_of(asked) else {
        return Vec::new();
    };
    let place = root.path.join(asked.trim_start_matches("~/")).canonicalize();
    place.ok().filter(|place| allowed(&root.path, place)).map(|place| above(&root, &place)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn the_notes_of_a_project_are_found_from_inside_it() {
        let dir = TempDir::new();
        let root = Root { path: dir.path().canonicalize().unwrap(), lead: "" };
        let put = |path: &str, text: &str| {
            let path = root.path.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put("AGENTS.md", "the home folder is not a project");
        put("work/CLAUDE.md", "outside the project");
        put("work/site/.git/HEAD", "x");
        put("work/site/AGENTS.md", "Run npm test");
        put("work/site/CLAUDE.md", "not this one");
        put("work/site/src/CLAUDE.md", "Two spaces");
        put("work/site/src/a/b.js", "x");
        let read = |place: &str| above(&root, &root.path.join(place)).into_iter().map(|one| (one.path, one.text)).collect::<Vec<_>>();
        let site = ("work/site/AGENTS.md".to_string(), "Run npm test".to_string());
        assert_eq!(read("work/site/src/a/b.js"), [site.clone(), ("work/site/src/CLAUDE.md".into(), "Two spaces".into())]);
        assert_eq!(read("work/site"), [site]);
        assert_eq!(read("work"), [("work/CLAUDE.md".to_string(), "outside the project".to_string())]);
        assert!(read("").is_empty());
    }
}
