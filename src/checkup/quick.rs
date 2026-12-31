use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::plan::kind;
use super::{Fault, faults, program};

const PATIENCE: Duration = Duration::from_secs(4);
const MOST: u64 = 2 << 20;
const READS: &str = "import ast,sys;ast.parse(open(sys.argv[1],encoding='utf-8-sig').read(),sys.argv[1])";
const LOOSE: &[&str] = &["tsconfig", "jsconfig", "devcontainer", "settings", "launch", "tasks", "extensions", "keybindings"];

fn inside(path: &Path, line: usize, message: String) -> Vec<Fault> {
    vec![Fault { path: path.display().to_string(), line: line.max(1), message, warning: false }]
}

fn json(path: &Path) -> Option<Vec<Fault>> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if LOOSE.iter().any(|loose| name.starts_with(loose)) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let problem = serde_json::from_str::<serde::de::IgnoredAny>(text.trim_start_matches('\u{feff}')).err()?;
    Some(inside(path, problem.line(), format!("This is not valid JSON: {problem}")))
}

fn xml(path: &Path) -> Option<Vec<Fault>> {
    let text = std::fs::read_to_string(path).ok()?;
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let problem = roxmltree::Document::parse_with_options(&text, options).err()?;
    Some(inside(path, problem.pos().row as usize, format!("This is not valid XML: {problem}")))
}

fn said(name: &str, args: &[&str], path: &Path) -> Option<Vec<Fault>> {
    let mut run = Command::new(program(name)?);
    run.args(args).arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = crate::platform::without_console(&mut run).spawn().ok()?;
    let (out, err) = (child.stdout.take()?, child.stderr.take()?);
    let read = |mut from: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = from.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let texts = [read(Box::new(err)), read(Box::new(out))];
    let started = Instant::now();
    let failed = loop {
        match child.try_wait() {
            Ok(Some(status)) => break !status.success(),
            Ok(None) if started.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text: String = texts.into_iter().filter_map(|text| text.join().ok()).collect::<Vec<_>>().join("\n");
    let found = faults(&text);
    (failed && !found.is_empty()).then_some(found)
}

pub(super) fn quick(path: &Path) -> Vec<Fault> {
    if std::fs::metadata(path).map_or(true, |meta| meta.len() > MOST) {
        return Vec::new();
    }
    match kind(path).as_str() {
        "json" | "webmanifest" | "geojson" => json(path),
        "xml" | "svg" | "plist" | "xsd" | "csproj" => xml(path),
        "py" => said("python3", &["-I", "-S", "-c", READS], path).or_else(|| said("python", &["-I", "-S", "-c", READS], path).filter(|_| program("python3").is_none())),
        "js" | "mjs" | "cjs" => said("node", &["--check"], path),
        "php" => said("php", &["-l"], path),
        "rb" => said("ruby", &["-c"], path),
        "sh" | "bash" if !cfg!(windows) => said("bash", &["-n"], path),
        _ => None,
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn first(name: &str, text: &str) -> Option<(usize, String)> {
        let folder = TempDir::new();
        let path = folder.path().join(name);
        std::fs::write(&path, text).unwrap();
        quick(&path).into_iter().next().map(|fault| (fault.line, fault.message))
    }

    #[test]
    fn a_broken_file_is_seen_at_once() {
        let (line, message) = first("a.json", "{\n  \"a\": 1,\n}").unwrap();
        assert!(line == 3 && message.starts_with("This is not valid JSON"), "{line} {message}");
        assert_eq!(first("a.svg", "<svg>\n<g>\n</svg>").unwrap().0, 3);
        for (name, text) in [("a.json", "{\"a\": 1}"), ("tsconfig.json", "{ // yes\n}"), ("a.svg", "<svg/>"), ("a.txt", "{")] {
            assert_eq!(first(name, text), None, "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_script_is_read_but_never_run() {
        let folder = TempDir::new();
        let made = folder.path().join("made");
        let (line, message) = first("a.sh", &format!("touch '{}'\nif true; then\n", made.display())).unwrap();
        assert!(line >= 2 && message.contains("syntax error"), "{line} {message}");
        assert!(!made.exists());
        if program("python3").is_some() {
            let (line, message) = first("a.py", &format!("open('{}', 'w')\nprint(\n", made.display())).unwrap();
            assert!(line == 2 && message.contains("SyntaxError"), "{line} {message}");
            assert_eq!(first("b.py", &format!("open('{}', 'w')\n", made.display())), None);
            assert!(!made.exists());
        }
    }
}
