use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::pattern::Pattern;

const MOST: u64 = 256 * 1024;

struct Rule {
    pattern: Pattern,
    folders: bool,
    back: bool,
}

struct Layer {
    folder: PathBuf,
    rules: Vec<Rule>,
    above: Ignored,
}

#[derive(Clone, Default)]
pub struct Ignored(Option<Arc<Layer>>);

fn rule(line: &str) -> Option<Rule> {
    let line = line.strip_suffix("\\ ").map_or_else(|| line.trim_end().to_string(), |line| format!("{line} "));
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (back, line) = line.strip_prefix('!').map_or((false, line.as_str()), |rest| (true, rest));
    let line = line.strip_prefix("\\#").map_or_else(|| line.to_string(), |rest| format!("#{rest}"));
    let (folders, line) = line.strip_suffix('/').map_or((false, line.as_str()), |rest| (true, rest));
    let pattern = Pattern::new(line, cfg!(target_os = "linux") || cfg!(target_os = "android"));
    let pattern = if line.contains('/') { pattern } else { pattern.anywhere() };
    (!line.is_empty()).then_some(Rule { pattern, folders, back })
}

fn rules(file: &Path) -> Vec<Rule> {
    let small = file.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= MOST);
    let text = if small { std::fs::read(file).unwrap_or_default() } else { Vec::new() };
    String::from_utf8_lossy(&text).lines().filter_map(rule).collect()
}

impl Ignored {
    pub fn above(folder: &Path, root: &Path) -> Self {
        let mut line: Vec<&Path> = folder.ancestors().take_while(|place| place.starts_with(root) && *place != root).collect();
        line.reverse();
        line.into_iter().fold(Self::default(), |known, place| known.inside(place))
    }

    pub fn inside(&self, folder: &Path) -> Self {
        let mut found = rules(&folder.join(".gitignore"));
        if folder.join(".git").is_dir() {
            found.splice(0..0, rules(&folder.join(".git/info/exclude")));
        }
        if found.is_empty() {
            return self.clone();
        }
        Self(Some(Arc::new(Layer { folder: folder.to_path_buf(), rules: found, above: self.clone() })))
    }

    pub fn holds(&self, path: &Path, folder: bool) -> bool {
        let mut at = self;
        while let Some(layer) = &at.0 {
            if let Ok(inner) = path.strip_prefix(&layer.folder) {
                let inner: Vec<_> = inner.components().map(|part| part.as_os_str().to_string_lossy()).collect();
                let inner = inner.join("/");
                let last = layer.rules.iter().rev().find(|rule| (folder || !rule.folders) && rule.pattern.fits(&inner));
                if let Some(rule) = last {
                    return !rule.back;
                }
            }
            at = &layer.above;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn what_a_project_leaves_out_is_left_out() {
        let folder = TempDir::new();
        let top = folder.path();
        std::fs::create_dir_all(top.join("app/deep")).unwrap();
        std::fs::write(top.join(".gitignore"), "# made by tools\n/target\nbuild/\n*.log\n!keep.log\ndocs/*.html\n\\#odd\n").unwrap();
        std::fs::write(top.join("app/.gitignore"), "!loud.log\nsecret.txt\n").unwrap();
        let above = Ignored::default().inside(top);
        let inner = above.inside(&top.join("app"));
        let holds = |rules: &Ignored, path: &str, folder| rules.holds(&top.join(path), folder);
        assert!(holds(&above, "target", true) && !holds(&above, "app/target", true));
        assert!(holds(&above, "app/build", true) && !holds(&above, "app/build", false));
        assert!(holds(&above, "deep/a.log", false) && !holds(&above, "keep.log", false));
        assert!(holds(&above, "docs/a.html", false) && !holds(&above, "docs/in/a.html", false));
        assert!(holds(&above, "#odd", false) && !holds(&above, "src/main.rs", false));
        assert!(holds(&inner, "app/secret.txt", false) && !holds(&inner, "app/loud.log", false));
        assert!(holds(&inner, "app/other.log", false));
        let started = Ignored::above(&top.join("app/deep"), top.parent().unwrap());
        assert!(holds(&started, "app/deep/x.log", false) && holds(&started, "app/deep/secret.txt", false));
    }
}
