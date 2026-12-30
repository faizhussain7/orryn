use std::collections::HashMap;

const MAX_NODES: usize = 200;
const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Card,
    Row,
    Column,
    Grid,
    Section,
    Tabs,
    Tab,
    Title,
    Text,
    Note,
    Badge,
    Link,
    Stat,
    Progress,
    Ring,
    Rating,
    Callout,
    Chart,
    Line,
    Share,
    Table,
    Step,
    Bullet,
    Check,
    Divider,
    Picture,
    Button,
    Input,
    Slider,
    Toggle,
    Choose,
    Each,
    Facts,
    Plan,
    Deck,
    Timer,
    Countdown,
    File,
}

impl Kind {
    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "card" => Self::Card,
            "row" => Self::Row,
            "column" | "col" => Self::Column,
            "grid" => Self::Grid,
            "section" => Self::Section,
            "tabs" => Self::Tabs,
            "tab" => Self::Tab,
            "title" | "heading" => Self::Title,
            "text" => Self::Text,
            "note" => Self::Note,
            "badge" => Self::Badge,
            "link" => Self::Link,
            "stat" | "metric" => Self::Stat,
            "progress" => Self::Progress,
            "ring" | "gauge" => Self::Ring,
            "rating" | "stars" => Self::Rating,
            "callout" | "alert" | "tip" | "quote" => Self::Callout,
            "chart" | "bars" => Self::Chart,
            "line" | "lines" | "trend" => Self::Line,
            "share" | "pie" | "donut" | "breakdown" => Self::Share,
            "table" => Self::Table,
            "step" => Self::Step,
            "bullet" | "item" => Self::Bullet,
            "check" | "checkbox" => Self::Check,
            "divider" => Self::Divider,
            "button" => Self::Button,
            "input" => Self::Input,
            "slider" => Self::Slider,
            "toggle" => Self::Toggle,
            "choose" | "choice" | "select" => Self::Choose,
            "each" | "repeat" | "for" => Self::Each,
            "facts" | "details" | "keyvalue" => Self::Facts,
            "plan" | "steps" | "roadmap" => Self::Plan,
            "deck" | "carousel" | "cards" => Self::Deck,
            "file" | "document" => Self::File,
            "timer" | "stopwatch" => Self::Timer,
            "countdown" => Self::Countdown,
            _ => return None,
        })
    }

    fn holds_lines(self) -> bool {
        matches!(
            self,
            Self::Chart | Self::Line | Self::Share | Self::Table | Self::Facts | Self::Plan
        )
    }

    fn names_value(self) -> bool {
        matches!(
            self,
            Self::Check | Self::Input | Self::Slider | Self::Toggle | Self::Choose
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Ask(String),
    Copy(String),
    Open(String),
    Remember(String),
    Set(String, String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub kind: Kind,
    pub args: Vec<String>,
    pub id: String,
    pub when: Option<String>,
    pub tone: String,
    pub start: Option<String>,
    pub trend: Option<String>,
    pub unit: String,
    pub right: Option<String>,
    pub why: String,
    pub on: String,
    pub action: Option<Action>,
    pub lines: Vec<String>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn arg(&self, index: usize) -> &str {
        self.args.get(index).map_or("", String::as_str)
    }

    fn is_hollow(&self) -> bool {
        matches!(
            self.kind,
            Kind::Card | Kind::Row | Kind::Column | Kind::Grid | Kind::Section | Kind::Deck
        ) && self.args.is_empty()
            && self.children.is_empty()
    }

    fn new(kind: Kind) -> Self {
        Self {
            kind,
            args: Vec::new(),
            id: String::new(),
            when: None,
            tone: String::new(),
            start: None,
            trend: None,
            unit: String::new(),
            right: None,
            why: String::new(),
            on: String::new(),
            action: None,
            lines: Vec::new(),
            children: Vec::new(),
        }
    }
}

pub enum Part {
    Markdown(String),
    Surface(Vec<Node>),
    Page(String),
}

pub fn has_page(body: &str) -> bool {
    body.contains('<') && split(body).iter().any(|part| matches!(part, Part::Page(_)))
}

fn bare_page(body: &str) -> Option<Vec<Part>> {
    let start = body.trim_start();
    let lower = start.to_ascii_lowercase();
    if !lower.starts_with("<!doctype html") && !lower.starts_with("<html") {
        return None;
    }
    let end = lower
        .rfind("</html>")
        .map_or(start.len(), |at| at + "</html>".len());
    let mut parts = vec![Part::Page(start[..end].to_string())];
    let rest = start[end..].trim().trim_matches('`').trim();
    if !rest.is_empty() {
        parts.push(Part::Markdown(rest.to_string()));
    }
    Some(parts)
}

fn opens(mark: &str, next: Option<&str>) -> bool {
    matches!(mark, "```ui" | "```surface")
        || mark == "```" && next.is_some_and(|line| line.trim_start().starts_with("card "))
}

pub fn split(body: &str) -> Vec<Part> {
    if let Some(parts) = bare_page(body) {
        return parts;
    }
    let mut parts = Vec::new();
    let mut prose = String::new();
    let mut page: Option<(String, String)> = None;
    let mut block: Option<String> = None;
    let mut code = false;
    let mut lines = body.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let mark = line.trim().to_ascii_lowercase();
        if let Some((fence, source)) = &mut page {
            if mark != "```" {
                source.push_str(line);
            } else if crate::page::is_page(source) {
                parts.push(Part::Page(std::mem::take(source)));
                page = None;
            } else {
                prose = format!("{fence}{source}{line}");
                page = None;
            }
            continue;
        }
        match &mut block {
            Some(_) if mark == "```ui" => {}
            Some(source) if mark.starts_with("```") => {
                parts.push(Part::Surface(parse(source)));
                block = None;
            }
            Some(source) => source.push_str(line),
            None if !code && opens(&mark, lines.peek().copied()) => {
                if !prose.trim().is_empty() {
                    parts.push(Part::Markdown(prose.trim_matches('\n').to_string()));
                }
                prose.clear();
                block = Some(String::new());
            }
            None if !code && (mark == "```html" || mark == "```svg") => {
                if !prose.trim().is_empty() {
                    parts.push(Part::Markdown(prose.trim_matches('\n').to_string()));
                }
                prose.clear();
                page = Some((line.to_string(), String::new()));
            }
            None => {
                if mark.starts_with("```") {
                    code = !code;
                }
                prose.push_str(line);
            }
        }
    }
    if let Some((fence, source)) = page {
        if crate::page::is_page(&source) {
            parts.push(Part::Page(source));
            return parts;
        }
        prose = fence + &source;
    }
    if let Some(mut source) = block {
        let last = source.rsplit('\n').next().unwrap_or_default().trim();
        if !last.contains(' ') {
            source.truncate(source.rfind('\n').unwrap_or(0));
        }
        parts.push(Part::Surface(parse(&source)));
    } else if !prose.trim().is_empty() {
        parts.push(Part::Markdown(prose.trim_matches('\n').to_string()));
    }
    parts
}

pub fn unfinished(body: &str) -> bool {
    let mut open = false;
    let mut code = false;
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let mark = line.trim().to_ascii_lowercase();
        if open {
            open = !(mark.starts_with("```") && mark != "```ui");
        } else if mark.starts_with("```") {
            if code || !opens(&mark, lines.peek().copied()) {
                code = !code;
            } else {
                open = true;
            }
        }
    }
    open
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveLink {
    pub title: String,
    pub url: String,
    pub map: bool,
}

const LIVE_PAGES: usize = 2;

fn is_map(url: &str) -> bool {
    let rest = url.strip_prefix("https://").unwrap_or_default();
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    [
        "google.com/maps",
        "maps.google.com/",
        "maps.app.goo.gl/",
        "maps.apple.com/",
        "openstreetmap.org/",
        "bing.com/maps",
    ]
    .iter()
    .any(|start| rest.starts_with(start))
}

fn markdown_link(text: &str) -> Option<(&str, &str)> {
    let (title, rest) = text.strip_prefix('[')?.split_once("](")?;
    Some((title, rest.split_once(')')?.0))
}

pub fn live_links(answer: &str) -> Vec<LiveLink> {
    let mut found: Vec<LiveLink> = Vec::new();
    let mut code = false;
    for line in answer.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            code = !code;
        }
        if code || line.starts_with("Sources:") {
            continue;
        }
        let bare = line.trim_matches(['<', '>', '*']);
        let alone = match markdown_link(bare) {
            Some((title, url)) if bare.ends_with(')') && bare.matches("](").count() == 1 => {
                Some((title, url))
            }
            _ if bare.starts_with("https://") && !bare.contains(char::is_whitespace) => {
                Some(("", bare))
            }
            _ => None,
        };
        let mut links: Vec<(&str, &str, bool)> = alone
            .into_iter()
            .map(|(title, url)| (title, url, true))
            .collect();
        if links.is_empty() {
            links = line
                .match_indices("https://")
                .map(|(at, _)| {
                    let end = line[at..]
                        .find(|c: char| c.is_whitespace() || ")>]\"`".contains(c))
                        .map_or(line.len(), |end| at + end);
                    ("", line[at..end].trim_end_matches(['.', ',', ';']), false)
                })
                .collect();
        }
        for (title, url, alone) in links {
            let map = is_map(url);
            let full = if map {
                found.iter().any(|link| link.map)
            } else {
                !alone || found.iter().filter(|link| !link.map).count() >= LIVE_PAGES
            };
            if full
                || !url.starts_with("https://")
                || !crate::reader::is_public(url)
                || invented(url)
                || found.iter().any(|link| link.url == url)
            {
                continue;
            }
            let host = url["https://".len()..]
                .split(['/', '?', '#'])
                .next()
                .unwrap_or_default();
            let named = title.chars().any(char::is_alphabetic) && !title.starts_with("http");
            found.push(LiveLink {
                title: match (named, map) {
                    (true, _) => title.to_string(),
                    (false, true) => "Map".to_string(),
                    (false, false) => host.trim_start_matches("www.").to_string(),
                },
                url: url.to_string(),
                map,
            });
        }
    }
    found
}

pub fn places_pictures(body: &str, count: usize) -> bool {
    fn any(nodes: &[Node], count: usize) -> bool {
        nodes.iter().any(|node| {
            let placed = node.kind == Kind::Picture
                && node.arg(0).parse().is_ok_and(|n| (1..=count).contains(&n));
            placed || any(&node.children, count)
        })
    }
    split(body)
        .iter()
        .any(|part| matches!(part, Part::Surface(nodes) if any(nodes, count)))
}

pub fn caption_pictures(body: &str, pictures: &mut [crate::genui::Picture]) {
    fn walk(nodes: &[Node], pictures: &mut [crate::genui::Picture]) {
        for node in nodes {
            let number = node.arg(0).parse::<usize>().unwrap_or(0);
            if node.kind == Kind::Picture
                && let Some(picture) = pictures.get_mut(number.wrapping_sub(1))
                && let Some(caption) = node.args.get(1)
                && !caption.contains('{')
            {
                picture.title = caption.clone();
            }
            walk(&node.children, pictures);
        }
    }
    for part in split(body) {
        if let Part::Surface(nodes) = part {
            walk(&nodes, pictures);
        }
    }
}

pub fn parse(source: &str) -> Vec<Node> {
    let mut stack: Vec<(usize, Node)> = Vec::new();
    let mut roots = Vec::new();
    let mut count = 0;
    for raw in source.lines() {
        let indent = raw.len() - raw.trim_start().len();
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|(depth, _)| *depth >= indent) {
            close(&mut stack, &mut roots);
        }
        if let Some((_, parent)) = stack.last_mut()
            && parent.kind.holds_lines()
        {
            parent.lines.push(line.to_string());
            continue;
        }
        if count >= MAX_NODES {
            break;
        }
        let Some(node) = node(line) else {
            continue;
        };
        count += 1;
        if stack.len() >= MAX_DEPTH {
            close(&mut stack, &mut roots);
        }
        stack.push((indent, node));
    }
    while !stack.is_empty() {
        close(&mut stack, &mut roots);
    }
    roots
}

fn close(stack: &mut Vec<(usize, Node)>, roots: &mut Vec<Node>) {
    if let Some((_, node)) = stack.pop()
        && !node.is_hollow()
    {
        match stack.last_mut() {
            Some((_, parent)) => parent.children.push(node),
            None => roots.push(node),
        }
    }
}

fn invented(url: &str) -> bool {
    ["example.com", "example.org", "placeholder", "url_here"]
        .iter()
        .any(|mark| url.to_ascii_lowercase().contains(mark))
}

fn node(line: &str) -> Option<Node> {
    let line = line.strip_prefix("- ").unwrap_or(line);
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let word = word.trim_end_matches(':').to_ascii_lowercase();
    let rest = rest.trim_start();
    if rest.is_empty() && matches!(word.as_str(), "end" | "ui") {
        return None;
    }
    let element_like = rest.starts_with('"') || rest.starts_with('\'') || rest.starts_with("http");
    if matches!(
        word.as_str(),
        "image" | "img" | "picture" | "photo" | "gallery"
    ) {
        let mut args = tokens(cut_action(rest).0)
            .into_iter()
            .map(|(token, _)| token);
        if let Some(number) = args.next().filter(|n| n.parse::<usize>().is_ok()) {
            let mut picture = Node::new(Kind::Picture);
            picture.args.push(number);
            picture.args.extend(args);
            return Some(picture);
        }
        if element_like {
            return None;
        }
    }
    let bare = !element_like && crate::place::of(cut_action(rest).0).is_some();
    let kind = Kind::from_word(&word).filter(|kind| *kind != Kind::File || element_like || bare);
    let Some(kind) = kind else {
        let shown = if element_like {
            let quoted: Vec<String> = tokens(cut_action(rest).0)
                .into_iter()
                .filter_map(|(token, quoted)| quoted.then_some(token))
                .collect();
            quoted.join(" ")
        } else {
            line.to_string()
        };
        let mut text = Node::new(Kind::Text);
        text.args.push(shown);
        return (!text.arg(0).is_empty()).then_some(text);
    };
    let mut node = Node::new(kind);
    let (head, action) = cut_action(rest);
    node.action = action.map(parse_action);
    let (path, head) = if kind == Kind::File && bare { cut_path(head) } else { ("", head) };
    if !path.is_empty() {
        node.args.push(path.to_string());
    }
    for (token, quoted) in tokens(head) {
        match token.split_once('=') {
            Some((key, value)) if !quoted && !key.is_empty() => {
                let value = value.trim_matches('"').to_string();
                match key {
                    "id" => node.id = value,
                    "when" | "if" => node.when = Some(value),
                    "tone" => node.tone = value,
                    "start" | "default" => node.start = Some(value),
                    "trend" | "spark" => node.trend = Some(value),
                    "unit" => node.unit = value,
                    "right" | "correct" => node.right = Some(value),
                    "why" | "because" => node.why = value,
                    "on" | "device" if kind == Kind::File => node.on = value,
                    _ => node.args.push(value),
                }
            }
            _ => node.args.push(token),
        }
    }
    if kind == Kind::Each {
        if matches!(node.arg(1), "in" | "of" | "over") {
            node.args.remove(1);
        }
        if node.args.len() < 2 || !is_name(node.arg(0)) {
            return None;
        }
    }
    if kind.names_value() && node.id.is_empty() {
        let named = node.args.len() > 1 && is_name(node.arg(0));
        node.id = if named {
            node.args.remove(0)
        } else {
            node.arg(0).to_string()
        };
    }
    if kind == Kind::Link
        && node
            .args
            .last()
            .is_none_or(|url| !url.starts_with("http") || invented(url))
    {
        return None;
    }
    if matches!(&node.action, Some(Action::Open(url)) if invented(url)) {
        return None;
    }
    Some(node)
}

fn is_name(word: &str) -> bool {
    !word.is_empty()
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn cut_path(head: &str) -> (&str, &str) {
    let end = [" \"", " '", " on=", " device="].iter().filter_map(|mark| head.find(mark)).min();
    let (path, rest) = head.split_at(end.unwrap_or(head.len()));
    (path.trim(), rest)
}

fn cut_action(rest: &str) -> (&str, Option<&str>) {
    let mut quoted = false;
    let mut braces = 0usize;
    let mut previous = ' ';
    for (at, c) in rest.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            '>' if !quoted && braces == 0 && (previous == ' ' || previous == '-') => {
                let head = rest[..at].trim_end_matches('-');
                return (head, Some(rest[at + 1..].trim()));
            }
            _ => {}
        }
        previous = c;
    }
    (rest, None)
}

fn parse_action(text: &str) -> Action {
    let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
    let rest = rest.trim().trim_matches('"').to_string();
    match word {
        "copy" if !rest.is_empty() => Action::Copy(rest),
        "open" if rest.starts_with("http") => Action::Open(rest),
        "remember" if !rest.is_empty() => Action::Remember(rest),
        "set" => match rest.split_once('=') {
            Some((id, value)) => Action::Set(
                id.trim().to_string(),
                value.trim().trim_matches('"').to_string(),
            ),
            None => Action::Ask(text.to_string()),
        },
        "ask" if !rest.is_empty() => Action::Ask(rest),
        _ => Action::Ask(text.trim_matches('"').to_string()),
    }
}

fn tokens(text: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    let mut single = false;
    let mut was_quoted = false;
    let mut braces = 0usize;
    for (at, &c) in chars.iter().enumerate() {
        match c {
            '\'' if !quoted && token.is_empty() && !was_quoted => {
                quoted = true;
                single = true;
                was_quoted = true;
            }
            '\'' if quoted && single => {
                if chars.get(at + 1).is_none_or(|next| next.is_whitespace()) {
                    quoted = false;
                    single = false;
                } else {
                    token.push(c);
                }
            }
            '"' if quoted && single => token.push(c),
            '"' => {
                if token.is_empty() {
                    was_quoted = true;
                }
                quoted = !quoted;
                if !was_quoted {
                    token.push(c);
                }
            }
            '{' if !quoted => {
                braces += 1;
                token.push(c);
            }
            '}' if !quoted => {
                braces = braces.saturating_sub(1);
                token.push(c);
            }
            c if c.is_whitespace() && !quoted && braces == 0 => {
                if !token.is_empty() || was_quoted {
                    found.push((std::mem::take(&mut token), was_quoted));
                }
                was_quoted = false;
            }
            c => token.push(c),
        }
    }
    if !token.is_empty() || was_quoted {
        found.push((token, was_quoted));
    }
    found
}

pub fn defaults(nodes: &[Node], values: &mut HashMap<String, String>) {
    for node in nodes {
        let start = match node.kind {
            Kind::Slider => {
                let min = node.arg(1);
                let start = node.start.as_deref().or(node.args.get(3).map(String::as_str));
                Some(start.unwrap_or(min).to_string())
            }
            Kind::Toggle | Kind::Check => {
                let on = node.start.as_deref().unwrap_or(node.arg(1));
                Some(u8::from(matches!(on, "on" | "true" | "1" | "yes")).to_string())
            }
            Kind::Choose => Some(match node.start.as_deref() {
                Some("none" | "") => String::new(),
                _ if node.right.is_some() => String::new(),
                Some(chosen) => chosen.to_string(),
                None => node.arg(1).to_string(),
            }),
            Kind::Input => Some(String::new()),
            _ => None,
        };
        if let Some(start) = start {
            values.entry(node.id.clone()).or_insert(start);
        }
        if let Some(Action::Set(id, _)) = &node.action {
            values.entry(id.clone()).or_insert_with(|| "0".into());
        }
        defaults(&node.children, values);
    }
}

pub const LIVE: [&str; 4] = ["time", "today", "score", "questions"];

pub fn live(nodes: &[Node], values: &mut HashMap<String, String>) {
    fn count(nodes: &[Node], values: &HashMap<String, String>, found: &mut (usize, usize)) {
        for node in nodes {
            if let Some(right) = node.right.as_deref().filter(|_| node.kind == Kind::Choose) {
                found.1 += 1;
                found.0 += usize::from(values.get(&node.id).is_some_and(|picked| same(picked, right)));
            }
            count(&node.children, values, found);
        }
    }
    let mut found = (0, 0);
    count(nodes, values, &mut found);
    let now = chrono::Local::now();
    for (name, value) in LIVE.into_iter().zip([
        now.format("%H:%M").to_string(),
        now.format("%A, %-d %B").to_string(),
        found.0.to_string(),
        found.1.to_string(),
    ]) {
        values.entry(name.to_string()).or_insert(value);
    }
}

pub fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

pub fn grouped(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (before, digits) = rest.split_at(start);
        out.push_str(before);
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        let (whole, after) = digits.split_at(end);
        let decimal = out.ends_with('.') || out.ends_with(',');
        for (at, digit) in whole.chars().enumerate() {
            if at > 0 && !decimal && whole.len() > 3 && (whole.len() - at) % 3 == 0 {
                out.push(',');
            }
            out.push(digit);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

pub const MOST_REPEATS: usize = 24;

pub fn repeats(list: &str) -> Vec<String> {
    let parts: Vec<&str> = if list.contains(';') {
        list.split(';').collect()
    } else {
        list.split('\n').collect()
    };
    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .take(MOST_REPEATS)
        .map(str::to_string)
        .collect()
}

pub fn repeat_values(
    name: &str,
    item: &str,
    at: usize,
    count: usize,
    values: &mut HashMap<String, String>,
) {
    values.insert(name.to_string(), item.to_string());
    values.insert("i".into(), (at + 1).to_string());
    values.insert("n".into(), count.to_string());
    for (field, part) in item.split('|').enumerate() {
        values.insert(format!("{name}_{}", field + 1), part.trim().to_string());
    }
}

pub fn pair(line: &str) -> Option<(&str, &str)> {
    let line = line.strip_prefix("- ").unwrap_or(line).trim();
    let quoted = line.strip_prefix('"').and_then(|rest| rest.split_once('"'));
    let (name, value) = match quoted {
        Some((name, rest)) => {
            let rest = rest.trim_start();
            (name, rest.strip_prefix([':', '=']).unwrap_or(rest))
        }
        None => line.split_once(':').or_else(|| line.split_once('='))?,
    };
    let value = value.trim();
    let inside = value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    Some((name.trim(), inside.filter(|inside| !inside.contains('"')).unwrap_or(value)))
}

pub fn series(cells: &str) -> Vec<&str> {
    let split: Vec<&str> = if cells.contains('|') {
        cells.split('|').collect()
    } else {
        cells.split(", ").collect()
    };
    split
        .into_iter()
        .map(str::trim)
        .filter(|cell| !cell.is_empty())
        .collect()
}

pub fn number(cell: &str) -> Option<(f64, String)> {
    let cell = cell
        .trim()
        .trim_start_matches(['$', '₹', '€', '£', '~', '≈']);
    let end = cell
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',' || c == '-'))
        .unwrap_or(cell.len());
    let value = cell[..end].replace(',', "").parse::<f64>().ok()?;
    let unit = cell[end..].trim();
    (unit.chars().count() <= 6 && !unit.chars().any(|c| c.is_ascii_digit()))
        .then(|| (value, unit.to_string()))
}

pub fn fill(text: &str, values: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(length) = rest[open..].find('}') else {
            break;
        };
        let before = &rest[..open];
        out.push_str(before.strip_suffix("$$").map_or(before, |_| &before[..before.len() - 1]));
        let inside = &rest[open + 1..open + length];
        match evaluate(inside, values) {
            Some(value) => out.push_str(&value.show()),
            None => out.push_str(&rest[open..=open + length]),
        }
        rest = &rest[open + length + 1..];
    }
    out.push_str(rest);
    out.replace("**", "")
}

pub fn blank_unfilled(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(length) = rest[open..].find('}') else {
            break;
        };
        out.push_str(&rest[..open]);
        if is_name(&rest[open + 1..open + length]) {
            out.push('—');
        } else {
            out.push_str(&rest[open..=open + length]);
        }
        rest = &rest[open + length + 1..];
    }
    out.push_str(rest);
    out
}

pub fn holds(condition: &str, values: &HashMap<String, String>) -> bool {
    let condition = condition.trim().trim_start_matches('{');
    let condition = condition.trim_end_matches('}');
    evaluate(condition, values).is_none_or(|value| value.truth())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
}

impl Value {
    fn from_text(text: &str) -> Self {
        match text.trim().parse::<f64>() {
            Ok(number) if number.is_finite() => Self::Number(number),
            _ => Self::Text(text.to_string()),
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(_) => None,
        }
    }

    fn truth(&self) -> bool {
        match self {
            Self::Number(number) => *number != 0.0,
            Self::Text(text) => !text.is_empty(),
        }
    }

    pub fn show(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(number) if number.fract().abs() < 1e-9 => format!("{number:.0}"),
            Self::Number(number) => format!("{number:.2}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Value(Value),
    Name(String),
    Op(&'static str),
}

const OPERATORS: [&str; 19] = [
    "==", "!=", "<=", ">=", "&&", "||", "**", "^", "<", ">", "+", "-", "*", "/", "%", "(", ")", ",", "!",
];

fn lex(source: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = source.trim_start();
    while let Some(c) = rest.chars().next() {
        let used = if c.is_ascii_digit() || c == '.' {
            let end = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(rest.len());
            tokens.push(Token::Value(Value::Number(rest[..end].parse().ok()?)));
            end
        } else if c.is_alphabetic() || c == '_' {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            tokens.push(match &rest[..end] {
                "and" => Token::Op("&&"),
                "or" => Token::Op("||"),
                "not" => Token::Op("!"),
                name => Token::Name(name.to_string()),
            });
            end
        } else if c == '\'' || c == '"' {
            let end = rest[1..].find(c)?;
            tokens.push(Token::Value(Value::Text(rest[1..=end].to_string())));
            end + 2
        } else {
            let op = OPERATORS.into_iter().find(|op| rest.starts_with(op))?;
            tokens.push(Token::Op(op));
            op.len()
        };
        rest = rest[used..].trim_start();
    }
    (tokens.len() <= 64).then_some(tokens)
}

struct Reader<'a> {
    tokens: Vec<Token>,
    at: usize,
    values: &'a HashMap<String, String>,
}

pub fn evaluate(source: &str, values: &HashMap<String, String>) -> Option<Value> {
    if let Some(value) = values.get(source.trim()) {
        return Some(Value::from_text(value));
    }
    let mut reader = Reader {
        tokens: lex(source)?,
        at: 0,
        values,
    };
    let value = reader.binary(0)?;
    (reader.at == reader.tokens.len()).then_some(value)
}

const LEVELS: [&[&str]; 5] = [
    &["||"],
    &["&&"],
    &["==", "!=", "<", ">", "<=", ">="],
    &["+", "-"],
    &["*", "/", "%"],
];

impl Reader<'_> {
    fn take(&mut self, op: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Op(next)) if *next == op);
        self.at += usize::from(found);
        found
    }

    fn binary(&mut self, level: usize) -> Option<Value> {
        let Some(operators) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(op) = operators.iter().copied().find(|op| self.take(op)) {
            let right = self.binary(level + 1)?;
            left = apply(op, &left, &right)?;
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Value> {
        if self.take("-") {
            return Some(Value::Number(-self.unary()?.number()?));
        }
        if self.take("!") {
            let value = self.unary()?;
            return Some(Value::Number(f64::from(!value.truth())));
        }
        let base = self.single()?;
        if self.take("^") || self.take("**") {
            let power = self.unary()?;
            return apply("^", &base, &power);
        }
        Some(base)
    }

    fn single(&mut self) -> Option<Value> {
        if self.take("(") {
            let value = self.binary(0)?;
            return self.take(")").then_some(value);
        }
        let token = self.tokens.get(self.at)?.clone();
        self.at += 1;
        match token {
            Token::Value(value) => Some(value),
            Token::Name(name) if self.take("(") => self.call(&name),
            Token::Name(name) => self.values.get(&name).map(|v| Value::from_text(v)),
            Token::Op(_) => None,
        }
    }

    fn call(&mut self, name: &str) -> Option<Value> {
        let mut args = vec![self.binary(0)?];
        while self.take(",") {
            args.push(self.binary(0)?);
        }
        if !self.take(")") {
            return None;
        }
        if name == "if" {
            return (args.len() == 3).then(|| args[if args[0].truth() { 1 } else { 2 }].clone());
        }
        let numbers: Vec<f64> = args.iter().filter_map(Value::number).collect();
        let first = *numbers.first()?;
        Some(Value::Number(match name {
            "round" => {
                let scale = 10f64.powi(numbers.get(1).map_or(0, |d| *d as i32).clamp(0, 6));
                (first * scale).round() / scale
            }
            "floor" => first.floor(),
            "ceil" => first.ceil(),
            "abs" => first.abs(),
            "sqrt" => first.sqrt(),
            "pow" => first.powf(*numbers.get(1)?),
            "min" => numbers.iter().copied().fold(first, f64::min),
            "max" => numbers.iter().copied().fold(first, f64::max),
            _ => return None,
        }))
    }
}

fn apply(op: &str, left: &Value, right: &Value) -> Option<Value> {
    let truth = |yes: bool| Some(Value::Number(f64::from(yes)));
    match op {
        "||" => return truth(left.truth() || right.truth()),
        "&&" => return truth(left.truth() && right.truth()),
        "==" => return truth(left == right),
        "!=" => return truth(left != right),
        _ => {}
    }
    let (Some(a), Some(b)) = (left.number(), right.number()) else {
        return (op == "+").then(|| Value::Text(left.show() + &right.show()));
    };
    match op {
        "<" => truth(a < b),
        ">" => truth(a > b),
        "<=" => truth(a <= b),
        ">=" => truth(a >= b),
        _ => {
            let result = match op {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                "%" => a % b,
                "^" => a.powf(b),
                _ => return None,
            };
            result.is_finite().then_some(Value::Number(result))
        }
    }
}

const FUNCTIONS: [&str; 9] =
    ["if", "round", "floor", "ceil", "abs", "min", "max", "pow", "sqrt"];
const MOST_PROBLEMS: usize = 4;

fn sources(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut open: Option<String> = None;
    let mut code = false;
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let mark = line.trim().to_ascii_lowercase();
        match &mut open {
            Some(source) if mark.starts_with("```") => {
                found.push(std::mem::take(source));
                open = None;
            }
            Some(source) => {
                source.push_str(line);
                source.push('\n');
            }
            None if !code && opens(&mark, lines.peek().copied()) => {
                open = Some(String::new());
            }
            None => {
                if mark.starts_with("```") {
                    code = !code;
                }
            }
        }
    }
    found.extend(open);
    found
}

fn works(sum: &str, tokens: &[Token]) -> bool {
    let names = tokens.iter().filter_map(|token| match token {
        Token::Name(name) => Some(name.clone()),
        _ => None,
    });
    let values = names.zip([7.0, 3.1, 11.3, 5.7, 13.9].iter().cycle().map(f64::to_string)).collect();
    evaluate(sum, &values).is_some()
}

fn sums_in(text: &str, used: &mut Vec<String>, found: &mut Vec<String>) {
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(length) = rest[open..].find('}') else {
            break;
        };
        let sum = &rest[open + 1..open + length];
        let tokens = lex(sum);
        if sum.contains(['(', '+', '*', '/', '^'])
            && !tokens.as_ref().is_some_and(|tokens| works(sum, tokens))
        {
            found.push(format!("the sum {{{sum}}} cannot be worked out, so check its brackets and signs"));
        }
        if let Some(tokens) = tokens {
            for (at, token) in tokens.iter().enumerate() {
                if let Token::Name(name) = token
                    && !matches!(tokens.get(at + 1), Some(Token::Op("(")))
                    && !FUNCTIONS.contains(&name.as_str())
                    && !used.contains(name)
                {
                    used.push(name.clone());
                }
            }
        }
        rest = &rest[open + length + 1..];
    }
}

#[derive(Default)]
struct Audit {
    declared: Vec<String>,
    used: Vec<String>,
    found: Vec<String>,
    nodes: usize,
}

fn audit(nodes: &[Node], seen: &mut Audit) {
    for node in nodes {
        seen.nodes += 1;
        let label = node.arg(0);
        if node.kind.names_value() && !node.id.is_empty() {
            if seen.declared.contains(&node.id) {
                seen.found
                    .push(format!("two controls are both named {}", node.id));
            } else {
                seen.declared.push(node.id.clone());
            }
        }
        if let Some(Action::Set(id, _)) = &node.action
            && !seen.declared.contains(id)
        {
            seen.declared.push(id.clone());
        }
        for text in node.args.iter().chain(node.when.iter()) {
            sums_in(text, &mut seen.used, &mut seen.found);
        }
        match node.kind {
            Kind::Each => {
                for name in [node.arg(0), "i", "n"] {
                    if !seen.declared.iter().any(|d| d == name) {
                        seen.declared.push(name.to_string());
                    }
                }
                for field in 1..=8 {
                    seen.declared.push(format!("{}_{field}", node.arg(0)));
                }
                if node.children.is_empty() {
                    seen.found.push(format!(
                        "each {} has nothing indented under it to repeat",
                        node.arg(0)
                    ));
                }
                if holds_control(&node.children) {
                    seen.found.push(format!(
                        "each {} repeats a slider, input, toggle, choose or check, which would share one value",
                        node.arg(0)
                    ));
                }
            }
            Kind::Facts | Kind::Plan if node.lines.is_empty() => seen
                .found
                .push(format!("{:?} has no lines indented under it", node.kind)),
            Kind::File if node.arg(0).trim().is_empty() => seen
                .found
                .push("file needs the full path of the file after it".into()),
            Kind::Stat if node.arg(1).is_empty() => seen
                .found
                .push(format!("stat \"{label}\" has no value after its name")),
            Kind::Progress | Kind::Ring | Kind::Rating
                if !node.arg(1).contains('{') && number(node.arg(1)).is_none() =>
            {
                seen.found
                    .push(format!("\"{label}\" needs a number right after its name"));
            }
            Kind::Slider
                if node.arg(1).parse::<f32>().is_err() || node.arg(2).parse::<f32>().is_err() =>
            {
                seen.found.push(format!(
                    "slider \"{label}\" needs a minimum and a maximum number: slider id \"Label\" min max start"
                ));
            }
            Kind::Choose
                if node
                    .right
                    .as_ref()
                    .is_some_and(|right| !node.args.iter().skip(1).any(|option| same(option, right))) =>
            {
                seen.found
                    .push(format!("the right answer of \"{label}\" is not one of its options"));
            }
            Kind::Timer if crate::timers::span(node.arg(1)).is_none() => {
                seen.found
                    .push(format!("timer \"{label}\" needs a length such as 5m after its name"));
            }
            Kind::Countdown if moment(node.arg(1)).is_none() => {
                seen.found
                    .push(format!("countdown \"{label}\" needs a date such as 2027-01-31"));
            }
            Kind::Chart | Kind::Share | Kind::Line | Kind::Table if node.lines.is_empty() => {
                seen.found
                    .push(format!("\"{label}\" has no rows indented under it"));
            }
            Kind::Chart | Kind::Share
                if node
                    .lines
                    .iter()
                    .all(|line| line.split_once(':').and_then(|(_, v)| number(v)).is_none()) =>
            {
                seen.found
                    .push(format!("\"{label}\" needs rows written as Name: number"));
            }
            _ => {}
        }
        audit(&node.children, seen);
    }
}

pub fn moment(text: &str) -> Option<chrono::DateTime<chrono::Local>> {
    use chrono::{NaiveDate, NaiveDateTime, TimeZone};
    let text = text.trim().replace('T', " ");
    let at = NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S"))
        .ok()
        .or_else(|| NaiveDate::parse_from_str(&text, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0))?;
    chrono::Local.from_local_datetime(&at).earliest()
}

fn holds_control(nodes: &[Node]) -> bool {
    nodes
        .iter()
        .any(|node| node.kind.names_value() || holds_control(&node.children))
}

fn deepest(source: &str) -> usize {
    let indents: Vec<usize> = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .collect();
    let base = indents.iter().copied().min().unwrap_or(0);
    indents.iter().map(|at| (at - base) / 2).max().unwrap_or(0)
}

pub fn problems(body: &str) -> Vec<String> {
    let mut all = Vec::new();
    for source in sources(body) {
        let nodes = parse(&source);
        let mut seen = Audit::default();
        audit(&nodes, &mut seen);
        if seen.nodes >= MAX_NODES {
            seen.found.push(format!(
                "a ui block holds at most {MAX_NODES} elements and the rest were cut off"
            ));
        }
        if deepest(&source) >= MAX_DEPTH {
            seen.found.push(format!(
                "elements are nested more than {MAX_DEPTH} levels deep"
            ));
        }
        for name in &seen.used {
            if !seen.declared.contains(name) && !LIVE.contains(&name.as_str()) {
                seen.found.push(format!(
                    "{{{name}}} is used but no slider, input, toggle, choose or set creates it"
                ));
            }
        }
        for found in seen.found {
            if !all.contains(&found) {
                all.push(found);
            }
        }
    }
    all.truncate(MOST_PROBLEMS);
    all
}

fn digits(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut now = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (c == '.' && !now.is_empty()) || (c == ',' && !now.is_empty()) {
            now.push(c);
        } else {
            let cleaned = now.replace(',', "");
            let cleaned = cleaned.trim_end_matches('.');
            if !cleaned.is_empty() && !found.iter().any(|f| f == cleaned) {
                found.push(cleaned.to_string());
            }
            now.clear();
        }
    }
    found
}

fn figures(nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        let mut texts: Vec<&str> = Vec::new();
        match node.kind {
            Kind::Stat | Kind::Ring | Kind::Progress | Kind::Rating => {
                texts.push(node.arg(1));
                if node.kind == Kind::Stat {
                    texts.push(node.arg(2));
                }
            }
            Kind::Chart | Kind::Line | Kind::Share | Kind::Facts | Kind::Table => {
                texts.extend(node.lines.iter().map(String::as_str));
            }
            _ => {}
        }
        for text in texts.into_iter().filter(|t| !t.contains('{')) {
            let text = text.split_once(':').map_or(text, |(_, rest)| rest);
            out.extend(digits(text));
        }
        figures(&node.children, out);
    }
}

pub fn unsupported(answer: &str, evidence: &str) -> Option<String> {
    let known = digits(evidence);
    let mut shown = Vec::new();
    for source in sources(answer) {
        figures(&parse(&source), &mut shown);
    }
    let mut missing: Vec<String> = Vec::new();
    for figure in shown {
        let plain = figure.trim_start_matches('0');
        let small = figure.len() < 2;
        if !small && !known.iter().any(|k| k == &figure || k == plain) && !missing.contains(&figure)
        {
            missing.push(figure);
        }
    }
    missing.truncate(5);
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "Your ui block shows these numbers, which the user and the tool results never gave: {}. Answer again with the whole reply, using only numbers from them, and leave out anything you do not know.",
        missing.join(", ")
    ))
}

pub fn fault(answer: &str) -> Option<String> {
    let found = problems(answer);
    if found.is_empty() {
        return None;
    }
    let list: Vec<String> = found.iter().map(|text| format!("- {text}")).collect();
    Some(format!(
        "Your ui block has problems:\n{}\nAnswer again with the whole reply, with the ui block fixed.",
        list.join("\n")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIP: &str = "card \"Trip\"\n  slider days \"Days\" 1 10 3\n  stat \"Cost\" \"{days * 2500}\"\n  button \"Plan\" > Plan {days} days\n";

    #[test]
    fn a_reply_mixes_text_and_a_nested_interface() {
        let parts = split(&format!("Here.\n```ui\n{TRIP}```\nDone."));
        assert_eq!(parts.len(), 3);
        let Part::Surface(nodes) = &parts[1] else {
            panic!("no surface");
        };
        let card = &nodes[0];
        assert_eq!((card.kind, card.children.len()), (Kind::Card, 3));
        assert_eq!(card.children[0].id, "days");
        assert_eq!(
            card.children[2].action,
            Some(Action::Ask("Plan {days} days".into()))
        );
    }

    #[test]
    fn values_are_live_and_half_streamed_lines_wait() {
        let mut values = HashMap::new();
        defaults(&parse(TRIP), &mut values);
        assert_eq!(fill("{days * 2500}", &values), "7500");
        assert!(holds("days > 2 and days < 4", &values));
        assert_eq!(fill("{if(days > 5, 'long', 'short')}", &values), "short");
        assert_eq!(fill("{nothing}", &values), "{nothing}");
        for (sum, result) in [
            ("2 ^ 3 ^ 2", "512"),
            ("-2 ** 2", "-4"),
            ("round(100 * (1 + 5 / 100) ^ 2, 2)", "110.25"),
            ("pow(days, 2) + sqrt(16)", "13"),
        ] {
            assert_eq!(fill(&format!("{{{sum}}}"), &values), result, "{sum}");
        }
        assert_eq!(fill("$${days * 2}, ${days}", &values), "$6, $3");
        let Part::Surface(nodes) = &split("```ui\ncard \"A\"\n  but")[0] else {
            panic!("no surface");
        };
        assert!(nodes[0].children.is_empty());
    }

    #[test]
    fn charts_keep_every_series() {
        let nodes = parse("line \"Money\" \"In\" \"Out\"\n  Jan: 1,200 | 900\n  Feb: 1,400, 800");
        assert_eq!(nodes[0].args.len(), 3);
        assert_eq!(series("1,200 | 900"), ["1,200", "900"]);
        assert_eq!(series("1,400, 800"), ["1,400", "800"]);
        assert_eq!(series("12 %"), ["12 %"]);
    }

    #[test]
    fn maps_and_lone_links_open_in_the_chat() {
        let map = "https://www.google.com/maps/search/?api=1&query=Riyadh";
        let links = live_links(&format!(
            "Here it is:\n{map}\n\nSee [docs](https://a.com) too."
        ));
        assert_eq!(links.len(), 1);
        assert!(links[0].map && links[0].url == map);
        let links = live_links("[Guide](https://rust-lang.org/learn)\nSources: https://b.com");
        assert_eq!(links.len(), 1);
        assert_eq!((links[0].title.as_str(), links[0].map), ("Guide", false));
        assert!(live_links("```\nhttps://rust-lang.org\n```").is_empty());
    }

    #[test]
    fn repeat_expands_each_item_with_its_fields() {
        let nodes = parse("each p \"Ann | 90; Bo | 75\"\n  stat \"{p_1}\" \"{p_2}\"\n");
        assert_eq!((nodes[0].kind, nodes[0].children.len()), (Kind::Each, 1));
        let items = repeats(nodes[0].arg(1));
        assert_eq!(items, ["Ann | 90", "Bo | 75"]);
        let mut values = HashMap::new();
        repeat_values("p", &items[1], 1, items.len(), &mut values);
        assert_eq!(fill("{p_1} {p_2} {i}/{n}", &values), "Bo 75 2/2");
        assert!(problems("```ui\neach p in \"a; b\"\n  text \"{p} {i}\"\n```").is_empty());
        assert!(!problems("```ui\neach p \"a; b\"\n  input q \"Q\"\n```").is_empty());
    }

    #[test]
    fn facts_and_plans_hold_their_lines() {
        let nodes = parse("facts \"Trip\"\n  Where: Paris\n  When: May\nplan\n  Book\n  Pack\n");
        assert_eq!(nodes[0].lines.len(), 2);
        assert_eq!(nodes[1].lines, ["Book", "Pack"]);
    }

    #[test]
    fn ordinary_code_is_left_alone() {
        let parts = split("```\n```ui\n```\n1. a\n2. b");
        assert!(matches!(parts.as_slice(), [Part::Markdown(_)]));
    }
}
