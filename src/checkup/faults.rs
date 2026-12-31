use std::collections::HashSet;

const LONGEST: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Fault {
    pub path: String,
    pub line: usize,
    pub message: String,
    pub warning: bool,
}

fn number(text: &str) -> Option<(usize, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

fn is_path(text: &str) -> bool {
    let name = text.rsplit(['/', '\\']).next().unwrap_or(text);
    let kind = name.rsplit_once('.').map(|(_, kind)| kind);
    kind.is_some_and(|kind| (1..=6).contains(&kind.len()) && kind.chars().all(|c| c.is_ascii_alphanumeric())) && !text.contains("://")
}

fn told(path: &str, line: usize, message: &str) -> Option<Fault> {
    let path = path.trim().trim_start_matches("vet: ").trim_start_matches("--> ").trim_matches('"');
    let message = message.trim_start_matches([':', '-', ' ']).trim();
    let lower = message.to_lowercase();
    let quiet = ["note:", "help:", "info:", "information:", "hint:"].iter().any(|start| lower.starts_with(start));
    (is_path(path) && line > 0 && !message.is_empty() && !quiet).then(|| Fault {
        path: path.into(),
        line,
        message: message.chars().take(LONGEST).collect(),
        warning: lower.starts_with("warning") || lower.starts_with("warn"),
    })
}

fn with_colons(line: &str) -> Option<Fault> {
    line.match_indices(':').find_map(|(at, _)| {
        let (first, rest) = number(&line[at + 1..])?;
        let rest = rest.strip_prefix(':')?;
        let rest = number(rest).and_then(|(_, rest)| rest.strip_prefix([':', ' '])).unwrap_or(rest);
        told(&line[..at], first, rest)
    })
}

fn with_brackets(line: &str) -> Option<Fault> {
    line.match_indices('(').find_map(|(at, _)| {
        let (first, rest) = number(&line[at + 1..])?;
        let (inside, rest) = rest.split_once(')')?;
        let plain = inside.chars().all(|c| c.is_ascii_digit() || c == ',');
        let rest = rest.strip_prefix(':').filter(|_| plain)?;
        let rest = if rest.ends_with("proj]") { rest.rsplit_once(" [").map_or(rest, |(rest, _)| rest) } else { rest };
        told(&line[..at], first, rest)
    })
}

fn in_words(line: &str) -> Option<Fault> {
    if let Some((path, rest)) = line.split_once(": line ") {
        let (first, rest) = number(rest)?;
        return told(path, first, rest);
    }
    let (rest, last) = line.rsplit_once(" on line ")?;
    let (message, path) = rest.rsplit_once(" in ")?;
    told(path, number(last.trim())?.0, message)
}

fn traced(lines: &[&str]) -> Option<Fault> {
    let first = lines[0].trim();
    let raised = |line: &&&str| {
        let name = line.split(':').next().unwrap_or_default();
        !line.starts_with(' ') && (name.ends_with("Error") || name.ends_with("Exception"))
    };
    let deeper = |line: &&&str| line.trim_start().starts_with("File \"");
    let message = lines[1..].iter().take(8).take_while(|line| !deeper(line)).find(raised)?;
    if let Some(rest) = first.strip_prefix("File \"") {
        let (path, rest) = rest.split_once("\", line ")?;
        return told(path, number(rest)?.0, message);
    }
    let (path, line) = first.rsplit_once(':')?;
    told(path, line.parse().ok()?, message)
}

pub fn faults(text: &str) -> Vec<Fault> {
    let lines: Vec<&str> = text.lines().collect();
    let mut known = HashSet::new();
    let found = (0..lines.len()).filter_map(|at| {
        let line = lines[at].trim_end();
        with_brackets(line).or_else(|| with_colons(line)).or_else(|| in_words(line)).or_else(|| traced(&lines[at..]))
    });
    let mut found: Vec<Fault> = found.filter(|fault| known.insert(fault.clone())).collect();
    found.sort_by_key(|fault| fault.warning);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> (String, usize, String, bool) {
        let found = faults(text);
        assert_eq!(found.len(), 1, "{found:?}");
        let Fault { path, line, message, warning } = found[0].clone();
        (path, line, message, warning)
    }

    #[test]
    fn every_kind_of_checker_is_understood() {
        for (text, path, line, message, warning) in [
            ("src/a.rs:12:5: error[E0308]: mismatched types", "src/a.rs", 12, "error[E0308]: mismatched types", false),
            ("src/a.rs:3:9: warning: unused variable: `x`", "src/a.rs", 3, "warning: unused variable: `x`", true),
            ("src/app.ts(4,7): error TS2322: Type 'a' is wrong.", "src/app.ts", 4, "error TS2322: Type 'a' is wrong.", false),
            ("/w/P.cs(9,1): error CS1002: ; expected [/w/App.csproj]", "/w/P.cs", 9, "error CS1002: ; expected", false),
            ("vet: ./main.go:7:2: undefined: x", "./main.go", 7, "undefined: x", false),
            ("  /w/a.py:3:5 - error: \"y\" is not defined", "/w/a.py", 3, "error: \"y\" is not defined", false),
            ("a.py:10:1: F821 Undefined name `z`", "a.py", 10, "F821 Undefined name `z`", false),
            ("C:\\work\\a.c:3:5: error: expected ';'", "C:\\work\\a.c", 3, "error: expected ';'", false),
            ("run.sh: line 8: syntax error near unexpected token `fi'", "run.sh", 8, "syntax error near unexpected token `fi'", false),
            ("a.rb:3: syntax error, unexpected end-of-input", "a.rb", 3, "syntax error, unexpected end-of-input", false),
            ("PHP Parse error:  syntax error, unexpected '}' in /w/a.php on line 5", "/w/a.php", 5, "PHP Parse error:  syntax error, unexpected '}'", false),
        ] {
            assert_eq!(one(text), (path.into(), line, message.into(), warning), "{text}");
        }
    }

    #[test]
    fn an_error_told_over_several_lines_is_one() {
        let python = "  File \"/w/a.py\", line 2\n    print(\n         ^\nSyntaxError: '(' was never closed\n";
        assert_eq!(one(python), ("/w/a.py".into(), 2, "SyntaxError: '(' was never closed".into(), false));
        let traced = format!("Traceback (most recent call last):\n  File \"/lib/ast.py\", line 46, in parse\n    compile()\n{python}");
        assert_eq!(one(&traced).0, "/w/a.py");
        let node = "/w/a.js:3\nlet = 4 4\n        ^\n\nSyntaxError: Unexpected number\n    at wrapSafe (node:internal/modules/cjs/loader:1378:20)\n";
        assert_eq!(one(node), ("/w/a.js".into(), 3, "SyntaxError: Unexpected number".into(), false));
    }

    #[test]
    fn plain_words_are_not_faults_and_errors_come_first() {
        assert!(faults("Finished in 3:20 minutes\nSee https://a.b/c.html:80:1: x\nCompiling app v1.0 (/w)\n12:30:01: started").is_empty());
        let found = faults("a.rs:1:1: warning: one\nb.rs:2:1: error: two\nb.rs:2:1: error: two");
        assert_eq!(found.iter().map(|fault| fault.line).collect::<Vec<_>>(), [2, 1]);
    }
}
