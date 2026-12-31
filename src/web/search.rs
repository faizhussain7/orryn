use std::sync::LazyLock;
use std::time::Duration;

use super::{WebResult, clean_html, decode_entities, json, keywords, normalize_query, truncate_chars, url_decode, url_encode, words};
use crate::net::Failure;

const CHECKING: u16 = 202;
const USUAL: &str = "en";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Since {
    #[default]
    Any,
    Day,
    Week,
    Month,
    Year,
}

impl Since {
    pub const NAMES: [&str; 4] = ["day", "week", "month", "year"];
    const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Year];

    pub fn named(name: &str) -> Self {
        let first = |known: &str| known.chars().next();
        let name = name.trim().to_lowercase();
        let at = Self::NAMES.iter().position(|known| name == *known || name.chars().eq(first(known)));
        at.map_or(Self::Any, |at| Self::ALL[at])
    }

    pub fn letter(self) -> Option<char> {
        let at = Self::ALL.iter().position(|one| *one == self)?;
        Self::NAMES[at].chars().next()
    }

    fn recent(self) -> bool {
        matches!(self, Self::Day | Self::Week)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub words: String,
    pub since: Since,
}

impl Search {
    pub fn new(words: &str) -> Self {
        Self { words: words.trim().to_string(), since: Since::Any }
    }

    pub fn plain(&self) -> String {
        let kept = self.words.split_whitespace().filter(|word| !limits_site(word));
        kept.collect::<Vec<_>>().join(" ")
    }
}

fn limits_site(word: &str) -> bool {
    word.trim_start_matches('-').to_ascii_lowercase().starts_with("site:")
}

pub struct Found {
    pub results: Vec<WebResult>,
    pub second: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct Place {
    language: String,
    country: String,
    together: bool,
}

fn split(tag: &str) -> (String, String) {
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default().to_lowercase();
    let country = parts.find(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()));
    (language, country.unwrap_or_default().to_uppercase())
}

impl Place {
    fn of(query: &str, tags: &[String]) -> Self {
        let known: Vec<(String, String)> = tags.iter().map(|tag| split(tag)).filter(|(language, _)| !language.is_empty()).collect();
        let usual = known.first().map_or(USUAL, |(language, _)| language.as_str());
        let language = crate::voice::language(query, usual);
        let own = known.iter().find(|(one, country)| *one == language && !country.is_empty());
        let any = known.iter().find(|(_, country)| !country.is_empty());
        Self {
            country: own.or(any).map(|(_, country)| country.clone()).unwrap_or_default(),
            together: own.is_some(),
            language,
        }
    }

    fn region(&self) -> Option<String> {
        let country = match (self.language.as_str(), self.country.as_str()) {
            ("ar", _) if self.together => "xa",
            (_, "GB") => "uk",
            (_, country) => country,
        };
        let language = match (self.language.as_str(), self.country.as_str()) {
            ("ja", _) => "jp",
            ("ko", _) => "kr",
            ("zh", "TW" | "HK") => "tzh",
            ("nb" | "nn", _) => "no",
            (language, _) => language,
        };
        self.together.then(|| format!("{}-{language}", country.to_lowercase()))
    }

    fn edition(&self) -> String {
        let (language, country) = if self.country.is_empty() { (USUAL, "US") } else { (self.language.as_str(), self.country.as_str()) };
        format!("hl={language}&gl={country}&ceid={country}:{language}")
    }
}

pub fn languages() -> String {
    let mut wanted: Vec<String> = Vec::new();
    for tag in crate::platform::voice::preferred().iter().take(3) {
        let tag = tag.replace('_', "-");
        let short = split(&tag).0;
        for one in [tag, short] {
            if !one.is_empty() && !wanted.contains(&one) {
                wanted.push(one);
            }
        }
    }
    if !wanted.iter().any(|one| one == USUAL) {
        wanted.push(USUAL.into());
    }
    let weighed = wanted.iter().enumerate().map(|(at, one)| match at {
        0 => one.clone(),
        at => format!("{one};q=0.{}", 10 - at.min(9)),
    });
    weighed.collect::<Vec<_>>().join(",")
}

static SEARCH: LazyLock<ureq::Agent> = LazyLock::new(|| {
    crate::net::builder(6, 10)
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Linux; Android 15) Orryn/0.5")
        .build()
});

pub fn search_web(search: &Search, max: usize, more: bool) -> Result<Found, Failure> {
    let clean = normalize_query(&search.words);
    if clean.is_empty() {
        return Ok(Found { results: Vec::new(), second: false });
    }
    let place = Place::of(&search.plain(), &crate::platform::voice::preferred());
    let agent = &*SEARCH;
    let fresh = is_news(&clean) || search.since.recent();
    let (first, news) = std::thread::scope(|scope| {
        let news = fresh.then(|| scope.spawn(|| news(agent, &clean, search.since, &place, max)));
        let first = duckduckgo(agent, &clean, search.since, &place, max);
        (first, news.and_then(|news| news.join().ok()).unwrap_or_default())
    });
    let (mut results, problem) = match first {
        Ok(found) => (found, None),
        Err(Failure::Offline) => return Err(Failure::Offline),
        Err(failure) => (Vec::new(), Some(failure)),
    };
    let mut second = false;
    if results.is_empty() && more && search.since == Since::Any {
        results = marginalia(agent, &clean, max);
        second = !results.is_empty();
    }
    if !news.is_empty() {
        results.truncate(2);
        results.splice(0..0, news);
    }
    if results.len() < 2 && !clean.split_whitespace().any(limits_site) {
        let mut found = wikipedia(agent, &place.language, &clean, max);
        if found.is_empty() && place.language != USUAL {
            found = wikipedia(agent, USUAL, &clean, max);
        }
        found.retain(|one| results.iter().all(|known| known.url != one.url));
        results.extend(found);
    }
    results.truncate(max);
    match problem {
        Some(failure) if results.is_empty() => Err(failure),
        _ => Ok(Found { results, second }),
    }
}

fn is_news(query: &str) -> bool {
    let has = |cues: &[&str]| words(query).any(|w| cues.contains(&w.as_str()));
    has(&["news", "headlines", "headline", "breaking", "latest"])
        && !has(&["blog", "docs", "documentation", "release", "version"])
}

fn tag_text(block: &str, tag: &str) -> Option<String> {
    let start = block.find(&format!("<{tag}"))?;
    let open = start + block[start..].find('>')? + 1;
    let close = open + block[open..].find(&format!("</{tag}>"))?;
    Some(clean_html(&decode_entities(&block[open..close])))
}

fn parse_news(xml: &str, max: usize) -> Vec<WebResult> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let headline = tag_text(item, "title")?;
            let source = tag_text(item, "source").unwrap_or_else(|| "News".into());
            let date = tag_text(item, "pubDate")
                .map(|d| d.split_whitespace().take(4).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            let title = headline
                .strip_suffix(&format!(" - {source}"))
                .unwrap_or(&headline)
                .to_string();
            Some(WebResult {
                snippet: format!("Published {date} by {source}: {title}"),
                title,
                domain: source,
                url: tag_text(item, "link")?,
            })
        })
        .take(max)
        .collect()
}

fn news(agent: &ureq::Agent, query: &str, since: Since, place: &Place, max: usize) -> Vec<WebResult> {
    let region = place.edition();
    let mut topic: Vec<String> = keywords(query)
        .into_iter()
        .filter(|w| {
            ![
                "news",
                "headlines",
                "headline",
                "breaking",
                "latest",
                "today",
            ]
            .contains(&w.as_str())
        })
        .collect();
    let when = since.letter().map(|letter| match letter {
        'w' => "when:7d".to_string(),
        letter => format!("when:1{letter}"),
    });
    topic.extend(when);
    let url = if topic.is_empty() {
        format!("https://news.google.com/rss?{region}")
    } else {
        format!(
            "https://news.google.com/rss/search?q={}&{region}",
            url_encode(&topic.join(" "))
        )
    };
    agent
        .get(&url)
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .map(|xml| parse_news(&xml, max))
        .unwrap_or_default()
}

fn duckduckgo(
    agent: &ureq::Agent,
    query: &str,
    since: Since,
    place: &Place,
    max_results: usize,
) -> Result<Vec<WebResult>, Failure> {
    let region = place.region().map(|region| format!("&kl={region}")).unwrap_or_default();
    let date = since.letter().map(|letter| format!("&df={letter}")).unwrap_or_default();
    let url = format!("https://html.duckduckgo.com/html/?q={}{region}{date}", url_encode(query));
    let resp = agent.get(&url).set("Accept-Language", &languages()).call().map_err(Failure::from)?;
    if resp.status() == CHECKING {
        return Err(Failure::Busy);
    }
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

fn marginalia(agent: &ureq::Agent, query: &str, max: usize) -> Vec<WebResult> {
    let url = format!(
        "https://api.marginalia.nu/public/search/{}?count={max}",
        url_encode(query).replace('+', "%20")
    );
    let Some(body) = json(agent, &url) else {
        return Vec::new();
    };
    body["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let url = item["url"].as_str()?.to_string();
            Some(WebResult {
                title: clean_html(item["title"].as_str()?),
                domain: extract_domain(&url),
                snippet: truncate_chars(&clean_html(item["description"].as_str().unwrap_or_default()), 220),
                url,
            })
        })
        .take(max)
        .collect()
}

fn wikipedia(agent: &ureq::Agent, language: &str, query: &str, max: usize) -> Vec<WebResult> {
    let url = format!(
        "https://{language}.wikipedia.org/w/api.php?action=query&list=search&format=json&srlimit={max}&srsearch={}",
        url_encode(query)
    );
    let Some(body) = json(agent, &url) else {
        return Vec::new();
    };
    body["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let title = item["title"].as_str()?;
            Some(WebResult {
                title: title.to_string(),
                domain: format!("{language}.wikipedia.org"),
                url: format!(
                    "https://{language}.wikipedia.org/wiki/{}",
                    url_encode(&title.replace(' ', "_")).replace('+', "_")
                ),
                snippet: clean_html(item["snippet"].as_str().unwrap_or_default()),
            })
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::{Place, Search, Since, decode_entities, parse_news};

    fn place(query: &str, tags: &[&str]) -> Place {
        Place::of(query, &tags.iter().map(|tag| tag.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn news_items_and_entities_are_read() {
        let xml = "<rss><item><title>Rain &amp; wind - Daily</title><link>https://n.example/a</link><pubDate>Wed, 09 Dec 2026 10:18:43 GMT</pubDate><source url=\"x\">Daily</source></item></rss>";
        let items = parse_news(xml, 3);
        assert_eq!(items[0].title, "Rain & wind");
        assert_eq!(items[0].domain, "Daily");
        assert_eq!(decode_entities("a &#39;b&#x27; & c"), "a 'b' & c");
    }

    #[test]
    fn a_search_uses_the_language_it_is_written_in() {
        let german = place("Wetter morgen in Berlin und Umgebung", &["de-DE", "en-US"]);
        assert_eq!(german.region().as_deref(), Some("de-de"));
        assert_eq!(german.edition(), "hl=de&gl=DE&ceid=DE:de");
        let hindi = place("आज का मौसम कैसा रहेगा", &["en-IN"]);
        assert_eq!((hindi.language.as_str(), hindi.country.as_str(), hindi.region()), ("hi", "IN", None));
        assert_eq!(place("tower", &["zh-Hant-TW"]).region().as_deref(), Some("tw-tzh"));
        assert_eq!(place("tower", &["en-GB"]).region().as_deref(), Some("uk-en"));
        assert_eq!(place("tower", &[]).edition(), "hl=en&gl=US&ceid=US:en");
    }

    #[test]
    fn a_search_can_be_kept_to_a_time_and_a_site() {
        for (said, meant) in [("day", Since::Day), ("Week", Since::Week), ("m", Since::Month), ("year", Since::Year), ("", Since::Any), ("ever", Since::Any)] {
            assert_eq!(Since::named(said), meant, "{said}");
        }
        assert_eq!(Since::Week.letter(), Some('w'));
        let search = Search { words: "tokio site:docs.rs -site:x.com select".into(), since: Since::Any };
        assert_eq!(search.plain(), "tokio select");
    }
}
