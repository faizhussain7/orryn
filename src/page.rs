pub const GUIDE: &str = "Answer with one complete HTML page in a ```html block, with all CSS and JavaScript written inside it. Nothing can load from the internet. The CSS variables --bg --surface --text --muted --accent --border match the app. window.orryn.send(text) sends a message to this chat. Ready classes you can use: card, stack, row, grid, badge, primary for the main button, muted, big for a large number, bar with a child whose width is the share, field around a span label and an input, chip and seg (add on to the chosen one) for choices, list with li rows, kpi for a number with a label, empty for an empty state, error for a message under a field, scroll around a wide table, and input.switch for a toggle. A dialog, details with summary, progress and meter are already styled. window.orryn.save(key, value), window.orryn.load(key, fallback) and window.orryn.remove(key) keep small data between visits, so use them for anything the user would want back, such as a list, a score or a setting. await window.orryn.device() gives {battery, network, freeStorage, ram}, and await window.orryn.calendar(7) gives {events: [{title, when}]} for the next 7 days. Both can fail, so catch the error and show it. Never write made-up device data, and never use localStorage. await window.orryn.tool(\"contacts\", {query}), \"location\" and \"memories\" read other things. A list the user fills needs an input and an Add button. Give it a title, start with the style, then the layout, then the script. Make it whole: every control works, it fits a phone and a wide window, and it shows something helpful when empty, when finished and when the input is wrong.";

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
    "pricing",
    "todo",
    "checklist",
    "counter",
    "kanban",
    "scoreboard",
    "notepad",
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
        .replace("to-do", "todo")
        .replace("to do list", "todo list")
        .replace("to do app", "todo app")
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
        && (has(&["visualize", "visualise", "simulate", "animate", "plot"])
            || has(VERBS) && (has(THINGS) || has(&["interactive"]))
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

pub fn html_in(answer: &str) -> Option<String> {
    let start = answer.find("```html")? + "```html".len();
    let rest = answer[start..].trim_start_matches(['\r', '\n']);
    let end = rest.find("\n```").unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

const DEVICE_WORDS: &[(&str, &[&str])] = &[
    ("battery", &["battery"]),
    ("storage", &["storage", "free space", "disk"]),
    ("network", &["network", "wifi", "wi-fi", "internet"]),
    ("calendar", &["calendar", "events", "schedule"]),
    ("contacts", &["contacts"]),
    ("location", &["location"]),
];

pub fn problems(prompt: &str, answer: &str) -> Vec<String> {
    let Some(html) = html_in(answer) else {
        return Vec::new();
    };
    let page = html.to_ascii_lowercase();
    let ask = prompt.to_ascii_lowercase();
    let mut found = Vec::new();
    if page.contains("localstorage") || page.contains("sessionstorage") {
        found.push("It uses localStorage, which is not kept. Use window.orryn.save(key, value) and window.orryn.load(key, fallback) instead.".to_string());
    }
    let wants: Vec<&str> = DEVICE_WORDS
        .iter()
        .filter(|(_, words)| words.iter().any(|word| ask.contains(word)))
        .map(|(name, _)| *name)
        .collect();
    let reads = page.contains("orryn.device(")
        || page.contains("orryn.calendar(")
        || page.contains("orryn.tool(");
    if !wants.is_empty() && !reads {
        found.push(format!(
            "The user asked for {}, but the page never reads it from the device. Use await window.orryn.device() or await window.orryn.calendar(7) and show an error if they fail. Never write made-up numbers.",
            wants.join(", ")
        ));
    } else if [
        "simulate",
        "placeholder data",
        "sample data",
        "dummy",
        "hardcoded",
        "hard-coded",
        "mock",
    ]
    .iter()
    .any(|word| page.contains(word))
        && !wants.is_empty()
    {
        found.push("The page says it uses simulated or sample device data. Read the real data with window.orryn.device() or window.orryn.calendar(7).".to_string());
    }
    let list = [
        "to-do",
        "todo",
        "to do",
        "tasks",
        "shopping list",
        "notes app",
    ]
    .iter()
    .any(|word| ask.contains(word));
    if list
        && !["<input", "<textarea", "<form"]
            .iter()
            .any(|tag| page.contains(tag))
    {
        found.push(
            "The user fills a list, but the page has no input and no Add button. Add them."
                .to_string(),
        );
    }
    if page.contains("innerhtml") && page.contains("${") && !page.contains("textcontent") {
        found.push("It builds list items from user text with innerHTML. Use textContent so typed text cannot break the page.".to_string());
    }
    if ["switch", "toggle"].iter().any(|word| ask.contains(word))
        && !(page.contains("type=\"checkbox\"")
            || page.contains("type='checkbox'")
            || page.contains("role=\"switch\""))
    {
        found.push(
            "The switch is not a real control. Use <input type=\"checkbox\" class=\"switch\">."
                .to_string(),
        );
    }
    found.truncate(4);
    found
}

pub fn fault(prompt: &str, answer: &str) -> Option<String> {
    let found = problems(prompt, answer);
    if found.is_empty() {
        return None;
    }
    let list: Vec<String> = found.iter().map(|line| format!("- {line}")).collect();
    Some(format!(
        "The page has problems:\n{}\n{WHOLE}",
        list.join("\n")
    ))
}

const TODO: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>To-do</title><style>
.add{display:flex;gap:8px}.add input{flex:1}li.done span{text-decoration:line-through;color:var(--muted)}
</style></head><body><div class="stack"><h1>To-do</h1>
<form class="add"><input id="text" placeholder="New task" autocomplete="off"><button class="primary">Add</button></form>
<ul class="list" id="items"></ul><div class="empty" id="none">Nothing to do yet</div></div>
<script>
let tasks = orryn.load('tasks', []);
const list = document.getElementById('items'), none = document.getElementById('none');
function draw() {
  list.replaceChildren();
  tasks.forEach((task, at) => {
    const li = document.createElement('li');
    if (task.done) li.className = 'done';
    const box = document.createElement('input'); box.type = 'checkbox'; box.checked = task.done;
    box.onchange = () => { task.done = box.checked; save(); };
    const text = document.createElement('span'); text.textContent = task.text;
    const del = document.createElement('button'); del.textContent = 'Delete';
    del.onclick = () => { tasks.splice(at, 1); save(); };
    li.append(box, text, del); list.append(li);
  });
  none.hidden = tasks.length > 0; list.hidden = tasks.length === 0;
}
function save() { orryn.save('tasks', tasks); draw(); }
document.querySelector('.add').onsubmit = event => {
  event.preventDefault();
  const input = document.getElementById('text'), value = input.value.trim();
  if (value) { tasks.push({ text: value, done: false }); input.value = ''; save(); }
};
draw();
</script></body></html>"#;

const TIMER: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Timer</title></head><body>
<div class="stack"><h1>Timer</h1><div class="card"><div class="big" id="time">00:00</div></div>
<div class="field"><span>Minutes</span><input id="mins" type="number" min="1" max="180" value="5"></div>
<div class="row"><button class="primary" id="go">Start</button><button id="pause">Pause</button><button id="stop">Reset</button></div>
<div class="muted" id="note"></div></div>
<script>
let left = 0, timer = null;
const show = () => { const m = String(Math.floor(left / 60)).padStart(2, '0'), s = String(left % 60).padStart(2, '0'); document.getElementById('time').textContent = m + ':' + s; };
document.getElementById('go').onclick = () => {
  clearInterval(timer);
  if (left <= 0) {
    const mins = Number(document.getElementById('mins').value);
    if (!(mins >= 1)) { document.getElementById('note').textContent = 'Enter a number of minutes from 1 to 180'; return; }
    left = Math.round(mins * 60);
  }
  document.getElementById('note').textContent = ''; show();
  timer = setInterval(() => { left -= 1; show(); if (left <= 0) { clearInterval(timer); document.getElementById('note').textContent = 'Time is up'; } }, 1000);
};
document.getElementById('pause').onclick = () => { clearInterval(timer); if (left > 0) document.getElementById('note').textContent = 'Paused'; };
document.getElementById('stop').onclick = () => { clearInterval(timer); left = 0; show(); document.getElementById('note').textContent = ''; };
show();
</script></body></html>"#;

const CALCULATOR: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>Calculator</title><style>
.keys{display:grid;grid-template-columns:repeat(4,1fr);gap:8px}.keys button{padding:14px}
</style></head><body><div class="stack"><h1>Calculator</h1>
<div class="card"><div class="muted" id="sum">&nbsp;</div><div class="big" id="out">0</div></div>
<div class="keys" id="keys"></div></div>
<script>
let a = '', op = '', b = '';
const out = document.getElementById('out'), sum = document.getElementById('sum');
const keys = ['7','8','9','/','4','5','6','*','1','2','3','-','0','.','=','+','C'];
const show = () => { out.textContent = b || a || '0'; sum.textContent = a && op ? a + ' ' + op : '\u00a0'; };
const run = () => {
  const x = Number(a), y = Number(b);
  const r = op === '+' ? x + y : op === '-' ? x - y : op === '*' ? x * y : y === 0 ? NaN : x / y;
  if (!Number.isFinite(r)) { a = b = op = ''; out.textContent = 'Cannot divide by zero'; return false; }
  a = String(Math.round(r * 1e10) / 1e10); b = ''; op = ''; return true;
};
function press(k) {
  if (k === 'C') { a = b = op = ''; }
  else if ('+-*/'.includes(k)) { if (a && b) { if (!run()) return; } if (a) op = k; }
  else if (k === '=') { if (a && op && b && !run()) return; }
  else if (op) { b += k; } else { a += k; }
  show();
}
const holder = document.getElementById('keys');
keys.forEach(k => { const el = document.createElement('button'); el.textContent = k; el.onclick = () => press(k); holder.append(el); });
show();
</script></body></html>"#;

pub fn starter(prompt: &str) -> Option<&'static str> {
    let ask = prompt.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| ask.contains(word));
    if has(&["to-do", "todo", "to do", "task list", "tasks"]) {
        Some(TODO)
    } else if has(&["timer", "countdown", "pomodoro"]) {
        Some(TIMER)
    } else if has(&["calculator"]) {
        Some(CALCULATOR)
    } else {
        None
    }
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
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\"><meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\"><meta http-equiv=\"x-dns-prefetch-control\" content=\"off\"><style>@layer orryn {{ :root {{ color-scheme: {scheme}; {colors} }} }}\n{BASE}{look}</style><script>{RUNTIME}</script>\n"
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

    #[test]
    fn a_page_that_fakes_or_forgets_is_sent_back() {
        let bad = "```html\n<script>localStorage.setItem('a',1); // simulate battery\nbattery.textContent='85%';</script>\n```";
        let found = problems("Make a to-do page with my battery", bad);
        assert!(found.iter().any(|f| f.contains("localStorage")));
        assert!(found.iter().any(|f| f.contains("never reads it")));
        assert!(found.iter().any(|f| f.contains("no input")));
        let good = "```html\n<input><script>orryn.save('a',1);orryn.device().then(d=>d.battery)</script>\n```";
        assert!(problems("Make a to-do page with my battery", good).is_empty());
        assert!(fault("a clock", "no page here").is_none());
    }

    #[test]
    fn common_requests_start_from_a_working_page() {
        for (prompt, title) in [
            ("make a to-do app", "To-do"),
            ("build a pomodoro timer", "Timer"),
            ("make a calculator", "Calculator"),
        ] {
            assert!(
                starter(prompt).is_some_and(|page| page.contains(title)),
                "{prompt}"
            );
        }
        assert!(starter("make a snake game").is_none());
        assert!(problems("make a to-do app", &format!("```html\n{TODO}\n```")).is_empty());
    }
}
