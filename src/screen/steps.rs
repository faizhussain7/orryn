use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{PHONE, Press, words};

const WAIT_FOR: u32 = 10;
const FEW: u8 = 5;
const WHOLE: u8 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Item(usize),
    Named(String),
    At(u16, u16),
    Focus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Back,
    Home,
    Recent,
    Notifications,
    Controls,
}

impl Place {
    pub fn name(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Home => "home",
            Self::Recent => "recent apps",
            Self::Notifications => "notifications",
            Self::Controls => "quick settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Mod {
    Cmd,
    Ctrl,
    Alt,
    Shift,
    Win,
}

impl Mod {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cmd => "cmd",
            Self::Ctrl => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
            Self::Win => "win",
        }
    }

    fn named(name: &str) -> Option<Self> {
        const WINDOWS: bool = cfg!(target_os = "windows");
        Some(match name {
            "cmd" | "command" | "⌘" if WINDOWS => Self::Ctrl,
            "win" | "windows" | "super" | "meta" if WINDOWS => Self::Win,
            "cmd" | "command" | "⌘" | "win" | "windows" | "super" | "meta" => Self::Cmd,
            "ctrl" | "control" | "⌃" => Self::Ctrl,
            "alt" | "option" | "opt" | "⌥" => Self::Alt,
            "shift" | "⇧" => Self::Shift,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub mods: Vec<Mod>,
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Light,
    Heavy,
    Never(&'static str),
}

const MAIN: Mod = if cfg!(target_os = "windows") { Mod::Ctrl } else { Mod::Cmd };

impl Keys {
    pub fn plain(key: &str) -> Self {
        Self { mods: Vec::new(), key: key.into() }
    }

    fn with(mods: &[Mod], key: &str) -> Self {
        Self { mods: mods.to_vec(), key: key.into() }
    }

    fn known(name: &str) -> Option<Self> {
        Some(match name {
            "copy" => Self::with(&[MAIN], "c"),
            "cut" => Self::with(&[MAIN], "x"),
            "paste" => Self::with(&[MAIN], "v"),
            "select_all" => Self::with(&[MAIN], "a"),
            "undo" => Self::with(&[MAIN], "z"),
            "redo" if cfg!(target_os = "windows") => Self::with(&[Mod::Ctrl], "y"),
            "redo" => Self::with(&[Mod::Cmd, Mod::Shift], "z"),
            "save" => Self::with(&[MAIN], "s"),
            "new" => Self::with(&[MAIN], "n"),
            "new_tab" => Self::with(&[MAIN], "t"),
            "print" => Self::with(&[MAIN], "p"),
            _ => return None,
        })
    }

    fn single(name: &str) -> Option<&'static str> {
        const NAMES: &[(&str, &[&str])] = &[
            ("enter", &["enter", "return", "submit", "↵"]),
            ("escape", &["escape", "esc"]),
            ("tab", &["tab"]),
            ("space", &["space", "spacebar"]),
            ("delete", &["delete", "backspace", "del"]),
            ("up", &["up", "arrow_up", "up_arrow"]),
            ("down", &["down", "arrow_down", "down_arrow"]),
            ("left", &["left", "arrow_left", "left_arrow"]),
            ("right", &["right", "arrow_right", "right_arrow"]),
            ("page_up", &["page_up", "pageup", "pgup"]),
            ("page_down", &["page_down", "pagedown", "pgdn"]),
            ("home", &["home"]),
            ("end", &["end"]),
            ("f1", &["f1"]),
            ("f2", &["f2"]),
            ("f3", &["f3"]),
            ("f4", &["f4"]),
            ("f5", &["f5"]),
            ("f6", &["f6"]),
            ("f7", &["f7"]),
            ("f8", &["f8"]),
            ("f9", &["f9"]),
            ("f10", &["f10"]),
            ("f11", &["f11"]),
            ("f12", &["f12"]),
        ];
        NAMES.iter().find(|(_, names)| names.contains(&name)).map(|(name, _)| *name)
    }

    pub fn read(text: &str) -> Option<Self> {
        let text = unquoted(text.trim()).to_lowercase();
        let joined = text.replace([' ', '-'], "_");
        if let Some(keys) = Self::known(&joined) {
            return Some(keys);
        }
        if let Some(key) = Self::single(&joined) {
            return Some(Self::plain(key));
        }
        let text = text.replace(" + ", "+");
        let (mods, key) = match text.strip_suffix('+') {
            Some(rest) => (rest.trim_end_matches('+'), "+"),
            None => text.rsplit_once(['+', ' ']).unwrap_or(("", &text)),
        };
        let mut found = Vec::new();
        for part in mods.split(['+', ' ']).filter(|part| !part.is_empty()) {
            found.push(Mod::named(part)?);
        }
        found.sort_unstable();
        found.dedup();
        let key = match Self::single(key) {
            Some(key) => key.to_string(),
            None => {
                let mut letters = key.chars();
                letters.next().filter(|letter| letters.next().is_none() && !letter.is_whitespace())?.to_string()
            }
        };
        Some(Self { mods: found, key })
    }

    pub fn weight(&self) -> Weight {
        let has = |wanted: Mod| self.mods.contains(&wanted);
        let main = has(Mod::Cmd) || has(Mod::Ctrl);
        let key = self.key.as_str();
        if has(Mod::Win) && !matches!(key, "left" | "right" | "up" | "down" | "d" | "tab") {
            return Weight::Never("Shortcuts with the Windows key can start commands. Use open with the app's name.");
        }
        if key == "space" && (has(Mod::Cmd) || has(Mod::Alt) || has(Mod::Ctrl)) || key == "escape" && has(Mod::Ctrl) {
            return Weight::Never("The system's launcher is not used this way. Use open with the app's name.");
        }
        if key == "f12"
            || has(Mod::Cmd) && has(Mod::Alt) && matches!(key, "i" | "j" | "c" | "u")
            || has(Mod::Ctrl) && has(Mod::Shift) && matches!(key, "i" | "j" | "c")
            || has(Mod::Ctrl) && matches!(key, "`" | "~")
        {
            return Weight::Never("Orryn does not open developer consoles or terminals.");
        }
        if key == "delete" && has(Mod::Ctrl) && has(Mod::Alt) {
            return Weight::Never("Orryn does not press that shortcut.");
        }
        let closes = main && matches!(key, "q" | "w" | "f4") || has(Mod::Alt) && key == "f4";
        let sends = matches!(key, "enter" | "space") || main && key == "d";
        if closes || sends || key == "delete" || has(Mod::Cmd) && has(Mod::Alt) && key == "escape" {
            return Weight::Heavy;
        }
        Weight::Light
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        for part in &self.mods {
            write!(out, "{}+", part.name())?;
        }
        out.write_str(&self.key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Look,
    Picture,
    Open(String),
    Tap { on: Target, how: Press },
    Type { into: Target, text: String, enter: bool },
    Pick { from: Target, text: String },
    Key(Keys),
    Go(Place),
    Scroll { way: Way, on: Target, times: u8 },
    Swipe { way: Way, on: Target },
    Drag {
        from: Target,
        to: Target,
        #[serde(default)]
        app: String,
    },
    Zoom { closer: bool, on: Target },
    Find(String),
    Wait { seconds: u32, until: String },
    Point { on: Target, say: String },
}

impl Step {
    pub fn targets(&self) -> Vec<&Target> {
        match self {
            Self::Tap { on, .. }
            | Self::Pick { from: on, .. }
            | Self::Type { into: on, .. }
            | Self::Scroll { on, .. }
            | Self::Swipe { on, .. }
            | Self::Zoom { on, .. }
            | Self::Point { on, .. } => vec![on],
            Self::Drag { from, to, app } => {
                let here = app.is_empty().then_some(to);
                std::iter::once(from).chain(here).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn targets_mut(&mut self) -> Vec<&mut Target> {
        match self {
            Self::Tap { on, .. }
            | Self::Pick { from: on, .. }
            | Self::Type { into: on, .. }
            | Self::Scroll { on, .. }
            | Self::Swipe { on, .. }
            | Self::Zoom { on, .. }
            | Self::Point { on, .. } => vec![on],
            Self::Drag { from, to, app } => {
                let here = app.is_empty().then_some(to);
                std::iter::once(from).chain(here).collect()
            }
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Item(number) => write!(out, "{number}"),
            Self::Named(name) => write!(out, "'{name}'"),
            Self::At(x, y) => write!(out, "at {x} {y}"),
            Self::Focus => out.write_str("here"),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, out: &mut fmt::Formatter) -> fmt::Result {
        let place = |on: &Target| match on {
            Target::Focus => String::new(),
            on => format!(" in {on}"),
        };
        match self {
            Self::Look => out.write_str("look"),
            Self::Picture => out.write_str("picture"),
            Self::Open(app) => write!(out, "open {app}"),
            Self::Tap { on, how } => {
                let verb = match how {
                    Press::Once => "tap",
                    Press::Double => "double",
                    Press::Menu => "hold",
                };
                write!(out, "{verb} {on}")
            }
            Self::Type { into, text, enter } => {
                let into = if *into == Target::Focus { String::new() } else { format!(" {into}") };
                write!(out, "type{into} '{text}'{}", if *enter { " enter" } else { "" })
            }
            Self::Pick { from, text } => write!(out, "choose {from} '{text}'"),
            Self::Key(keys) => write!(out, "key {keys}"),
            Self::Go(to) => out.write_str(to.name()),
            Self::Scroll { way, on, times } => {
                write!(out, "scroll {}{}", way.name(), place(on))?;
                if *times > 1 { write!(out, " {times} times") } else { Ok(()) }
            }
            Self::Swipe { way, on } => write!(out, "swipe {}{}", way.name(), place(on)),
            Self::Drag { from, to, app } if app.is_empty() => write!(out, "drag {from} to {to}"),
            Self::Drag { from, to: Target::Focus, app } => write!(out, "drag {from} to window in {app}"),
            Self::Drag { from, to, app } => write!(out, "drag {from} to {to} in {app}"),
            Self::Zoom { closer, on } => {
                write!(out, "zoom {}{}", if *closer { "in" } else { "out" }, place(on))
            }
            Self::Find(words) => write!(out, "find '{words}'"),
            Self::Wait { seconds, until } if until.is_empty() => write!(out, "wait {seconds}"),
            Self::Wait { until, .. } => write!(out, "wait '{until}'"),
            Self::Point { on, say } => write!(out, "point {on} '{say}'"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Number(usize),
    Quoted(String),
}

#[derive(Clone, Debug)]
struct Part {
    token: Token,
    from: usize,
    to: usize,
}

fn closing(open: char) -> Option<char> {
    Some(match open {
        '"' => '"',
        '“' => '”',
        '\'' => '\'',
        '‘' => '’',
        '`' => '`',
        '«' => '»',
        _ => return None,
    })
}

fn unquoted(text: &str) -> &str {
    let mut letters = text.chars();
    let close = letters.next().and_then(closing);
    close.and_then(|close| letters.as_str().strip_suffix(close)).map_or(text, str::trim)
}

fn unescaped(text: &str) -> String {
    text.replace("\\n", "\n").replace("\\\"", "\"").replace("\\'", "'")
}

fn ends_a_quote(rest: &str) -> bool {
    rest.chars().next().is_none_or(|next| next.is_whitespace() || ",.;:)]".contains(next))
}

fn parts(line: &str) -> Vec<Part> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(first) = line[at..].chars().next() {
        let from = at;
        at += first.len_utf8();
        if first.is_whitespace() || ",#()[]:;".contains(first) {
            continue;
        }
        if let Some(close) = closing(first) {
            let end = line[at..]
                .match_indices(close)
                .map(|(found, _)| at + found)
                .find(|end| !line[..*end].ends_with('\\') && ends_a_quote(&line[end + close.len_utf8()..]));
            let to = end.unwrap_or(line.len());
            let text = unescaped(&line[at..to]);
            at = end.map_or(line.len(), |end| end + close.len_utf8());
            found.push(Part { token: Token::Quoted(text), from, to: at });
            continue;
        }
        let rest = line[from..].find(|c: char| c.is_whitespace() || ",#()[]:;".contains(c));
        at = rest.map_or(line.len(), |size| from + size);
        let word = line[from..at].trim_end_matches(['.', '%']);
        let token = match word.parse() {
            Ok(number) => Token::Number(number),
            Err(_) => Token::Word(word.to_lowercase()),
        };
        found.push(Part { token, from, to: at });
    }
    found
}

fn is(part: &Part, names: &[&str]) -> bool {
    matches!(&part.token, Token::Word(word) if names.contains(&word.as_str()))
}

const FILLER: &[&str] = &[
    "on", "in", "into", "the", "item", "number", "no", "button", "field", "link", "onto", "from", "to", "a",
    "an", "box", "over", "of", "inside",
];
const TWICE: &[&str] = &["twice", "double"];

fn spot(x: usize, y: usize) -> Target {
    Target::At(x.min(1000) as u16, y.min(1000) as u16)
}

fn picked(parts: &[Part]) -> Option<(Target, String)> {
    let mut numbers = Vec::new();
    let mut names = Vec::new();
    let mut from_last = false;
    for part in parts {
        match &part.token {
            Token::Word(word) if names.len() == 1 && ["from", "in", "of"].contains(&word.as_str()) => from_last = true,
            Token::Number(number) => numbers.push(*number),
            Token::Quoted(name) if !name.trim().is_empty() => names.push(name.trim().to_string()),
            _ => {}
        }
    }
    match (&numbers[..], &names[..]) {
        ([number], [text]) => Some((Target::Item(*number), text.clone())),
        ([], [text, from]) if from_last => Some((Target::Named(from.clone()), text.clone())),
        ([], [from, text]) => Some((Target::Named(from.clone()), text.clone())),
        _ => None,
    }
}

fn target(line: &str, parts: &[Part]) -> Option<Target> {
    if parts.is_empty() {
        return None;
    }
    let start = parts.iter().position(|part| !is(part, FILLER)).unwrap_or(parts.len() - 1);
    let rest = &parts[start..];
    let numbers: Vec<usize> = rest
        .iter()
        .filter_map(|part| match part.token {
            Token::Number(number) => Some(number),
            _ => None,
        })
        .collect();
    match &rest[0].token {
        Token::Quoted(name) => (!name.trim().is_empty()).then(|| Target::Named(name.trim().to_string())),
        Token::Number(number) => Some(match rest.get(1).map(|part| &part.token) {
            Some(Token::Number(y)) => spot(*number, *y),
            _ => Target::Item(*number),
        }),
        Token::Word(word) if numbers.len() > 1 && ["at", "point", "position", "x"].contains(&word.as_str()) => {
            Some(spot(numbers[0], numbers[1]))
        }
        Token::Word(word) if ["here", "focus", "focused", "it"].contains(&word.as_str()) && rest.len() == 1 => {
            Some(Target::Focus)
        }
        Token::Word(_) => {
            let end = rest.iter().rev().find(|part| !is(part, TWICE))?.to;
            let name = line[rest[0].from..end].trim();
            (!name.is_empty()).then(|| Target::Named(name.to_string()))
        }
    }
}

fn dropped(line: &str, parts: &[Part]) -> Option<(Target, String)> {
    let plain = |parts: &[Part]| target(line, parts).map(|to| (to, String::new()));
    let named = parts.iter().rposition(|part| is(part, &["in", "inside", "app"])).and_then(|at| {
        let name = &parts[at + 1..];
        let first = name.iter().find(|part| !is(part, FILLER))?;
        Some((at, name, first))
    });
    let Some((at, name, first)) = named else {
        return plain(parts);
    };
    let app = match &first.token {
        Token::Number(_) => return plain(parts),
        Token::Quoted(name) => name.trim().to_string(),
        Token::Word(_) => line[name[0].from..name.last()?.to].trim().to_string(),
    };
    let place = parts[..at].iter().rposition(|part| !is(part, FILLER)).map(|end| &parts[..=end]);
    let whole = |place: &[Part]| place.iter().all(|part| is(part, &["window", "middle", "center", "app"]) || is(part, FILLER));
    match place {
        Some(place) if !whole(place) => target(line, place).map(|to| (to, app)),
        _ => Some((Target::Focus, app)),
    }
}

fn way(parts: &[Part]) -> Option<Way> {
    parts.iter().find_map(|part| match &part.token {
        Token::Word(word) => Some(match word.as_str() {
            "up" | "top" => Way::Up,
            "down" | "bottom" | "end" => Way::Down,
            "left" => Way::Left,
            "right" => Way::Right,
            _ => return None,
        }),
        _ => None,
    })
}

fn inside(line: &str, parts: &[Part]) -> Target {
    parts
        .iter()
        .position(|part| is(part, &["in", "inside", "on", "item", "at", "from", "over"]))
        .and_then(|at| {
            let from = if is(&parts[at], &["at"]) { at } else { at + 1 };
            target(line, &parts[from..])
        })
        .unwrap_or(Target::Focus)
}

fn typed(line: &str, parts: &[Part]) -> Option<Step> {
    const ENDS: &[&str] = &["enter", "return", "submit"];
    let quoted: Vec<usize> = (0..parts.len()).filter(|at| matches!(parts[*at].token, Token::Quoted(_))).collect();
    let say = |at: usize| match &parts[at].token {
        Token::Quoted(text) => text.clone(),
        _ => String::new(),
    };
    let Some(&first) = quoted.first() else {
        let start = parts.iter().position(|part| !is(part, &["in", "into", "item", "field"]))?;
        let (into, from) = match parts[start].token {
            Token::Number(number) if parts.len() > start + 1 => (Target::Item(number), parts[start + 1].from),
            _ => (Target::Focus, parts[start].from),
        };
        let mut text = line[from..].trim();
        let ends = parts.last().is_some_and(|last| last.from > from && is(last, ENDS));
        if ends {
            text = line[from..parts.last()?.from].trim_end().trim_end_matches(['+', ',']).trim_end();
        }
        return Some(Step::Type { into, text: text.to_string(), enter: ends });
    };
    let before = target(line, &parts[..first]);
    let apart = |one: usize, two: usize| parts[one + 1..two].iter().all(|part| is(part, FILLER));
    if before.is_none() && quoted.len() == 2 && apart(first, quoted[1]) {
        let last = quoted[1];
        let enter = parts[last + 1..].iter().any(|part| is(part, ENDS));
        let turned = last > first + 1;
        let (name, text) = if turned { (say(last), say(first)) } else { (say(first), say(last)) };
        return Some(Step::Type { into: Target::Named(name), text, enter });
    }
    let open = line[parts[first].from..].chars().next()?;
    let close = closing(open)?;
    let start = parts[first].from + open.len_utf8();
    let last = line[start..]
        .rmatch_indices(close)
        .map(|(at, _)| start + at)
        .find(|at| ends_a_quote(&line[at + close.len_utf8()..]))
        .unwrap_or(line.len());
    let after: Vec<Part> = parts.iter().filter(|part| part.from > last).cloned().collect();
    let enter = after.iter().any(|part| is(part, ENDS));
    let rest: Vec<Part> = after.into_iter().filter(|part| !is(part, ENDS) && !is(part, &["and", "then", "press", "with"])).collect();
    let into = before.or_else(|| target(line, &rest)).unwrap_or(Target::Focus);
    Some(Step::Type { into, text: unescaped(&line[start..last]), enter })
}

fn said(line: &str, parts: &[Part]) -> String {
    let quoted = parts.iter().rev().find_map(|part| match &part.token {
        Token::Quoted(text) => Some(text.trim().to_string()),
        _ => None,
    });
    quoted.unwrap_or_else(|| parts.first().map_or_else(String::new, |first| line[first.from..].trim().to_string()))
}

fn place(name: &str) -> Option<Place> {
    let name = words(name).join(" ");
    let name = name.strip_prefix("go ").unwrap_or(&name);
    let name = name.strip_prefix("to ").unwrap_or(name);
    Some(match name {
        "back" => Place::Back,
        "home" | "home screen" => Place::Home,
        "recent" | "recents" | "recent apps" | "app switcher" => Place::Recent,
        "notifications" | "notification shade" | "notification panel" | "open notifications" => Place::Notifications,
        "quick settings" | "open quick settings" | "control center" | "control centre" => Place::Controls,
        _ => return None,
    })
}

pub fn read(line: &str) -> Option<Step> {
    let line = line.trim().trim_start_matches(['-', '*', '•']).trim_start();
    let line = line.split_once(". ").filter(|(at, _)| at.parse::<u8>().is_ok()).map_or(line, |(_, rest)| rest);
    let found = parts(line);
    let Token::Word(verb) = &found.first()?.token else {
        return None;
    };
    let rest = &found[1..];
    let raw = line[found[0].to..].trim_start_matches(':').trim();
    let whole = |how: Press| target(line, rest).filter(|on| *on != Target::Focus).map(|on| Step::Tap { on, how });
    if let Some(to) = place(line) {
        return Some(Step::Go(to));
    }
    match verb.as_str() {
        "look" | "read" | "see" | "refresh" => Some(Step::Look),
        "picture" | "screenshot" | "photo" => Some(Step::Picture),
        "open" | "launch" | "start" | "switch" => {
            let name = raw.trim_start_matches("to ").trim_matches(['"', '\'', '“', '”', '‘', '’', '`']).trim();
            (!name.is_empty()).then(|| Step::Open(name.to_string()))
        }
        "choose" | "select" | "pick" if let Some((from, text)) = picked(rest) => Some(Step::Pick { from, text }),
        "tap" | "click" | "choose" | "select" | "pick" | "toggle" | "check" => {
            let twice = rest.iter().any(|part| is(part, TWICE));
            whole(if twice { Press::Double } else { Press::Once })
        }
        "double" | "doubleclick" | "double-click" | "doubletap" | "double-tap" => {
            let skip = usize::from(rest.first().is_some_and(|part| is(part, &["tap", "click"])));
            target(line, &rest[skip..]).map(|on| Step::Tap { on, how: Press::Double })
        }
        "hold" | "long" | "longpress" | "long-press" | "menu" | "rightclick" | "right-click" | "right" => {
            let skip = usize::from(rest.first().is_some_and(|part| is(part, &["press", "tap", "click", "for"])));
            target(line, &rest[skip..]).map(|on| Step::Tap { on, how: Press::Menu })
        }
        "press" | "key" | "keys" | "hit" | "shortcut" => {
            if let Some(to) = place(raw) {
                return Some(Step::Go(to));
            }
            if raw.starts_with("scroll") {
                return read(raw);
            }
            let number = matches!(rest.first().map(|part| &part.token), Some(Token::Number(_)));
            let named = matches!(rest.first().map(|part| &part.token), Some(Token::Quoted(_)));
            if verb == "press" && (number || named) {
                return whole(Press::Once);
            }
            match Keys::read(raw) {
                Some(keys) if keys.mods.is_empty() && keys.key.len() > 5 && keys.key.starts_with("page_") => {
                    let way = if keys.key == "page_up" { Way::Up } else { Way::Down };
                    Some(Step::Scroll { way, on: Target::Focus, times: 1 })
                }
                Some(keys) => Some(Step::Key(keys)),
                None if verb == "press" => whole(Press::Once),
                None => None,
            }
        }
        "enter" | "submit" => Some(Step::Key(Keys::plain("enter"))),
        "type" | "type_text" | "write" | "enter_text" | "input" | "fill" | "put" => typed(line, rest),
        "scroll" | "scroll_down" | "scroll_up" => {
            let way = match verb.as_str() {
                "scroll_up" => Way::Up,
                "scroll_down" => Way::Down,
                _ => way(rest).unwrap_or(Way::Down),
            };
            let far = rest.iter().any(|part| is(part, &["top", "bottom", "end"]));
            let on = inside(line, rest);
            let times = |at: usize| rest.get(at + 1).is_some_and(|next| is(next, &["times", "time"]));
            let count = rest.iter().enumerate().find_map(|(at, part)| match part.token {
                Token::Number(number) if on == Target::Focus || times(at) => Some((number, times(at))),
                _ => None,
            });
            Some(match count {
                _ if far => Step::Scroll { way, on, times: WHOLE },
                Some((number, false)) if number > usize::from(FEW) => Step::Scroll { way, on: Target::Item(number), times: 1 },
                count => {
                    let times = count.map_or(1, |(count, _)| count.clamp(1, usize::from(WHOLE)) as u8);
                    Step::Scroll { way, on, times }
                }
            })
        }
        "swipe" | "flick" => {
            let way = way(rest)?;
            let on = match inside(line, rest) {
                Target::Focus => rest
                    .iter()
                    .find_map(|part| match part.token {
                        Token::Number(number) => Some(Target::Item(number)),
                        _ => None,
                    })
                    .unwrap_or(Target::Focus),
                on => on,
            };
            Some(Step::Swipe { way, on })
        }
        "drag" | "move" => {
            if let Some(at) = rest.iter().position(|part| is(part, &["to", "onto", "into", "->", "→"])) {
                let (from, (to, app)) = (target(line, &rest[..at])?, dropped(line, &rest[at + 1..])?);
                return Some(Step::Drag { from, to, app });
            }
            let numbers: Vec<usize> = rest
                .iter()
                .filter_map(|part| match part.token {
                    Token::Number(number) => Some(number),
                    _ => None,
                })
                .collect();
            match numbers[..] {
                [from, to] => Some(Step::Drag { from: Target::Item(from), to: Target::Item(to), app: String::new() }),
                [x, y, to_x, to_y] => Some(Step::Drag { from: spot(x, y), to: spot(to_x, to_y), app: String::new() }),
                _ => None,
            }
        }
        "zoom" | "pinch" => {
            let closer = !rest.iter().any(|part| is(part, &["out", "less"]));
            let rest = rest.iter().filter(|part| !is(part, &["in", "out"])).cloned().collect::<Vec<_>>();
            Some(Step::Zoom { closer, on: target(line, &rest).unwrap_or(Target::Focus) })
        }
        "find" | "scroll_to" => {
            let words = said(line, rest);
            (!words.is_empty()).then_some(Step::Find(words))
        }
        "wait" | "pause" | "sleep" => {
            let number = rest.iter().find_map(|part| match part.token {
                Token::Number(number) => u32::try_from(number.max(1)).ok(),
                _ => None,
            });
            let until = rest.iter().find_map(|part| match &part.token {
                Token::Quoted(text) => Some(text.trim().to_string()),
                _ => None,
            });
            let waits = until.is_some();
            Some(Step::Wait {
                seconds: number.unwrap_or(if waits { WAIT_FOR } else { 2 }),
                until: until.unwrap_or_default(),
            })
        }
        "point" | "show" | "highlight" => {
            let on = target(line, rest)?;
            let quoted = rest.iter().filter(|part| matches!(part.token, Token::Quoted(_))).count();
            let say = match (&on, quoted) {
                (Target::Named(_), 0 | 1) => String::new(),
                (_, 0) => {
                    let numbers = if matches!(on, Target::At(..)) { 2 } else { 1 };
                    let last = rest.iter().filter(|part| matches!(part.token, Token::Number(_))).nth(numbers - 1);
                    last.map_or_else(String::new, |last| line[last.to..].trim_matches([' ', ':', ',']).to_string())
                }
                _ => said(line, rest),
            };
            Some(Step::Point { on, say })
        }
        _ => None,
    }
}

fn from_object(value: &Value) -> Option<Step> {
    let text = |names: &[&str]| {
        names.iter().find_map(|name| match &value[*name] {
            Value::String(text) => Some(text.trim().to_string()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        })
    };
    let verb = text(&["action", "step", "type", "do", "name"])?.to_lowercase().replace("go_", "");
    let verb = match text(&["how"]).unwrap_or_default().as_str() {
        "double" | "twice" => "double".to_string(),
        "right" | "menu" | "hold" | "long" => "hold".into(),
        _ => match verb.as_str() {
            "press_key" => "press".into(),
            "double_tap" | "double_click" => "double".into(),
            "long_press" | "right_click" => "hold".into(),
            _ => verb,
        },
    };
    let on = text(&["item", "on", "target", "number", "field"]).map(|on| match on.parse::<usize>() {
        Ok(number) => number.to_string(),
        Err(_) => format!("'{on}'"),
    });
    let place = text(&["x"]).zip(text(&["y"])).map(|(x, y)| format!("at {x} {y}"));
    let on = on.or(place).unwrap_or_default();
    let words = text(&["text", "words", "value"]);
    if ["type", "type_text", "input_text", "write"].contains(&verb.as_str()) {
        let mut step = read(&format!("type {on} 'x'"))?;
        if let Step::Type { text, enter, .. } = &mut step {
            *text = words.unwrap_or_default();
            *enter = value["enter"] == true;
        }
        return Some(step);
    }
    if ["drag", "move"].contains(&verb.as_str())
        && let Some(app) = text(&["app"])
    {
        let to = text(&["to"]).unwrap_or_else(|| "window".into());
        return read(&format!("drag {on} to {to} in {app}"));
    }
    let more = [text(&["way", "direction", "key", "keys", "app"]), Some(on), text(&["to"]).map(|to| format!("to {to}")), words.map(|words| format!("'{words}'"))];
    let more: Vec<String> = more.into_iter().flatten().filter(|part| !part.is_empty()).collect();
    read(&format!("{verb} {}", more.join(" ")))
}

fn separate(text: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut close = None;
    for (at, letter) in text.char_indices() {
        let last = found.last_mut().unwrap_or_else(|| unreachable!());
        match close {
            Some(end) if letter == end && ends_a_quote(&text[at + letter.len_utf8()..]) => close = None,
            Some(_) => {}
            None if letter == '\n' || letter == ';' => {
                found.push(String::new());
                continue;
            }
            None if last.is_empty() || last.ends_with(char::is_whitespace) => close = closing(letter),
            None => {}
        }
        last.push(letter);
    }
    found.into_iter().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect()
}

pub fn complete(text: &str) -> (Vec<String>, bool) {
    let mut found = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        if rest.starts_with(']') {
            return (found, true);
        }
        let Some(inner) = rest.strip_prefix('"') else {
            return (found, false);
        };
        let end = inner.match_indices('"').map(|(at, _)| at).find(|at| {
            let slashes = inner[..*at].chars().rev().take_while(|letter| *letter == '\\').count();
            slashes % 2 == 0 && inner[at + 1..].trim_start().starts_with([',', ']'])
        });
        let Some(end) = end else {
            return (found, false);
        };
        let piece = &inner[..end];
        found.push(serde_json::from_str(&format!("\"{piece}\"")).unwrap_or_else(|_| unescaped(piece)));
        rest = &inner[end + 1..];
    }
}

pub fn read_all(value: &Value) -> (Vec<Step>, String) {
    let whole;
    let values: Vec<Value> = match value {
        Value::Array(items) => items.clone(),
        Value::String(text) if text.trim_start().starts_with('[') => {
            whole = text.trim_start();
            match serde_json::from_str(whole) {
                Ok(Value::Array(items)) => items,
                _ => complete(&format!("{}]", &whole[1..])).0.into_iter().map(Value::from).collect(),
            }
        }
        Value::Null => Vec::new(),
        other => vec![other.clone()],
    };
    let mut steps = Vec::new();
    for value in &values {
        let lines = match value {
            Value::String(text) => separate(text),
            Value::Object(_) => match from_object(value) {
                Some(step) => {
                    steps.push(step);
                    continue;
                }
                None => vec![value.to_string()],
            },
            _ => vec![value.to_string()],
        };
        for line in lines {
            match read(&line) {
                Some(step) => steps.push(step),
                None => return (steps, format!("“{}” is not a step. {}", super::short(&line, 80), help(false))),
            }
        }
    }
    let empty = steps.is_empty();
    (steps, if empty { help(false) } else { String::new() })
}

pub fn help(sees: bool) -> String {
    let own = if PHONE {
        "tap N, hold N, type N 'words' enter, scroll down, swipe left, drag N to N, zoom in, back, home, recent apps, notifications, quick settings, open Maps"
    } else {
        "tap N, double N, hold N for its menu, type N 'words' enter, key cmd+l, scroll down, drag N to N, drag N to 'Drafts' in Mail (drops it in another app), zoom in, open Notes"
    };
    let picture = if sees {
        " picture shows you the screen itself, then tap at 500 300 presses a place in it, counted 0 to 1000 across and down."
    } else {
        ""
    };
    format!("Steps are, with an item's own number from the screen for N: {own}, find 'words' (scrolls until they show), wait 2, wait 'words', look, point N 'what to do' (marks it for the user and waits until they did it).{picture}")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_step_is_read_however_it_is_written() {
        for (written, wanted) in [
            ("tap 4", "tap 4"),
            ("click on item 4", "tap 4"),
            ("1. tap #4", "tap 4"),
            ("- Tap 'Send'", "tap 'Send'"),
            ("tap the Send button", "tap 'Send button'"),
            ("tap at 500 300", "tap at 500 300"),
            ("tap (500, 300)", "tap at 500 300"),
            ("tap at 4000 300", "tap at 1000 300"),
            ("double tap 3", "double 3"),
            ("click 3 twice", "double 3"),
            ("right click 7", "hold 7"),
            ("long press 'Photo'", "hold 'Photo'"),
            ("type 3 'Hello, it''s me' enter", "type 3 'Hello, it''s me' enter"),
            ("type \"I'll be late\" in 5", "type 5 'I'll be late'"),
            ("type 'milk' into 'Search' and press enter", "type 'Search' 'milk' enter"),
            ("type नमस्ते", "type 'नमस्ते'"),
            ("select 4 'Eye test' enter", "choose 4 'Eye test'"),
            ("choose 'Eye test' in 4", "choose 4 'Eye test'"),
            ("pick 'Eye test' from 'Visit'", "choose 'Visit' 'Eye test'"),
            ("select 'Inbox'", "tap 'Inbox'"),
            ("select 4", "tap 4"),
            ("press enter", "key enter"),
            ("press shift+tab", "key shift+tab"),
            ("press “enter”", "tap 'enter'"),
            ("key 'enter'", "key enter"),
            ("press 4", "tap 4"),
            ("go back", "back"),
            ("press home", "home"),
            ("open notifications", "notifications"),
            ("open Google Maps", "open Google Maps"),
            ("launch 'Notes'", "open Notes"),
            ("scroll", "scroll down"),
            ("scroll up 3 times", "scroll up 3 times"),
            ("scroll down 10 times", "scroll down 10 times"),
            ("scroll 12", "scroll down in 12"),
            ("scroll down in 6", "scroll down in 6"),
            ("scroll to the bottom", "scroll down 10 times"),
            ("swipe left on 2", "swipe left in 2"),
            ("drag 3 to 9", "drag 3 to 9"),
            ("drag 3 to the item in 9", "drag 3 to 9"),
            ("drag 3 to 'Drafts' in Mail", "drag 3 to 'Drafts' in Mail"),
            ("drag 'plan.pdf' onto Sara Khan in the 'WhatsApp'", "drag 'plan.pdf' to 'Sara Khan' in WhatsApp"),
            ("move item 3 into the app Google Chrome", "drag 3 to window in Google Chrome"),
            ("drag 3 to window in Mail", "drag 3 to window in Mail"),
            ("drag 3 to at 200 700 in Finder", "drag 3 to at 200 700 in Finder"),
            ("drag at 100 200 to at 300 400", "drag at 100 200 to at 300 400"),
            ("zoom in", "zoom in"),
            ("pinch out", "zoom out"),
            ("find 'Battery saver'", "find 'Battery saver'"),
            ("wait 'Done'", "wait 'Done'"),
            ("wait 2 seconds", "wait 2"),
            ("point 4 'Press here'", "point 4 'Press here'"),
            ("look", "look"),
            ("screenshot", "picture"),
        ] {
            let step = read(written).unwrap_or_else(|| panic!("{written}"));
            assert_eq!(step.to_string(), wanted, "{written}");
            assert_eq!(read(&step.to_string()), Some(step), "{wanted}");
        }
        for written in ["", "please", "make it nice", "swipe", "tap", "drag 3"] {
            assert_eq!(read(written), None, "{written}");
        }
    }

    #[test]
    fn steps_come_as_a_list_a_text_or_objects() {
        for (written, wanted) in [
            (json!(["open Notes", "tap 2"]), "open Notes, tap 2"),
            (json!("open Notes; tap 2"), "open Notes, tap 2"),
            (json!("open Notes\ntap 2"), "open Notes, tap 2"),
            (json!("[\"open Notes\", \"tap 2\"]"), "open Notes, tap 2"),
            (json!("[\"open Notes\", \"tap 2\""), "open Notes, tap 2"),
            (json!([{ "action": "tap", "item": 2 }]), "tap 2"),
            (json!([{ "action": "type_text", "item": 2, "text": "it's; fine", "enter": true }]), "type 2 'it's; fine' enter"),
            (json!([{ "action": "tap", "x": 10, "y": 20 }]), "tap at 10 20"),
            (json!([{ "action": "press_key", "key": "enter" }]), "key enter"),
            (json!([{ "action": "tap", "item": 3, "how": "double" }]), "double 3"),
            (json!({ "action": "drag", "item": 3, "to": 9 }), "drag 3 to 9"),
            (json!({ "action": "drag", "item": 3, "to": "Drafts", "app": "Mail" }), "drag 3 to 'Drafts' in Mail"),
            (json!({ "action": "drag", "item": 3, "app": "Mail" }), "drag 3 to window in Mail"),
        ] {
            let (steps, problem) = read_all(&written);
            let shown: Vec<String> = steps.iter().map(Step::to_string).collect();
            assert_eq!((shown.join(", ").as_str(), problem.as_str()), (wanted, ""), "{written}");
        }
        let (steps, problem) = read_all(&json!(["tap 2", "dance", "tap 3"]));
        assert_eq!(steps.len(), 1);
        assert!(problem.contains("dance"), "{problem}");
        let (steps, problem) = read_all(&json!(vec!["tap 1"; 40]));
        assert_eq!((steps.len(), problem.as_str()), (40, ""));
        assert_eq!(read("wait 45"), Some(Step::Wait { seconds: 45, until: String::new() }));
        assert!(!read_all(&Value::Null).1.is_empty());
    }

    #[test]
    fn only_finished_steps_are_taken_while_the_model_writes() {
        for (written, wanted, ended) in [
            ("", vec![], false),
            ("\"tap 1", vec![], false),
            ("\"tap 1\"", vec![], false),
            ("\"tap 1\", \"ty", vec!["tap 1"], false),
            ("\"type 'a \\\"b\\\"'\", ", vec!["type 'a \"b\"'"], false),
            ("\"tap 1\", \"tap 2\"]", vec!["tap 1", "tap 2"], true),
        ] {
            assert_eq!(complete(written), (wanted.into_iter().map(String::from).collect(), ended), "{written}");
        }
    }

    #[test]
    fn dangerous_shortcuts_are_never_pressed_and_final_ones_ask() {
        for (keys, wanted) in [
            ("cmd+l", "light"),
            ("ctrl+tab", "light"),
            ("copy", "light"),
            ("page down", "light"),
            ("enter", "heavy"),
            ("delete", "heavy"),
            ("cmd+q", "heavy"),
            ("alt+f4", "heavy"),
            ("cmd+space", "never"),
            ("ctrl+`", "never"),
            ("f12", "never"),
            ("ctrl+alt+delete", "never"),
        ] {
            let weight = match Keys::read(keys).unwrap_or_else(|| panic!("{keys}")).weight() {
                Weight::Light => "light",
                Weight::Heavy => "heavy",
                Weight::Never(_) => "never",
            };
            assert_eq!(weight, wanted, "{keys}");
        }
        for keys in ["", "hello", "hyper+x"] {
            assert_eq!(Keys::read(keys), None, "{keys}");
        }
    }

    #[test]
    fn every_step_the_help_names_can_be_read() {
        for sees in [false, true] {
            let help = help(sees);
            let (_, list) = help.split_once(": ").unwrap();
            for step in list.split('.').next().unwrap().split(", ") {
                let step = step.replace(" N", " 4");
                let step = step.split(" (").next().unwrap().replace(" for its menu", "").replace(" enter", "");
                assert!(read(&step).is_some(), "{step}");
            }
        }
    }
}
