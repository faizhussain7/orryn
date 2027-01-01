use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::ignored::Ignored;
use super::inside::away;
use super::{Root, at};

const KINDS: &[&str] = &[
    "bash", "c", "cc", "cjs", "clj", "cpp", "cs", "css", "cxx", "dart", "ex", "exs", "fs", "go", "gradle", "groovy", "h", "hpp", "hs", "html",
    "ipynb", "java", "jl", "js", "jsx", "kt", "kts", "less", "lua", "m", "mjs", "ml", "mm", "mts", "php", "pl", "proto", "ps1", "py", "pyi", "r",
    "rb", "rs", "sass", "scala", "scss", "sh", "sol", "sql", "svelte", "swift", "tf", "toml", "ts", "tsx", "vb", "vue", "zig", "zsh",
];
const TOPS: &[&str] = &[
    ".git", "Cargo.toml", "package.json", "pyproject.toml", "setup.py", "go.mod", "pom.xml", "settings.gradle", "settings.gradle.kts", "Package.swift",
    "composer.json", "Gemfile", "CMakeLists.txt",
];
const MAKES: &[&str] = &[
    "#define", "actor", "class", "def", "defmodule", "defn", "enum", "fn", "fun", "func", "function", "function*", "interface", "macro_rules!", "message",
    "mod", "module", "namespace", "object", "protocol", "record", "service", "struct", "sub", "table", "trait", "type", "typealias", "union", "view",
];
const HOLDS: &[&str] = &["const", "final", "let", "local", "mut", "static", "val", "var"];
const FLOW: &[&str] = &["await", "case", "catch", "else", "for", "if", "in", "match", "new", "not", "return", "switch", "throw", "until", "while", "yield"];
const BRACED: &[&str] = &[
    "bash", "c", "cc", "cjs", "cpp", "cs", "cxx", "dart", "groovy", "h", "hpp", "java", "js", "jsx", "m", "mjs", "mm", "mts", "sh", "svelte", "ts", "tsx",
    "vue", "zsh",
];
const BYTES: u64 = 2 << 20;
const PATIENCE: Duration = Duration::from_secs(8);
const VISITED: usize = 200_000;
const SHOWN_MADE: usize = 3;
const SHOWN_USED: usize = 24;
const AROUND: usize = 10;
const LETTERS: usize = 200;

pub fn page(path: &Path) -> bool {
    path.extension().is_some_and(|kind| ["html", "htm", "xhtml"].iter().any(|page| kind.eq_ignore_ascii_case(page)))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Names {
    pub place: String,
    pub made: Vec<Spot>,
    pub all_made: usize,
    pub used: Vec<Spot>,
    pub all_used: usize,
    pub left: usize,
}

fn part_of_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn wanted(asked: &str) -> Option<(String, Option<String>)> {
    let asked = asked.trim().trim_matches(['`', '"', '\'']);
    let asked = asked.split(['(', '<']).next().unwrap_or(asked).trim_end_matches('!');
    let mut parts = asked.split(|c: char| !part_of_name(c)).filter(|part| !part.is_empty()).rev();
    let name = parts.next()?.to_string();
    Some((name, parts.next().map(str::to_string)))
}

fn spots<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    line.match_indices(name).map(|(at, _)| at).filter(move |at| {
        let before = line[..*at].chars().next_back().is_some_and(part_of_name);
        let after = line[at + name.len()..].chars().next().is_some_and(part_of_name);
        !before && !after
    })
}

fn remark(line: &str) -> bool {
    let line = line.trim_start();
    ["//", "/*", "* ", "--", "<!--", "%", "\"\"\""].iter().any(|start| line.starts_with(start)) || line.starts_with('#') && !line.starts_with("#define")
}

fn without_types(before: &str) -> &str {
    let before = before.trim_end();
    if !before.ends_with('>') || before.ends_with("->") || before.ends_with("=>") {
        return before;
    }
    let mut open = 0;
    let start = before.char_indices().rev().find(|(_, c)| {
        open += i32::from(*c == '>') - i32::from(*c == '<');
        open == 0
    });
    start.map_or(before, |(at, _)| before[..at].trim_end())
}

fn makes(line: &str, at: usize, name: &str, kind: &str) -> Option<bool> {
    if remark(line) {
        return None;
    }
    let (before, after) = (&line[..at], line[at + name.len()..].trim_start());
    let indented = line.starts_with(char::is_whitespace);
    let gives = after.strip_prefix('=').is_some_and(|rest| !rest.starts_with(['=', '~', '>']));
    let value = after.trim_start_matches([':', '=', ' ']);
    let works = ["function", "async ", "lambda", "class "].iter().any(|start| value.starts_with(start)) || value.starts_with('(') && value.contains("=>");
    if ["css", "scss", "less", "sass"].contains(&kind) {
        return (before.trim_start().is_empty() || before.trim_end() == before && before.trim_start().len() == 1)
            .then(|| before.ends_with(['.', '#', '$', '@', '%']) && (line.contains('{') || line.trim_end().ends_with(',') || after.starts_with(':')))
            .filter(|made| *made);
    }
    let bare = without_types(before);
    let bare = if bare.ends_with('.') && ["kt", "kts", "swift"].contains(&kind) {
        bare.trim_end_matches(|c: char| !c.is_whitespace()).trim_end()
    } else {
        bare
    };
    let words: Vec<&str> = bare.split_whitespace().collect();
    let last = words.last().copied().unwrap_or_default();
    if !before.ends_with(['.', ':']) || bare.len() < before.len() && !before.trim_end().ends_with([':', '.']) || ["kt", "kts", "swift"].contains(&kind) {
        if MAKES.contains(&last) || kind == "go" && bare.trim_start().starts_with("func (") && bare.ends_with(')') {
            return Some(true);
        }
        if HOLDS.contains(&last) {
            return Some(works && gives);
        }
    }
    if before.ends_with(['.', '"', '\'', '/', '-', '(', ',']) {
        return None;
    }
    if works && (gives || after.starts_with(':')) && words.is_empty() {
        return Some(true);
    }
    if kind == "go" && after.starts_with(":=") || gives && !indented && words.is_empty() {
        return Some(false);
    }
    let quiet = !before.contains(['=', '(', '.', '"', '\'', ',', ';', '{', '?']) && !words.iter().any(|word| FLOW.contains(word));
    let opens = after.starts_with('(') && line.trim_end().ends_with('{') && !after.contains(");");
    (BRACED.contains(&kind) && opens && quiet).then_some(true)
}

fn cut(line: &str) -> String {
    let line = line.trim_end();
    let short: String = line.chars().take(LETTERS).collect();
    if short.len() < line.len() { format!("{short}…") } else { short }
}

fn block(lines: &[&str], at: usize) -> String {
    let deep = |line: &str| line.len() - line.trim_start().len();
    let own = deep(lines[at]);
    let mut end = at + 1;
    while end < lines.len() && end < at + AROUND {
        let line = lines[end];
        end += 1;
        if !line.trim().is_empty() && deep(line) <= own {
            if !line.trim_start().starts_with(['}', ')', ']']) && end - at > 2 {
                end -= 1;
            }
            break;
        }
    }
    let shown: Vec<String> = lines[at..end].iter().map(|line| cut(line.get(own.min(deep(line))..).unwrap_or(line))).collect();
    shown.join("\n").trim_end().to_string()
}

struct Found {
    rank: usize,
    spot: Spot,
}

fn look_in(text: &str, path: &str, kind: &str, (name, holder): (&str, Option<&str>), made: &mut Vec<Found>, used: &mut Vec<Spot>) {
    let lines: Vec<&str> = text.lines().collect();
    let held = holder.is_none_or(|holder| lines.iter().any(|line| spots(line, holder).any(|at| makes(line, at, holder, kind).is_some() || line.trim_start().starts_with("impl"))));
    for (number, line) in lines.iter().enumerate() {
        let mut places = spots(line, name).peekable();
        if places.peek().is_none() {
            continue;
        }
        let spot = |text| Spot { path: path.into(), line: number + 1, text };
        match places.find_map(|at| makes(line, at, name, kind)) {
            Some(main) => made.push(Found { rank: usize::from(!main) + 2 * usize::from(!held), spot: spot(block(&lines, number)) }),
            None => used.push(spot(cut(line.trim_start()))),
        }
    }
}

fn top<'a>(root: &Root, path: &'a Path) -> &'a Path {
    let near = path.parent().unwrap_or(path);
    let inside = || near.ancestors().take_while(|folder| folder.starts_with(&root.path) && *folder != root.path);
    let repository = inside().find(|folder| folder.join(".git").exists());
    repository.or_else(|| inside().filter(|folder| TOPS.iter().any(|top| folder.join(top).exists())).last()).unwrap_or(near)
}

fn walk(root: &Root, start: &Path, mut each: impl FnMut(&Path, &str)) -> usize {
    let started = Instant::now();
    let rules = Ignored::above(start.parent().unwrap_or(start), &root.path);
    let mut folders = VecDeque::from([(start.to_path_buf(), rules)]);
    let (mut left, mut visited) = (0, 0);
    while let Some((folder, rules)) = folders.pop_front() {
        if visited > VISITED || started.elapsed() > PATIENCE {
            left += 1;
            continue;
        }
        let rules = rules.inside(&folder);
        let mut items: Vec<_> = std::fs::read_dir(&folder).into_iter().flatten().flatten().collect();
        items.sort_by_key(std::fs::DirEntry::file_name);
        for item in items {
            visited += 1;
            let (path, Ok(kind)) = (item.path(), item.file_type()) else {
                continue;
            };
            if super::private(&item.file_name().to_string_lossy()) || kind.is_symlink() || rules.holds(&path, kind.is_dir()) {
                continue;
            }
            if kind.is_dir() {
                folders.push_back((path, rules.clone()));
                continue;
            }
            let end = path.extension().map(|end| end.to_string_lossy().to_lowercase()).unwrap_or_default();
            let fits = KINDS.contains(&end.as_str()) && item.metadata().is_ok_and(|meta| meta.len() <= BYTES && !away(&meta));
            if fits {
                each(&path, &end);
            }
        }
    }
    left
}

fn look(root: &Root, start: PathBuf, asked: &str) -> Result<Names, String> {
    let (name, holder) = wanted(asked).ok_or("Say which name to look for")?;
    let start = if start.is_dir() { start } else { top(root, &start).to_path_buf() };
    if start == root.path && root.lead.is_empty() {
        return Err("Say in which project to look, with the path of its folder or of a file in it".into());
    }
    let (mut made, mut used) = (Vec::new(), Vec::new());
    let left = walk(root, &start, |path, kind| {
        let Ok(text) = std::fs::read(path) else {
            return;
        };
        let text = String::from_utf8_lossy(&text);
        if text.contains(&name) {
            look_in(&text, &root.shown(path), kind, (&name, holder.as_deref()), &mut made, &mut used);
        }
    });
    made.sort_by_key(|found| found.rank);
    let best = made.first().map_or(0, |found| found.rank);
    let (made, other): (Vec<Found>, Vec<Found>) = made.into_iter().partition(|found| found.rank <= best.max(1));
    used.extend(other.into_iter().map(|found| Spot { text: found.spot.text.lines().next().unwrap_or_default().into(), ..found.spot }));
    let mut names = Names { place: root.shown(&start), all_made: made.len(), all_used: used.len(), left, ..Names::default() };
    names.made = made.into_iter().take(SHOWN_MADE).map(|found| found.spot).collect();
    names.used = used.into_iter().take(SHOWN_USED).collect();
    Ok(names)
}

pub fn names(asked: &str, place: &str) -> Result<Names, String> {
    let (root, start) = at(place, None)?;
    look(&root, start, asked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn project(files: &[(&str, &str)]) -> (TempDir, Root) {
        let dir = TempDir::new();
        let root = Root::plain(dir.path().canonicalize().unwrap());
        for (path, text) in files {
            let path = root.path.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        (dir, root)
    }

    fn kind_of(line: &str, name: &str, kind: &str) -> Option<bool> {
        spots(line, name).find_map(|at| makes(line, at, name, kind))
    }

    #[test]
    fn the_line_that_makes_a_name_is_told_from_the_ones_that_use_it() {
        let made = [
            ("pub(crate) async fn load(path: &Path) -> Text {", "load", "rs"),
            ("pub struct Page<'a> {", "Page", "rs"),
            ("macro_rules! ready {", "ready", "rs"),
            ("export default async function load(url) {", "load", "ts"),
            ("export const load = async (url) => {", "load", "ts"),
            ("  load(url: string): Promise<Page> {", "load", "ts"),
            ("  load: function (url) {", "load", "js"),
            ("    def load(self, url):", "load", "py"),
            ("class Page(Base):", "Page", "py"),
            ("func (p *Page) Load(url string) error {", "Load", "go"),
            ("type Page struct {", "Page", "go"),
            ("    public static <T> List<T> load(String url) {", "load", "java"),
            ("    private suspend fun <T> load(url: String): T {", "load", "kt"),
            ("fun String.load(): Page =", "load", "kt"),
            ("data class Page(val url: String)", "Page", "kt"),
            ("static int load(const char *url) {", "load", "c"),
            ("#define LIMIT 40", "LIMIT", "h"),
            ("load() {", "load", "sh"),
            (".page, .sheet {", "page", "css"),
            ("message Page {", "Page", "proto"),
        ];
        for (line, name, kind) in made {
            assert_eq!(kind_of(line, name, kind), Some(true), "{line}");
        }
        for (line, name, kind) in [("let page = load();", "page", "rs"), ("LIMIT = 40", "LIMIT", "py"), ("page := load()", "page", "go"), ("const LIMIT = 40;", "LIMIT", "ts")] {
            assert_eq!(kind_of(line, name, kind), Some(false), "{line}");
        }
        let used = [
            ("    let page = load(path);", "load", "rs"),
            ("    if load(path) {", "load", "c"),
            ("    } else if (load(url)) {", "load", "js"),
            ("    return load(url, () => {", "load", "ts"),
            ("    self.load(url)", "load", "py"),
            ("    page.load = other", "load", "py"),
            ("    if load == other:", "load", "py"),
            ("// fn load() is gone", "load", "rs"),
            ("# def load():", "load", "py"),
            ("use crate::files::load;", "load", "rs"),
            ("fn upload() {", "load", "rs"),
        ];
        for (line, name, kind) in used {
            assert_eq!(kind_of(line, name, kind), None, "{line}");
        }
    }

    #[test]
    fn a_name_is_followed_through_its_project() {
        let (_dir, root) = project(&[
            ("app/.git/config", ""),
            ("app/.gitignore", "target\n"),
            ("app/src/page.rs", "pub struct Page;\n\nimpl Page {\n    pub fn load() -> Self {\n        Page\n    }\n}\n"),
            ("app/src/other.rs", "pub fn load() {}\n"),
            ("app/src/main.rs", "fn main() {\n    Page::load();\n}\n"),
            ("app/target/made.rs", "fn load() {}\n"),
            ("app/notes.txt", "load\n"),
            ("else/a.rs", "fn load() {}\n"),
        ]);
        let found = look(&root, root.path.join("app/src/main.rs"), "Page::load()").unwrap();
        assert_eq!((found.place.as_str(), found.all_made, found.left), ("app", 1, 0));
        assert_eq!(found.made[0], Spot { path: "app/src/page.rs".into(), line: 4, text: "pub fn load() -> Self {\n    Page\n}".into() });
        let used: Vec<(&str, usize)> = found.used.iter().map(|spot| (spot.path.as_str(), spot.line)).collect();
        assert_eq!(used, [("app/src/main.rs", 2), ("app/src/other.rs", 1)]);
        assert_eq!(look(&root, root.path.join("app"), "load").unwrap().all_made, 2);
        assert!(look(&root, root.path.clone(), "load").is_err());
    }
}
