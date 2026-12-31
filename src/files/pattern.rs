const WAYS: usize = 64;

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Any,
    Name(Vec<char>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    ways: Vec<Vec<Part>>,
    exact: bool,
}

pub fn is(text: &str) -> bool {
    text.contains(['*', '?']) || text.contains('{') && text.contains('}') || text.contains('[') && text.contains(']')
}

fn spelled(text: &str) -> Vec<String> {
    let mut ways = vec![String::new()];
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|at| open + at) else {
            break;
        };
        let choices: Vec<&str> = rest[open + 1..close].split(',').collect();
        let before = &rest[..open];
        ways = ways.iter().flat_map(|way| choices.iter().map(move |choice| format!("{way}{before}{choice}"))).take(WAYS).collect();
        rest = &rest[close + 1..];
    }
    ways.iter_mut().for_each(|way| way.push_str(rest));
    ways
}

fn listed(set: &[char], letter: char) -> Option<(bool, usize)> {
    let turned = matches!(set.first(), Some('!' | '^'));
    let from = usize::from(turned);
    let close = set.iter().skip(from + 1).position(|c| *c == ']')? + from + 1;
    let inside = &set[from..close];
    let mut at = 0;
    let mut held = false;
    while at < inside.len() {
        if at + 2 < inside.len() && inside[at + 1] == '-' {
            held |= (inside[at]..=inside[at + 2]).contains(&letter);
            at += 3;
        } else {
            held |= inside[at] == letter;
            at += 1;
        }
    }
    Some((held != turned, close + 1))
}

fn one(pattern: &[char], letter: char) -> Option<usize> {
    match pattern.first()? {
        '?' => Some(1),
        '[' => match listed(&pattern[1..], letter) {
            Some((held, size)) => held.then_some(size + 1),
            None => (letter == '[').then_some(1),
        },
        '\\' if pattern.len() > 1 => (pattern[1] == letter).then_some(2),
        plain => (*plain == letter).then_some(1),
    }
}

fn name_fits(pattern: &[char], name: &[char]) -> bool {
    let (mut at, mut read) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while read < name.len() {
        if pattern.get(at) == Some(&'*') {
            star = Some((at, read));
            at += 1;
        } else if let Some(size) = one(&pattern[at..], name[read]) {
            at += size;
            read += 1;
        } else if let Some((from, held)) = star {
            star = Some((from, held + 1));
            (at, read) = (from + 1, held + 1);
        } else {
            return false;
        }
    }
    pattern[at..].iter().all(|c| *c == '*')
}

fn path_fits(parts: &[Part], names: &[Vec<char>]) -> bool {
    let mut open = vec![false; names.len() + 1];
    open[0] = true;
    for part in parts {
        let mut next = vec![false; names.len() + 1];
        match part {
            Part::Any => {
                let mut seen = false;
                for (at, now) in next.iter_mut().enumerate() {
                    seen |= open[at];
                    *now = seen;
                }
            }
            Part::Name(pattern) => {
                for (at, name) in names.iter().enumerate() {
                    next[at + 1] = open[at] && name_fits(pattern, name);
                }
            }
        }
        open = next;
    }
    open[names.len()]
}

impl Pattern {
    pub fn new(text: &str, exact: bool) -> Self {
        let text = if exact { text.to_string() } else { text.to_lowercase() };
        let ways = spelled(&text).into_iter().map(|way| {
            let names = way.split('/').filter(|name| !name.is_empty() && *name != ".");
            names.map(|name| if name == "**" { Part::Any } else { Part::Name(name.chars().collect()) }).collect()
        });
        Self { ways: ways.collect(), exact }
    }

    pub fn anywhere(mut self) -> Self {
        for way in self.ways.iter_mut().filter(|way| way.len() == 1) {
            way.insert(0, Part::Any);
        }
        self
    }

    pub fn fits(&self, path: &str) -> bool {
        let path = if self.exact { path.to_string() } else { path.to_lowercase() };
        let names: Vec<Vec<char>> = path.split('/').filter(|name| !name.is_empty()).map(|name| name.chars().collect()).collect();
        self.ways.iter().any(|way| path_fits(way, &names))
    }
}

pub struct Line(Vec<char>);

impl Line {
    pub fn new(text: &str) -> Self {
        let text = text.trim_matches('*').trim();
        let plain = text.chars().flat_map(|c| if matches!(c, '?' | '[' | '\\') { vec!['\\', c] } else { vec![c] });
        Self(std::iter::once('*').chain(plain).chain(['*']).collect())
    }

    pub fn fits(&self, line: &str) -> bool {
        name_fits(&self.0, &line.chars().collect::<Vec<_>>())
    }
}

pub fn split(text: &str) -> (String, String) {
    let text = text.replace('\\', "/");
    let names: Vec<&str> = text.split('/').collect();
    let first = names.iter().position(|name| is(name)).unwrap_or(names.len() - 1);
    (names[..first].join("/"), names[first..].join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(pattern: &str, path: &str) -> bool {
        Pattern::new(pattern, false).anywhere().fits(path)
    }

    #[test]
    fn a_pattern_finds_names_and_places() {
        for (pattern, path) in [
            ("*.pdf", "Work/2026/Invoice 4.PDF"),
            ("src/**/*.rs", "src/ui/cards/changed.rs"),
            ("src/**/*.rs", "src/main.rs"),
            ("**/tests/*", "a/b/tests/one"),
            ("*.{jpg,png}", "Photos/sea.png"),
            ("IMG_[0-9][0-9]?.*", "x/img_204.heic"),
            ("[!a]*.txt", "b.txt"),
            ("résumé*.doc?", "Résumé final.docx"),
            ("Work/*/notes.md", "Work/June/notes.md"),
        ] {
            assert!(fits(pattern, path), "{pattern} {path}");
        }
        for (pattern, path) in [
            ("*.pdf", "a.pdf.txt"),
            ("src/*.rs", "src/ui/mod.rs"),
            ("[!a]*.txt", "a.txt"),
            ("Work/*/notes.md", "Work/notes.md"),
            ("*.{jpg,png}", "sea.gif"),
        ] {
            assert!(!fits(pattern, path), "{pattern} {path}");
        }
    }

    #[test]
    fn a_hard_pattern_ends_quickly() {
        let started = std::time::Instant::now();
        assert!(!fits(&"*a".repeat(60), &"a".repeat(59)));
        assert!(!fits(&"**/*a/".repeat(30), &"b/".repeat(200)));
        assert!(started.elapsed().as_secs() < 2);
        assert!(Pattern::new(&"{a,b}".repeat(30), true).ways.len() <= WAYS);
    }

    #[test]
    fn the_plain_start_of_a_pattern_is_the_folder() {
        assert_eq!(split("Work/app/**/*.rs"), ("Work/app".into(), "**/*.rs".into()));
        assert_eq!(split("*.pdf"), (String::new(), "*.pdf".into()));
        assert_eq!(split("Work\\*.pdf"), ("Work".into(), "*.pdf".into()));
        assert!(is("a*") && is("a?") && is("{a,b}") && is("[ab]") && !is("report (final) [1") && !is("a.txt"));
    }

    #[test]
    fn a_star_in_a_text_stands_for_anything_in_the_line() {
        let line = Line::new("fn *_size(");
        assert!(line.fits("pub fn human_size(bytes: u64)") && !line.fits("fn size(") && !line.fits("human_size("));
        assert!(Line::new("list[0]*?").fits("let a = list[0].b()?;") && !Line::new("list[0]*?").fits("list0?"));
    }

    #[test]
    fn broken_patterns_are_read_as_plain_text() {
        assert!(fits("a[b", "a[b") && !fits("a[b", "ab"));
        assert!(fits("{a", "{a"));
    }
}
