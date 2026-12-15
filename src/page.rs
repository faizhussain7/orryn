pub const GUIDE: &str = "Answer with one complete HTML page in a ```html block, with all CSS and JavaScript written inside it. Nothing can load from the internet. The CSS variables --bg --surface --text --muted --accent --border match the app. window.orryn.send(text) sends a message to this chat.";

pub const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' data: blob:; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; worker-src blob:; connect-src data: blob:; frame-src 'none'; form-action 'none'; base-uri 'none'";

const BASE: &str = include_str!("page/base.css");
const THEME: &str = include_str!("page/theme.css");
const RUNTIME: &str = include_str!("page/runtime.js");

const VERBS: &[&str] = &[
    "make",
    "create",
    "build",
    "draw",
    "design",
    "generate",
    "visualize",
    "visualise",
    "simulate",
    "animate",
    "plot",
    "code",
    "develop",
];
const MILD_VERBS: &[&str] = &["show", "give", "want", "need"];
const EVERYDAY: &[&str] = &[
    "app", "clock", "form", "html", "landing", "page", "piano", "planner", "ui", "webpage",
    "website",
];
const THINGS: &[&str] = &[
    "animation",
    "app",
    "calculator",
    "chart",
    "clock",
    "converter",
    "countdown",
    "dashboard",
    "flashcard",
    "flashcards",
    "form",
    "game",
    "graph",
    "html",
    "infographic",
    "landing",
    "page",
    "piano",
    "planner",
    "puzzle",
    "quiz",
    "simulation",
    "simulator",
    "stopwatch",
    "svg",
    "timer",
    "tracker",
    "ui",
    "visualisation",
    "visualization",
    "webpage",
    "website",
    "widget",
];
const OTHER_CODE: &[&str] = &[
    "python", "rust", "java", "kotlin", "swift", "flutter", "c++", "react", "unity", "android",
    "ios", "sql",
];
const EDITS: &[&str] = &[
    "add", "change", "fix", "remove", "delete", "make", "turn", "set", "use", "move", "put",
    "replace", "increase", "decrease", "update", "improve", "redesign", "bigger", "smaller",
    "darker", "lighter", "faster", "slower",
];
const FILLER: &[&str] = &[
    "please", "now", "and", "also", "ok", "okay", "can", "could", "you", "then", "just",
];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '+')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn wanted(prompt: &str) -> bool {
    let words = words(prompt);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let special = words
        .iter()
        .any(|word| THINGS.contains(&word.as_str()) && !EVERYDAY.contains(&word.as_str()));
    let asks = words.first().is_some_and(|w| {
        matches!(
            w.as_str(),
            "how" | "what" | "why" | "who" | "when" | "where"
        )
    });
    !asks
        && !has(OTHER_CODE)
        && (has(VERBS) && (has(THINGS) || has(&["interactive"]))
            || has(MILD_VERBS) && (special || has(&["interactive"])))
}

pub fn edits(prompt: &str) -> bool {
    words(prompt)
        .iter()
        .find(|word| !FILLER.contains(&word.as_str()))
        .is_some_and(|word| EDITS.contains(&word.as_str()))
}

pub fn is_page(source: &str) -> bool {
    let lower = source.trim_start().to_ascii_lowercase();
    lower.starts_with("<svg")
        || ["<!doctype html", "<html", "<body", "<script", "<style"]
            .iter()
            .any(|tag| lower.contains(tag))
}

pub fn title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + "<title>".len();
    let end = start + lower[start..].find("</title>")?;
    let title = html[start..end].trim();
    (!title.is_empty()).then(|| title.chars().take(80).collect())
}

fn themed(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let uses = ["var(--bg", "var(--surface", "var(--text"]
        .iter()
        .any(|name| lower.contains(name));
    if uses {
        !lower.contains("--bg:") && !lower.contains("--text:")
    } else {
        !lower.contains("background")
    }
}

pub fn document(html: &str, dark: bool, draft: bool) -> String {
    let theme = draft || themed(html);
    let (scheme, colors) = match theme && dark {
        true => (
            "dark",
            "--bg:#161617;--surface:#202022;--text:#f2f2f0;--muted:#858582;--accent:#e5a446;--border:#3c3c3f",
        ),
        false => (
            "light",
            "--bg:#ffffff;--surface:#f1f1f1;--text:#141415;--muted:#6c6c70;--accent:#8f5a0a;--border:#cccccc",
        ),
    };
    let look = if theme {
        THEME
    } else {
        "@layer orryn { html { background: #fff; } }"
    };
    let mut head = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\"><meta http-equiv=\"x-dns-prefetch-control\" content=\"off\"><style>@layer orryn {{ :root {{ color-scheme: {scheme}; {colors} }} }}\n{BASE}{look}</style><script>{RUNTIME}</script>\n"
    );
    let lines = head.matches('\n').count();
    head = head
        .replace("__DRAFT__", if draft { "true" } else { "false" })
        .replace("__OFFSET__", &lines.to_string());
    head.push_str(html);
    head
}

pub fn file(html: &str) -> String {
    if html
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("<!doctype")
    {
        html.to_string()
    } else {
        format!("<!doctype html>\n<meta charset=\"utf-8\">\n{html}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_made_only_when_asked_for() {
        assert!(wanted("Make a tip calculator"));
        assert!(wanted("show me an interactive solar system"));
        assert!(!wanted("hi"));
        assert!(!wanted("how do I make a game"));
        assert!(!wanted("create a snake game in python"));
        assert!(edits("please make it blue"));
        assert!(!edits("what does it do"));
    }

    #[test]
    fn a_page_keeps_its_own_colours_and_never_loses_the_policy() {
        let own = document("<style>body{background:#fff}</style>", true, false);
        assert!(own.contains("color-scheme: light"));
        let plain = document("<body><p>hi</p></body>", true, false);
        assert!(plain.contains("color-scheme: dark"));
        assert!(plain.find(POLICY) < plain.find("<p>hi"));
        assert!(!plain.contains("__OFFSET__"));
    }
}
