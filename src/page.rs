pub const GUIDE: &str = "Answer with one complete HTML page in a ```html block, with all CSS and JavaScript written inside it. Nothing can load from the internet. The CSS variables --bg --surface --text --muted --accent --border match the app. window.orryn.send(text) sends a message to this chat. Ready classes you can use: card, stack, row, grid, badge, primary for the main button, muted, big for a large number, bar with a child whose width is the share, field around a span label and an input, chip and seg (add on to the chosen one) for choices, list with li rows, kpi for a number with a label, empty for an empty state, error for a message under a field, scroll around a wide table, and input.switch for a toggle. A dialog, details with summary, progress and meter are already styled. window.orryn.save(key, value), window.orryn.load(key, fallback) and window.orryn.remove(key) keep small data between visits, so use them for anything the user would want back, such as a list, a score or a setting. await window.orryn.tool(name, args) reads from the device and returns text: \"device_status\" for battery, storage and network, \"calendar\" with {days}, \"contacts\" with {query}, \"location\" and \"memories\". It can fail, so catch the error and show it. Give it a title, start with the style, then the layout, then the script. Make it whole: every control works, it fits a phone and a wide window, and it shows something helpful when empty, when finished and when the input is wrong.";

pub const CHANGE: &str = "Change the page you wrote last. Say in one short sentence what you changed, then give only the parts that change in one ```edit block. Each part is written like this:
<<<<<<< FIND
the old lines, copied exactly from the page, enough of them to appear only once
=======
the new lines
>>>>>>> END
Use as many parts as needed and leave everything else out. If most of the page changes, answer with the whole page in a ```html block instead.";

pub const WHOLE: &str = "Answer with the whole corrected page in one ```html block.";

const FIND: &str = "<<<<<<<";
const SPLIT: &str = "=====";
const END: &str = ">>>>>>>";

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

pub fn changing(answer: &str) -> Option<(&str, usize)> {
    let at = answer.find("```edit").or_else(|| answer.find(FIND))?;
    Some((answer[..at].trim(), answer.matches(FIND).count()))
}

fn place(html: &str, old: &str) -> Option<std::ops::Range<usize>> {
    let old = old.trim_matches('\n');
    if old.trim().is_empty() {
        return None;
    }
    let mut exact = html.match_indices(old);
    if let Some((at, _)) = exact.next() {
        return exact.next().is_none().then(|| at..at + old.len());
    }
    let wanted: Vec<&str> = old
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut start = 0;
    let lines: Vec<(usize, &str)> = html
        .split_inclusive('\n')
        .map(|line| {
            let at = start;
            start += line.len();
            (at, line)
        })
        .filter(|(_, line)| !line.trim().is_empty())
        .collect();
    let mut found = lines
        .windows(wanted.len())
        .filter(|part| part.iter().zip(&wanted).all(|((_, a), b)| a.trim() == *b));
    let part = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let (last, line) = part[part.len() - 1];
    Some(part[0].0..last + line.trim_end_matches('\n').len())
}

pub fn revised(page: &str, answer: &str) -> Result<Option<String>, String> {
    if !answer.contains(FIND) {
        return Ok(None);
    }
    let mut html = page.to_string();
    let mut part: Option<(String, Option<String>)> = None;
    let mut count = 0;
    for line in answer.lines() {
        let mark = line.trim();
        if mark.starts_with(FIND) {
            part = Some((String::new(), None));
        } else if mark.starts_with(END) {
            let Some((old, Some(new))) = part.take() else {
                return Err("One part was not written in the right form.".into());
            };
            let Some(at) = place(&html, &old) else {
                let start: String = old.trim().chars().take(80).collect();
                return Err(format!(
                    "The old lines starting with \"{start}\" are not in the page exactly once."
                ));
            };
            html.replace_range(at, new.trim_end_matches('\n'));
            count += 1;
        } else if let Some((old, new)) = &mut part {
            if mark.starts_with(SPLIT) && mark.chars().all(|c| c == '=') && new.is_none() {
                *new = Some(String::new());
            } else {
                let side = new.as_mut().unwrap_or(old);
                side.push_str(line);
                side.push('\n');
            }
        }
    }
    if count == 0 || part.is_some() {
        return Err("The change was cut off.".into());
    }
    let said = changing(answer).map_or("", |(said, _)| said);
    Ok(Some(
        format!("{said}\n\n```html\n{}\n```", html.trim_end())
            .trim_start()
            .to_string(),
    ))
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

fn without(html: &str, open: &str, end: &str, unwanted: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.to_ascii_lowercase().find(open) {
        let Some(size) = rest[at..].find(end).map(|size| size + end.len()) else {
            break;
        };
        out.push_str(&rest[..at]);
        let piece = &rest[at..at + size];
        if !unwanted(&piece.to_ascii_lowercase()) {
            out.push_str(piece);
        }
        rest = &rest[at + size..];
    }
    out.push_str(rest);
    out
}

pub fn mended(html: &str) -> String {
    let away = |piece: &str| piece.contains("//");
    let html = without(html, "<link", ">", away);
    let mut html = without(&html, "@import", ";", away);
    let lower = html.to_ascii_lowercase();
    for (open, close) in [("<style", "</style>"), ("<script", "</script>")] {
        let unclosed = lower
            .rfind(open)
            .is_some_and(|at| !lower[at..].contains(close));
        if unclosed {
            html.push_str(close);
        }
    }
    html
}

fn escaped(saved: &str) -> String {
    let object = serde_json::from_str::<serde_json::Value>(saved)
        .ok()
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    object
        .to_string()
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn document(html: &str, dark: bool, draft: bool, saved: &str) -> String {
    let html = &mended(html);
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
        .replace("__OFFSET__", &lines.to_string())
        .replace("__SAVED__", &escaped(saved));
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
    fn a_change_rewrites_only_its_own_lines() {
        let page = "<style>\n  p { color: red; }\n</style>\n<p>One</p>\n<p>Two</p>";
        let edit = |old: &str, new: &str| {
            format!("Done.\n```edit\n<<<<<<< FIND\n{old}\n=======\n{new}\n>>>>>>> END\n```")
        };
        let fixed = revised(page, &edit("p { color: red; }", "p { color: blue; }"))
            .unwrap()
            .unwrap();
        assert!(fixed.starts_with("Done.") && fixed.contains("blue") && fixed.contains("Two"));
        let loose = revised(page, &edit("<style>\np { color: red; }", "<style>"));
        assert!(!loose.unwrap().unwrap().contains("color"));
        let removed = revised(page, &edit("<p>One</p>", "")).unwrap().unwrap();
        assert!(!removed.contains("One"));
        assert!(revised(page, &edit("<p>Three</p>", "x")).is_err());
        assert!(revised(page, &edit("<p>", "x")).is_err());
        assert!(revised(page, "<<<<<<< FIND\n<p>One</p>").is_err());
        assert!(revised(page, "It is blue now.").unwrap().is_none());
    }

    #[test]
    fn common_faults_are_mended_without_the_model() {
        let html = "<link rel=\"stylesheet\" href=\"https://fonts.example/a\"><style>@import url('https://x.y/z'); p{color:red}</style><p>\u{130}</p><script>let a = 1";
        let fixed = mended(html);
        assert!(!fixed.contains("https://"));
        assert!(fixed.contains("p{color:red}") && fixed.ends_with("let a = 1</script>"));
        assert_eq!(mended("<p>hi</p>"), "<p>hi</p>");
    }

    #[test]
    fn a_page_keeps_its_own_colours_and_never_loses_the_policy() {
        let own = document("<style>body{background:#fff}</style>", true, false, "{}");
        assert!(own.contains("color-scheme: light"));
        let plain = document("<body><p>hi</p></body>", true, false, "{}");
        assert!(plain.contains("color-scheme: dark"));
        assert!(plain.find(POLICY) < plain.find("<p>hi"));
        assert!(!plain.contains("__OFFSET__"));
    }
}
