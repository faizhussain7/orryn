use std::collections::HashSet;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::json;

use super::{Busy, PHONE, Request, SETTLE, letters, look, script, settle};
use crate::screen::Screen;

const PATIENCE: Duration = Duration::from_secs(if PHONE { 60 } else { 90 });
const GROWS: usize = 9;
const AGAIN: Duration = Duration::from_millis(200);

#[derive(Deserialize)]
struct Row {
    text: String,
    link: String,
}

#[derive(Deserialize)]
struct Seen {
    name: String,
    rows: Vec<Row>,
    url: String,
}

struct Whole {
    wanted: String,
    name: String,
    rows: Vec<String>,
    pages: usize,
    over: bool,
}

static LAST: Mutex<Option<Whole>> = Mutex::new(None);

fn entries(section: &str, name: &str) -> Result<Seen, String> {
    let seen = script(&json!({ "op": "entries", "section": section, "name": name }))?;
    serde_json::from_value(seen).map_err(|e| e.to_string())
}

#[derive(Default)]
struct Pile {
    rows: Vec<String>,
    known: HashSet<String>,
}

impl Pile {
    fn add(&mut self, rows: Vec<Row>) -> usize {
        let before = self.rows.len();
        for row in rows {
            if !row.text.is_empty() && self.known.insert(format!("{}\n{}", row.text, row.link)) {
                self.rows.push(row.text);
            }
        }
        self.rows.len() - before
    }

    fn grow(&mut self, name: &str) -> usize {
        for _ in 0..GROWS {
            std::thread::sleep(AGAIN);
            let more = entries("", name).map_or(0, |seen| self.add(seen.rows));
            if more > 0 {
                return more;
            }
        }
        0
    }
}

fn gather(section: &str, wanted: &str, request: &Request) -> Result<Whole, String> {
    let _busy = Busy::new("Reading the whole list");
    let started = Instant::now();
    let first = entries(section, "")?;
    let name = first.name;
    let mut pile = Pile::default();
    let mut pages = 1;
    let mut at = first.url;
    pile.add(first.rows);
    let over = loop {
        if request.stop.now() || started.elapsed() > PATIENCE {
            break false;
        }
        let Ok(moved) = script(&json!({ "op": "onward" })) else {
            break true;
        };
        if moved["pressed"] != true {
            if pile.grow(&name) == 0 {
                break true;
            }
            continue;
        }
        settle(false, SETTLE);
        let Ok(next) = entries("", &name) else {
            break true;
        };
        if pile.add(next.rows) == 0 && pile.grow(&name) == 0 {
            break true;
        }
        if next.url != at {
            pages += 1;
            at = next.url;
        }
    };
    Ok(Whole { wanted: wanted.to_string(), name, rows: pile.rows, pages, over })
}

fn having<'a>(rows: &'a [String], wanted: &str) -> Vec<(usize, &'a String)> {
    let wanted: Vec<String> = wanted.to_lowercase().split_whitespace().map(str::to_string).collect();
    let all = || rows.iter().enumerate().map(|(at, row)| (at + 1, row));
    let has = |row: &str, word: &String| row.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '.')).any(|one| one == word);
    let fit: Vec<_> = all().filter(|(_, row)| wanted.iter().all(|word| has(row, word))).collect();
    if fit.is_empty() { all().collect() } else { fit }
}

fn told(whole: &Whole, part: usize, most: usize) -> Result<String, String> {
    let wanted = &whole.wanted;
    let fit = having(&whole.rows, wanted);
    let text: Vec<String> = fit.iter().map(|(at, row)| format!("{at}) {row}")).collect();
    let (text, part, parts) = crate::files::parts::chosen(&text.join("\n"), part, most)?;
    let count = whole.rows.len();
    let pages = if whole.pages > 1 { format!(" from {} pages", whole.pages) } else { String::new() };
    let mut head = if whole.over {
        format!("All {count} entries of “{}”{pages}.", whole.name)
    } else {
        format!("The first {count} entries of “{}”{pages}. There are more: it was stopped after {} seconds.", whole.name, PATIENCE.as_secs())
    };
    if fit.len() < count {
        head.push_str(&format!(" {} of them have the words “{wanted}”:", fit.len()));
    } else if !wanted.is_empty() {
        head.push_str(&format!(" None has all the words “{wanted}”, so here are all:"));
    }
    if part < parts {
        head.push_str(&format!(" This is part {part} of {parts}. For the next one do the same with item {}.", part + 1));
    }
    Ok(format!("{head}\n{text}"))
}

pub fn run(request: &Request) -> Result<(Screen, String), String> {
    if request.item < 2 || LAST.lock().is_none() {
        let (section, wanted) = request.text.split_once(' ').unwrap_or((request.text, ""));
        let whole = gather(section, wanted, request)?;
        *LAST.lock() = Some(whole);
    }
    let text = LAST.lock().as_ref().map(|whole| told(whole, request.item, letters() * 2)).transpose()?.unwrap_or_default();
    Ok((look()?, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(over: bool, wanted: &str) -> Whole {
        let rows = (1..=40).map(|at| format!("Member {at} | Oslo | {}", if at % 10 == 0 { 2025 } else { 2024 })).collect();
        Whole { wanted: wanted.into(), name: "Members".into(), rows, pages: 4, over }
    }

    #[test]
    fn a_list_from_several_pages_is_told_as_one() {
        let text = told(&whole(true, ""), 1, 100_000).unwrap();
        assert!(text.starts_with("All 40 entries of “Members” from 4 pages."), "{text}");
        assert!(text.contains("\n40) Member 40"));
        assert!(told(&whole(false, ""), 1, 100_000).unwrap().contains("There are more"));
    }

    #[test]
    fn only_the_entries_with_the_words_are_told_when_some_have_them() {
        let text = told(&whole(true, "2025"), 1, 100_000).unwrap();
        assert!(text.contains("4 of them have the words “2025”") && text.contains("10) Member 10") && !text.contains("Member 11"), "{text}");
        assert!(told(&whole(true, "Lima"), 1, 100_000).unwrap().contains("Member 11"));
    }

    #[test]
    fn a_long_list_comes_in_parts() {
        let text = told(&whole(true, ""), 1, 300).unwrap();
        assert!(text.contains("part 1 of") && text.contains("item 2"), "{text}");
    }

    #[test]
    fn an_entry_seen_twice_counts_once() {
        let row = |text: &str| Row { text: text.into(), link: String::new() };
        let mut pile = Pile::default();
        assert_eq!(pile.add(vec![row("a"), row("b")]), 2);
        assert_eq!(pile.add(vec![row("b"), row("c"), row("")]), 1);
    }
}
