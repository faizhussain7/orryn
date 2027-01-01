use serde::Deserialize;
use serde_json::json;

use super::asked::{self, Asked};
use super::{PHONE, ask, host, host_of, limits, marks, paper};
use crate::screen::{Item, Screen};

const MOST: usize = 6;
const DEEP: usize = 3;
const FRAME: &str = "frame";

#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    #[serde(skip)]
    pub id: u64,
    pub path: Vec<usize>,
    pub url: String,
}

#[derive(Deserialize)]
struct Page {
    #[serde(flatten)]
    screen: Screen,
    #[serde(default)]
    doc: String,
    #[serde(default)]
    asked: Vec<Asked>,
    #[serde(default)]
    gone: Vec<usize>,
    #[serde(default)]
    paper: bool,
}

pub struct Found {
    pub item: Item,
    pub part: u64,
    pub doc: String,
}

#[derive(Deserialize)]
struct Told {
    items: Vec<Item>,
    doc: String,
}

#[derive(Default)]
struct Gathered {
    found: Vec<Found>,
    gone: Vec<(String, usize)>,
    used: usize,
    said: Vec<String>,
    failed: Vec<String>,
}

pub fn all() -> Vec<Part> {
    host::ask_parts(&json!({ "op": "where" }))
        .into_iter()
        .filter_map(|(id, reply)| {
            let part: Part = serde_json::from_value(super::parsed(&reply).ok()?).ok()?;
            (!part.path.is_empty()).then_some(Part { id, ..part })
        })
        .collect()
}

pub fn place(outer: [i32; 4], inner: [i32; 4]) -> [i32; 4] {
    let across = |part: i32| part * outer[2] / 1000;
    let down = |part: i32| part * outer[3] / 1000;
    [outer[0] + across(inner[0]), outer[1] + down(inner[1]), across(inner[2]), down(inner[3])]
}

fn inner_page(part: u64) -> Result<Page, String> {
    let mut request = limits("look", "");
    request["most"] = json!(if PHONE { 14 } else { 30 });
    request["chars"] = json!(super::letters() * 3 / 10);
    serde_json::from_value(ask(part, &request)?).map_err(|e| e.to_string())
}

fn line(label: String) -> Item {
    Item { kind: "text".into(), label, ..Item::default() }
}

fn named(frame: &Item, site: &str) -> String {
    let from = if site.is_empty() { String::new() } else { format!(" from {site}") };
    let title = if frame.label.is_empty() { String::new() } else { format!(" “{}”", frame.label) };
    format!("[A part{title}{from} inside this page:]")
}

struct Around<'a> {
    site: &'a str,
    place: Option<[i32; 4]>,
    section: &'a str,
}

impl Gathered {
    fn add(&mut self, page: Page, part: u64, path: &[usize], around: &Around, parts: &[Part]) {
        let Around { site, place: around, section } = *around;
        let doc = page.doc;
        self.said.extend(page.screen.said);
        self.failed.extend(page.screen.failed);
        asked::heard(part, page.asked);
        self.gone.extend(page.gone.into_iter().map(|id| (doc.clone(), id)));
        let mut inner = self.inside(&page.screen.items, path, parts);
        for mut item in page.screen.items {
            item.place = match (around, item.place) {
                (Some(outer), Some(place)) => Some(self::place(outer, place)),
                (Some(_), None) => None,
                (None, place) => place,
            };
            if part > 0 {
                item.section = section.to_string();
                item.entry = 0;
            }
            if item.kind != FRAME {
                item.site = site.to_string();
                self.found.push(Found { item, part, doc: doc.clone() });
                continue;
            }
            let Some((one, page)) = inner.iter().position(|(tag, ..)| *tag == item.tag).map(|at| {
                let (_, one, page) = inner.remove(at);
                (one, page)
            }) else {
                continue;
            };
            let from = host_of(&one.url);
            let from = if one.url.starts_with("http") && from != site { from } else { site.to_string() };
            let edge = |label: String| Found { item: Item { section: item.section.clone(), ..line(label) }, part, doc: doc.clone() };
            self.found.push(edge(named(&item, &from)));
            self.add(page, one.id, &one.path, &Around { site: &from, place: item.place, section: &item.section }, parts);
            self.found.push(edge("[That part ends here.]".into()));
        }
    }

    fn inside(&mut self, items: &[Item], path: &[usize], parts: &[Part]) -> Vec<(String, Part, Page)> {
        if path.len() >= DEEP {
            return Vec::new();
        }
        let wanted: Vec<(String, Part)> = items
            .iter()
            .filter(|item| item.kind == FRAME)
            .filter_map(|item| {
                let at = item.tag.parse().ok()?;
                let one = parts.iter().find(|one| one.path.split_last() == Some((&at, path)))?;
                Some((item.tag.clone(), one.clone()))
            })
            .take(MOST.saturating_sub(self.used))
            .collect();
        self.used += wanted.len();
        std::thread::scope(|scope| {
            let asked: Vec<_> = wanted
                .into_iter()
                .map(|(tag, one)| (tag, scope.spawn(move || inner_page(one.id).map(|page| (one, page)))))
                .collect();
            asked
                .into_iter()
                .filter_map(|(tag, handle)| {
                    let (one, page) = handle.join().ok()?.ok()?;
                    (!page.screen.items.is_empty()).then_some((tag, one, page))
                })
                .collect()
        })
    }
}

pub fn told(part: u64, request: &serde_json::Value) -> Result<Vec<Item>, String> {
    let told: Told = serde_json::from_value(ask(part, request)?).map_err(|e| e.to_string())?;
    let mut found: Vec<Found> = told.items.into_iter().map(|item| Found { item, part, doc: told.doc.clone() }).collect();
    marks::add(&mut found);
    Ok(found.into_iter().map(|one| one.item).collect())
}

pub fn read(op: &str, find: &str) -> Result<Screen, String> {
    read_with(limits(op, find), find)
}

pub fn read_section(key: &str, words: &str, from: usize) -> Result<Screen, String> {
    let mut request = limits("look", words);
    request["section"] = json!(key);
    request["from"] = json!(from.max(1));
    read_with(request, words)
}

fn read_with(request: serde_json::Value, find: &str) -> Result<Screen, String> {
    let mut page: Page = serde_json::from_value(ask(0, &request)?).map_err(|e| e.to_string())?;
    if page.paper {
        return paper::read(&page.screen.url, find);
    }
    let mut screen = page.screen.clone();
    let parts = if page.screen.items.iter().any(|item| item.kind == FRAME) { all() } else { Vec::new() };
    let mut gathered = Gathered::default();
    let doc = std::mem::take(&mut page.doc);
    page.doc.clone_from(&doc);
    gathered.add(page, 0, &[], &Around { site: "", place: None, section: "" }, &parts);
    marks::number(&doc, &mut gathered.found, &gathered.gone);
    screen.said = gathered.said;
    screen.failed = gathered.failed;
    screen.items = gathered.found.into_iter().map(|one| one.item).collect();
    Ok(screen)
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_place_inside_a_part_is_turned_into_a_place_on_the_page() {
        assert_eq!(place([100, 200, 500, 400], [0, 0, 1000, 1000]), [100, 200, 500, 400]);
        assert_eq!(place([100, 200, 500, 400], [500, 250, 100, 100]), [350, 300, 50, 40]);
    }
}
