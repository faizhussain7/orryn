use std::io::Read;
use std::net::Ipv4Addr;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use parking_lot::Mutex;

use crate::projects::Paper;

const READABLE: &str = "text/markdown,text/html;q=0.9,text/plain;q=0.8";
const MAX_PAGE_BYTES: u64 = 1_500_000;
const MAX_PAPER_BYTES: u64 = 30 << 20;
const MAX_PAPER_CHARS: usize = 1_500_000;
const PAPERS_KEPT: usize = 4;
const MAX_REDIRECTS: usize = 4;
const MAX_BLOCK_CHARS: usize = 600;
const SKIPPED: &[&str] = &[
    "script", "style", "noscript", "svg", "nav", "header", "footer", "aside", "form", "button",
    "select", "iframe", "template",
];
const BLOCKS: &[&str] = &[
    "p",
    "br",
    "li",
    "ul",
    "ol",
    "div",
    "section",
    "article",
    "tr",
    "table",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "pre",
    "dt",
    "dd",
];

pub fn urls_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|word| {
            word.trim_matches(|c: char| "()<>[]\"'".contains(c))
                .trim_end_matches(['.', ',', '!', '?', ';', ':'])
        })
        .filter(|word| word.starts_with("https://") || word.starts_with("http://"))
        .map(str::to_string)
        .collect()
}

pub fn is_near(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || first == 100 && (64..128).contains(&second)
}

pub fn is_public(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    if host.starts_with('[') {
        return false;
    }
    let host = host
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return !(is_near(ip) || ip.is_unspecified() || ip.is_broadcast());
    }
    host.contains('.')
        && !host.chars().all(|c| c.is_ascii_digit() || c == '.')
        && ![".local", ".localhost", ".internal", ".lan"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

fn follow(current: &str, next: &str) -> String {
    if next.starts_with("https://") || next.starts_with("http://") {
        return next.to_string();
    }
    if let Some(rest) = next.strip_prefix("//") {
        return format!("https://{rest}");
    }
    let origin_end = current
        .find("://")
        .and_then(|i| current[i + 3..].find('/').map(|j| i + 3 + j))
        .unwrap_or(current.len());
    format!(
        "{}/{}",
        &current[..origin_end],
        next.trim_start_matches('/')
    )
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    crate::net::builder(5, 8)
        .timeout(Duration::from_secs(9))
        .redirects(0)
        .user_agent("Mozilla/5.0 (Linux; Android 15) Orryn/0.5")
        .build()
});

static SLOW: LazyLock<ureq::Agent> = LazyLock::new(|| {
    crate::net::builder(6, 20)
        .timeout(Duration::from_secs(90))
        .redirects(0)
        .user_agent("Mozilla/5.0 (Linux; Android 15) Orryn/0.5")
        .build()
});

static PAPERS: Mutex<Vec<Paper>> = Mutex::new(Vec::new());

pub const PAGE: usize = if cfg!(any(target_os = "android", target_os = "ios")) { 700 } else { 1800 };
const LOST: &str = "The page could not be read";
const AT_ONCE: usize = 6;

pub enum Opened {
    Page(String),
    Paper(Paper),
}

fn get(agent: &ureq::Agent, url: &str, accept: &str) -> Option<ureq::Response> {
    let mut current = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        if !is_public(&current) {
            return None;
        }
        let response = agent
            .get(&current)
            .set("Accept", accept)
            .set("Accept-Language", &crate::web::languages())
            .call()
            .ok()?;
        if (300..400).contains(&response.status()) {
            current = follow(&current, response.header("Location")?);
            continue;
        }
        return Some(response);
    }
    None
}

fn bytes(response: ureq::Response, most: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    response.into_reader().take(most).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn words(response: ureq::Response) -> Option<Vec<String>> {
    let kind = response.content_type().to_ascii_lowercase();
    if !(kind.starts_with("text/") || kind.contains("xhtml") || kind.contains("json")) {
        return None;
    }
    Some(written(&kind, &String::from_utf8_lossy(&bytes(response, MAX_PAGE_BYTES)?)))
}

fn written(kind: &str, text: &str) -> Vec<String> {
    if kind.contains("html") || kind.contains("xml") {
        return blocks(text);
    }
    let bare = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).map_or(text, |(_, rest)| rest);
    bare.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

fn fetch(url: &str) -> Option<Vec<String>> {
    words(get(&AGENT, url, READABLE)?)
}

pub fn paper(url: &str) -> Result<Paper, String> {
    if let Some(known) = PAPERS.lock().iter().find(|(name, _)| name == url) {
        return Ok(known.clone());
    }
    let found = get(&SLOW, url, "application/pdf").and_then(|response| bytes(response, MAX_PAPER_BYTES + 1));
    let bytes = found.ok_or("The PDF could not be loaded")?;
    if bytes.len() as u64 > MAX_PAPER_BYTES {
        return Err("The PDF is too large to read".into());
    }
    let read = std::panic::catch_unwind(|| crate::documents::pdf_text(&bytes, MAX_PAPER_CHARS));
    let text = read.unwrap_or_else(|_| Err("The PDF is damaged and could not be read".into()))?;
    let text = text.trim();
    if text.is_empty() {
        return Err("The PDF has no text to read. It may be a scan or only pictures".into());
    }
    let paper: Paper = (url.to_string(), Arc::from(text));
    let mut kept = PAPERS.lock();
    kept.push(paper.clone());
    let extra = kept.len().saturating_sub(PAPERS_KEPT);
    kept.drain(..extra);
    Ok(paper)
}

pub type Links = Vec<Result<Opened, String>>;

pub fn open_all(urls: &[String], query: &str) -> Links {
    let share = match urls.len() {
        many if many > AT_ONCE => PAGE * AT_ONCE / many,
        few => PAGE * 3 / few.clamp(1, 3),
    };
    let together = |urls: &[String]| {
        std::thread::scope(|scope| {
            let all: Vec<_> = urls.iter().map(|url| scope.spawn(move || open(url, query, share))).collect();
            all.into_iter().map(|one| one.join().unwrap_or_else(|_| Err(LOST.into()))).collect::<Links>()
        })
    };
    urls.chunks(AT_ONCE).flat_map(together).collect()
}

fn open(url: &str, query: &str, budget: usize) -> Result<Opened, String> {
    if PAPERS.lock().iter().any(|(name, _)| name == url) {
        return paper(url).map(Opened::Paper);
    }
    let response = get(&AGENT, url, &format!("{READABLE},application/pdf;q=0.8")).ok_or(LOST)?;
    if response.content_type().eq_ignore_ascii_case("application/pdf") {
        return paper(url).map(Opened::Paper);
    }
    let found = words(response).map(|lines| best_passages(&lines, &crate::web::keywords(query), budget));
    found.filter(|text| !text.is_empty()).map(Opened::Page).ok_or_else(|| LOST.into())
}

pub fn plain(html: &str) -> String {
    blocks(html).join("\n")
}

pub fn lines(url: &str) -> Option<Vec<String>> {
    fetch(url)
}

fn blocks(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len() / 4);
    let mut at = 0;
    let past = |from: usize, mark: &str| {
        lower[from..]
            .find(mark)
            .map_or(lower.len(), |i| from + i + mark.len())
    };
    while let Some(open) = lower[at..].find('<').map(|i| at + i) {
        out.push_str(&html[at..open]);
        let tail = &lower[open + 1..];
        if tail.starts_with("!--") {
            at = past(open, "-->");
            continue;
        }
        let closing = tail.starts_with('/');
        let name: String = tail
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        if !closing && SKIPPED.contains(&name.as_str()) {
            let end = past(open, &format!("</{name}"));
            at = past(end.min(lower.len()), ">");
            continue;
        }
        if BLOCKS.contains(&name.as_str()) {
            out.push('\n');
        }
        at = past(open, ">");
    }
    out.push_str(&html[at..]);
    out.lines()
        .map(|line| {
            crate::web::decode_entities(line)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|line| !line.is_empty())
        .collect()
}

fn best_passages(blocks: &[String], terms: &[String], budget: usize) -> String {
    let mut ranked: Vec<(usize, usize)> = blocks
        .iter()
        .enumerate()
        .filter_map(|(index, block)| {
            let lower = block.to_lowercase();
            let hits = terms.iter().filter(|t| lower.contains(t.as_str())).count();
            let length = block.chars().count();
            (length >= 60 || (hits > 0 && length >= 12)).then_some((index, hits))
        })
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let mut chosen = Vec::new();
    let mut used = 0;
    for (index, _) in ranked {
        if used >= budget {
            break;
        }
        let text: String = blocks[index]
            .chars()
            .take(MAX_BLOCK_CHARS.min(budget - used))
            .collect();
        used += text.chars().count();
        chosen.push((index, text));
    }
    chosen.sort_by_key(|(index, _)| *index);
    chosen
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn read_page(url: &str, query: &str, budget: usize) -> Option<String> {
    let passages = best_passages(&fetch(url)?, &crate::web::keywords(query), budget);
    (!passages.is_empty()).then_some(passages)
}

pub fn read_pages(urls: &[&str], query: &str, budget: usize) -> Vec<Option<String>> {
    std::thread::scope(|scope| {
        urls.iter()
            .map(|url| scope.spawn(move || read_page(url, query, budget)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().ok().flatten())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_that_offers_markdown_is_read_as_it_is_written() {
        let text = "---\ntitle: Setup\n---\n# Setup\n\nRun `make <target>` once.\n";
        assert_eq!(written("text/markdown", text), ["# Setup", "Run `make <target>` once."]);
        assert_eq!(written("text/html", "<h1>Setup</h1><p>Run it &amp; wait.</p>"), ["Setup", "Run it & wait."]);
        assert!(READABLE.starts_with("text/markdown"));
    }

    #[test]
    fn private_addresses_are_refused() {
        for url in [
            "http://localhost/a",
            "http://127.0.0.1",
            "http://192.168.1.1/admin",
            "http://user@10.0.0.2/",
            "http://[::1]/",
            "http://2130706433/",
            "file:///etc/passwd",
        ] {
            assert!(!is_public(url), "{url}");
        }
        assert!(is_public("https://en.wikipedia.org/wiki/Rust"));
    }

    #[test]
    fn page_text_drops_chrome_and_prefers_matching_passages() {
        let html = "<nav>Menu Home</nav><script>var a='<p>x</p>';</script><p>The tower is 330 metres tall &amp; made of iron.</p><!-- no --><p>Tickets.</p>";
        let found = blocks(html);
        assert_eq!(
            found,
            ["The tower is 330 metres tall & made of iron.", "Tickets."]
        );
        assert_eq!(
            best_passages(&found, &["tall".into()], 200),
            "The tower is 330 metres tall & made of iron."
        );
        assert_eq!(
            urls_in("read https://a.example/x, please"),
            ["https://a.example/x"]
        );
    }
}
