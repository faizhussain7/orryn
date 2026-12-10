use chrono::Datelike;
use std::io::Read;
use std::sync::Arc;

use serde::Deserialize;

use crate::net::Failure;

const MAX_IMAGE_BYTES: u64 = 4 << 20;
const IMAGE_WORDS: &[&str] = &[
    "image", "images", "picture", "pictures", "photo", "photos", "pic", "pics",
];
const FILLER: &[&str] = &[
    "a", "an", "and", "are", "can", "could", "find", "for", "get", "give", "he", "her", "him",
    "his", "i", "is", "it", "look", "me", "need", "no", "of", "on", "please", "pls", "search",
    "see", "send", "she", "show", "some", "that", "the", "their", "them", "this", "up", "want",
    "was", "web", "who", "what", "with", "you", "yes",
];

#[derive(Debug, Clone)]
pub struct WebImage {
    pub title: String,
    pub page_url: String,
    pub bytes: Arc<[u8]>,
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

pub fn wants_image(prompt: &str) -> bool {
    let all: Vec<String> = words(prompt).collect();
    all.iter().any(|w| IMAGE_WORDS.contains(&w.as_str()))
        && !all.iter().any(|w| w == "my" || w == "gallery")
}

pub fn image_subject(prompt: &str) -> Option<String> {
    let kept: Vec<String> = words(prompt)
        .filter(|w| !IMAGE_WORDS.contains(&w.as_str()) && !FILLER.contains(&w.as_str()))
        .collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

pub fn find_image(subject: &str) -> Option<WebImage> {
    let agent = agent();
    let url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrsearch={}&gsrlimit=3&prop=pageimages|info&inprop=url&piprop=thumbnail&pithumbsize=640",
        url_encode(subject)
    );
    let body = agent.get(&url).call().ok()?.into_string().ok()?;
    let json: serde_json::Value = serde_json::from_str(&body).ok()?;
    let mut pages: Vec<&serde_json::Value> = json["query"]["pages"].as_array()?.iter().collect();
    pages.sort_by_key(|p| p["index"].as_u64().unwrap_or(u64::MAX));
    let page = pages
        .into_iter()
        .find(|p| p["thumbnail"]["source"].is_string())?;
    let source = page["thumbnail"]["source"].as_str()?;
    if !source.starts_with("https://upload.wikimedia.org/") {
        return None;
    }
    let mut bytes = Vec::new();
    agent
        .get(source)
        .call()
        .ok()?
        .into_reader()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    Some(WebImage {
        title: page["title"].as_str().unwrap_or(subject).to_string(),
        page_url: page["fullurl"].as_str().unwrap_or_default().to_string(),
        bytes: bytes.into(),
    })
}

fn agent() -> ureq::Agent {
    crate::net::builder(6, 10).build()
}

#[derive(Debug, Clone)]
pub struct WebResult {
    pub title: String,
    pub domain: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Deserialize)]
struct DdgInstant {
    #[serde(rename = "Heading", default)]
    heading: String,
    #[serde(rename = "AbstractText", default)]
    abstract_text: String,
    #[serde(rename = "AbstractURL", default)]
    abstract_url: String,
    #[serde(rename = "RelatedTopics", default)]
    related_topics: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct WikiSummary {
    #[serde(default)]
    title: String,
    #[serde(default)]
    extract: String,
    #[serde(default)]
    content_urls: Option<WikiUrls>,
}

#[derive(Deserialize)]
struct WikiUrls {
    #[serde(default)]
    desktop: Option<WikiPage>,
}

#[derive(Deserialize)]
struct WikiPage {
    #[serde(default)]
    page: String,
}

fn mentions(words: &[&str], cue: &str) -> bool {
    let cue: Vec<&str> = cue.split(' ').collect();
    words.windows(cue.len()).any(|window| {
        window
            .iter()
            .zip(&cue)
            .all(|(w, c)| w == c || w.strip_suffix('s') == Some(*c))
    })
}

pub fn should_auto_search(prompt: &str) -> bool {
    let p = prompt.trim().to_ascii_lowercase();
    if p.starts_with("/web ") {
        return true;
    }
    if p.starts_with('/') {
        return false;
    }
    let words: Vec<&str> = p
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    const LOCAL: &[&str] = &[
        "my",
        "permission",
        "contact",
        "calendar",
        "schedule",
        "sms",
        "message",
        "otp",
        "photo",
        "gallery",
        "bluetooth",
        "sensor",
        "location",
        "gps",
        "battery",
        "storage",
        "phone",
        "sim",
        "carrier",
        "camera",
        "mic",
        "microphone",
        "clipboard",
        "remind",
        "reminder",
        "remember",
        "vault",
        "tool",
    ];
    if LOCAL.iter().any(|c| mentions(&words, c)) {
        return false;
    }
    if p.starts_with("search ") || p.starts_with("look up ") {
        return true;
    }
    const WEB: &[&str] = &[
        "latest",
        "news",
        "today",
        "price",
        "weather",
        "score",
        "who won",
        "release date",
        "version",
        "stock",
        "bitcoin",
        "exchange rate",
        "search the web",
        "search web",
        "on the internet",
        "online",
        "web search",
    ];
    let year = chrono::Local::now().year();
    let dated = [year - 1, year, year + 1]
        .iter()
        .any(|y| words.contains(&y.to_string().as_str()));
    if dated || WEB.iter().any(|c| mentions(&words, c)) {
        return true;
    }
    const MAKE: &[&str] = &[
        "write",
        "rewrite",
        "draft",
        "translate",
        "summarise",
        "summarize",
        "fix",
        "code",
        "poem",
        "story",
        "email",
        "brainstorm",
        "calculate",
        "solve",
    ];
    if MAKE.iter().any(|c| mentions(&words, c)) {
        return false;
    }
    const ASK: &[&str] = &[
        "who", "what", "when", "where", "why", "how", "which", "is", "are", "does", "did", "can",
        "tell", "explain", "compare", "find",
    ];
    words.len() >= 3 && (p.ends_with('?') || words.first().is_some_and(|w| ASK.contains(w)))
}

pub fn normalize_query(prompt: &str) -> String {
    let trimmed = prompt.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in [
        "/web ",
        "search the web for ",
        "search web for ",
        "search for ",
        "search ",
        "look up ",
    ] {
        if lower.starts_with(prefix) {
            return trimmed[prefix.len()..].trim().to_string();
        }
    }
    trimmed.chars().take(140).collect()
}

pub fn search_web(query: &str, max_results: usize) -> Result<Vec<WebResult>, Failure> {
    let clean = normalize_query(query);
    if clean.is_empty() {
        return Ok(Vec::new());
    }

    let agent = crate::net::builder(6, 10)
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Linux; Android 15) Orryn/0.5")
        .build();

    let mut problem = None;
    let mut out = match search_ddg_html(&agent, &clean, max_results) {
        Ok(found) => found,
        Err(Failure::Offline) => return Err(Failure::Offline),
        Err(failure) => {
            problem = Some(failure);
            Vec::new()
        }
    };
    if out.len() < 2 {
        for item in search_ddg_instant(&agent, &clean) {
            if !out.iter().any(|r| r.url == item.url) {
                out.push(item);
            }
            if out.len() >= max_results {
                break;
            }
        }
    }
    if out.is_empty()
        && let Some(wiki) = search_wikipedia(&agent, &clean)
    {
        out.push(wiki);
    }
    out.truncate(max_results);
    match problem {
        Some(failure) if out.is_empty() => Err(failure),
        _ => Ok(out),
    }
}

pub fn format_web_context(results: &[WebResult]) -> String {
    if results.is_empty() {
        return String::new();
    }
    let mut out = String::from("Live web search results:\n");
    for (idx, r) in results.iter().enumerate() {
        out.push_str(&format!(
            "[{}] {} ({})\n{}\nURL: {}\n\n",
            idx + 1,
            r.title,
            r.domain,
            r.snippet,
            r.url
        ));
    }
    out.push_str(
        "Use these fresh web results when answering. Cite sources briefly by title or domain.",
    );
    out
}

fn search_ddg_html(
    agent: &ureq::Agent,
    query: &str,
    max_results: usize,
) -> Result<Vec<WebResult>, Failure> {
    let encoded = url_encode(query);
    let url = format!("https://html.duckduckgo.com/html/?q={encoded}");
    let resp = agent.get(&url).call().map_err(Failure::from)?;
    let html = resp.into_string().map_err(|_| Failure::Timeout)?;

    let mut out = Vec::new();
    let mut cursor = 0usize;
    let marker = "class=\"result__a\"";
    while out.len() < max_results {
        let Some(pos) = html[cursor..].find(marker) else {
            break;
        };
        let abs = cursor + pos;
        let tag_start = html[..abs].rfind('<').unwrap_or(abs);
        let Some(tag_end_rel) = html[tag_start..].find('>') else {
            break;
        };
        let open_tag = &html[tag_start..tag_start + tag_end_rel + 1];
        let href = extract_attr(open_tag, "href").unwrap_or_default();
        let resolved = unwrap_ddg_url(&href);

        let body_start = tag_start + tag_end_rel + 1;
        let Some(close_rel) = html[body_start..].find("</a>") else {
            break;
        };
        let title = clean_html(&html[body_start..body_start + close_rel]);

        let search_window_end = (body_start + close_rel + 1800).min(html.len());
        let window = &html[body_start + close_rel..search_window_end];
        let snippet = extract_class_inner(window, "result__snippet").unwrap_or_default();

        if !title.is_empty() && !resolved.is_empty() && !resolved.contains("duckduckgo.com/y.js") {
            let domain = extract_domain(&resolved);
            out.push(WebResult {
                title,
                domain,
                url: resolved,
                snippet: truncate_chars(&snippet, 220),
            });
        }
        cursor = body_start + close_rel + 4;
    }
    Ok(out)
}

fn search_ddg_instant(agent: &ureq::Agent, query: &str) -> Vec<WebResult> {
    let encoded = url_encode(query);
    let url =
        format!("https://api.duckduckgo.com/?q={encoded}&format=json&no_html=1&skip_disambig=1");
    let Ok(resp) = agent.get(&url).call() else {
        return Vec::new();
    };
    let Ok(body) = resp.into_string() else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<DdgInstant>(&body) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    if !parsed.abstract_text.is_empty() && !parsed.abstract_url.is_empty() {
        out.push(WebResult {
            title: if parsed.heading.is_empty() {
                query.to_string()
            } else {
                parsed.heading
            },
            domain: extract_domain(&parsed.abstract_url),
            url: parsed.abstract_url,
            snippet: truncate_chars(&parsed.abstract_text, 220),
        });
    }
    for topic in parsed.related_topics.into_iter().take(4) {
        let text = topic.get("Text").and_then(|v| v.as_str()).unwrap_or("");
        let first_url = topic.get("FirstURL").and_then(|v| v.as_str()).unwrap_or("");
        if !text.is_empty() && !first_url.is_empty() {
            let title = text.split(" - ").next().unwrap_or(text);
            out.push(WebResult {
                title: truncate_chars(title, 80),
                domain: extract_domain(first_url),
                url: first_url.to_string(),
                snippet: truncate_chars(text, 200),
            });
        }
    }
    out
}

fn search_wikipedia(agent: &ureq::Agent, query: &str) -> Option<WebResult> {
    let slug = url_encode(&query.replace(' ', "_"));
    let url = format!("https://en.wikipedia.org/api/rest_v1/page/summary/{slug}");
    let resp = agent.get(&url).call().ok()?;
    let body = resp.into_string().ok()?;
    let wiki: WikiSummary = serde_json::from_str(&body).ok()?;
    if wiki.extract.trim().is_empty() {
        return None;
    }
    let page_url = wiki
        .content_urls
        .and_then(|u| u.desktop)
        .map(|d| d.page)
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| format!("https://en.wikipedia.org/wiki/{slug}"));
    Some(WebResult {
        title: if wiki.title.is_empty() {
            query.to_string()
        } else {
            wiki.title
        },
        domain: "en.wikipedia.org".into(),
        url: page_url,
        snippet: truncate_chars(&wiki.extract, 220),
    })
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(decode_entities(&tag[start..start + end]))
}

fn extract_class_inner(html: &str, class_name: &str) -> Option<String> {
    let pos = html.find(class_name)?;
    let open_end = html[pos..].find('>')? + pos + 1;
    let close_a = html[open_end..].find("</a>");
    let close_div = html[open_end..].find("</div>");
    let close_span = html[open_end..].find("</span>");
    let end = [close_a, close_div, close_span]
        .into_iter()
        .flatten()
        .min()?;
    Some(clean_html(&html[open_end..open_end + end]))
}

fn unwrap_ddg_url(href: &str) -> String {
    let trimmed = href.trim();
    if let Some(pos) = trimmed.find("uddg=") {
        let rest = &trimmed[pos + 5..];
        let encoded = rest.split('&').next().unwrap_or(rest);
        return url_decode(encoded);
    }
    if trimmed.starts_with("//") {
        return format!("https:{trimmed}");
    }
    trimmed.to_string()
}

fn extract_domain(url: &str) -> String {
    let stripped = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.");
    stripped.split('/').next().unwrap_or(stripped).to_string()
}

fn clean_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    let decoded = decode_entities(&out);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn url_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(v) = u8::from_str_radix(hex, 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut cut: String = s.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::{image_subject, should_auto_search, wants_image};

    #[test]
    fn picture_requests_name_their_subject() {
        let prompt = "WHO IS CRISTIANO RONALDO GIVE ME IMAGE OF HIM";
        assert!(wants_image(prompt));
        assert_eq!(image_subject(prompt).as_deref(), Some("cristiano ronaldo"));
        assert_eq!(image_subject("NO IMAGE I WANT IMAGE"), None);
        assert!(!wants_image("show my photos"));
        assert!(!wants_image("explain borrow checking"));
    }

    #[test]
    fn cues_match_whole_words_only() {
        assert!(should_auto_search("latest economic news"));
        assert!(should_auto_search("price of a similar laptop"));
        assert!(should_auto_search("exchange rates today"));
        assert!(!should_auto_search("show my latest messages"));
        assert!(!should_auto_search("set a reminder about the news"));
        assert!(should_auto_search("explain inversion of control"));
        assert!(!should_auto_search("write a poem about rain"));
        assert!(!should_auto_search("again check"));
    }
}
