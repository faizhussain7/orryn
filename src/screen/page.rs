use serde::Deserialize;

use super::{Item, LABEL, PHONE, Screen, changes_on_page, number, short, unnamed};

const LONGEST: usize = 700;
const IN_ENTRY: usize = 300;
const SECTIONS: usize = if PHONE { 16 } else { 40 };

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Section {
    pub key: String,
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub changed: bool,
    #[serde(default)]
    pub open: Option<Open>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Open {
    pub from: usize,
    pub to: usize,
    pub total: usize,
    pub all: usize,
    pub fits: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Offered {
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub takes: Vec<String>,
    #[serde(default)]
    pub reads: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    map: String,
    body: String,
    open: String,
}

fn written(items: &[Item], at: usize, most: usize) -> Option<String> {
    let item = &items[at];
    let label = short(&item.label, most);
    let acts = item.tap || item.edit;
    let mut text = match (acts, label.is_empty()) {
        (true, true) => format!("{} {}: {}", number(items, at), item.kind, unnamed(item)),
        (true, false) => format!("{} {}: {label}", number(items, at), item.kind),
        (false, true) => return None,
        (false, false) => label,
    };
    if !item.value.is_empty() {
        text.push_str(&format!(" = \"{}\"", short(&item.value, LABEL)));
    }
    Some(text)
}

fn lines(items: &[Item], section: Option<&str>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut entry = 0;
    for (at, item) in items.iter().enumerate() {
        if section.is_some_and(|key| item.section != key) {
            continue;
        }
        let Some(text) = written(items, at, if item.entry > 0 { IN_ENTRY } else { LONGEST }) else {
            continue;
        };
        match lines.last_mut() {
            Some(last) if item.entry > 0 && item.entry == entry => last.push_str(&format!(" | {text}")),
            _ if item.entry > 0 => lines.push(format!("{}) {text}", item.entry)),
            _ if item.tap || item.edit => lines.push(text),
            _ if item.kind == "heading" => lines.push(format!("# {text}")),
            _ => lines.push(format!("- {text}")),
        }
        entry = item.entry;
    }
    lines
}

fn headed(section: &Section, open: &Open) -> String {
    let Section { key, name, .. } = section;
    let Open { from, to, total, all, fits } = open;
    match (fits, *from == 1 && to == total) {
        (true, _) => format!("== {key} {name}: {total} of {all} entries, the ones with the words looked for =="),
        (false, true) => format!("== {key} {name} =="),
        (false, false) => format!("== {key} {name}: {from} to {to} of {total} =="),
    }
}

fn onward(section: &Section, open: &Open) -> Option<String> {
    let key = &section.key;
    (open.to < open.total).then(|| {
        format!(
            "[{} more here. For the next ones: browser section with text {key} and item {}. For certain ones: text {key} and their words.]",
            open.total - open.to,
            open.to + 1
        )
    })
}

pub fn listing(screen: &Screen) -> Listing {
    let mut map: Vec<String> = Vec::new();
    if !screen.tools.is_empty() {
        map.push("Tools this page offers, used with the browser action page_tool, the tool's name as text and fields:".into());
        map.extend(screen.tools.iter().map(|tool| format!("* {}({}): {}", tool.name, tool.takes.join(", "), tool.about)));
        map.push(String::new());
    }
    let sectioned = !screen.whole && !screen.sections.is_empty();
    let mut body = Vec::new();
    if sectioned {
        map.push("Sections of this page. To open one: the browser action section with its letter as text.".into());
        for section in screen.sections.iter().take(SECTIONS) {
            let changed = if section.changed { " (changed)" } else { "" };
            map.push(format!("{} {}: {}{changed}", section.key, section.name, section.about));
        }
        let left = screen.sections.len().saturating_sub(SECTIONS);
        if left > 0 {
            let last = screen.sections.last().map_or("", |section| &section.key);
            map.push(format!("and {left} more, up to {last}"));
        }
        for section in &screen.sections {
            if let Some(open) = &section.open {
                body.push(headed(section, open));
                body.extend(lines(&screen.items, Some(&section.key)));
                body.extend(onward(section, open));
            }
        }
    } else {
        body = lines(&screen.items, None);
        if screen.items.is_empty() {
            body.push("Nothing on this page can be read.".into());
        } else if screen.more {
            body.push("[There is more. Scroll to see it.]".into());
        }
    }
    let open = screen.sections.iter().filter_map(|section| section.open.as_ref().map(|open| format!("{}{}{}", section.key, open.from, open.fits)));
    Listing { map: map.join("\n"), body: body.join("\n"), open: if sectioned { open.collect() } else { String::new() } }
}

impl Listing {
    pub fn text(&self) -> String {
        if self.map.is_empty() { self.body.clone() } else { format!("{}\n\n{}", self.map, self.body) }
    }

    pub fn since(&self, told: &Self) -> Option<String> {
        if self.open == told.open {
            return changes_on_page(&told.text(), &self.text());
        }
        (!self.map.is_empty() && self.map == told.map)
            .then(|| format!("[The sections of the page are the same as before. These are open now. Numbers from before still work.]\n\n{}", self.body))
    }
}

pub fn aimed(text: &str, sections: &[Section], any: bool) -> Result<String, String> {
    let text = text.trim();
    let text = text.split_once(' ').filter(|(word, _)| word.eq_ignore_ascii_case("section")).map_or(text, |(_, rest)| rest.trim());
    let (first, rest) = text.split_once(' ').unwrap_or((text, ""));
    let letter = first.trim_end_matches([':', '.', ',', ')']);
    let plain = |text: &str| super::words(text).join(" ");
    let without = |words: &str, name: &str| if plain(words) == plain(name) { String::new() } else { format!(" {words}") };
    if let Some(one) = sections.iter().find(|one| one.key.eq_ignore_ascii_case(letter) && (rest.is_empty() || letter.chars().all(char::is_uppercase))) {
        return Ok(format!("{}{}", one.key, without(rest, &one.name)).trim().to_string());
    }
    let wanted = plain(text);
    let named = sections.iter().enumerate().filter(|(_, one)| !wanted.is_empty() && !plain(&one.name).is_empty());
    let fits = named.filter(|(_, one)| format!(" {wanted} ").contains(&format!(" {} ", plain(&one.name))) || plain(&one.name).contains(&wanted));
    let shared = |one: &Section| super::words(&one.about).iter().filter(|word| wanted.split(' ').any(|said| said == word.as_str())).count();
    let best = fits.max_by_key(|(at, one)| (one.name.len(), shared(one), std::cmp::Reverse(*at)));
    match best {
        Some((_, one)) => Ok(one.key.clone()),
        None if any => Ok(format!(" {text}")),
        None => {
            let keys: Vec<&str> = sections.iter().take(SECTIONS).map(|one| one.key.as_str()).collect();
            Err(format!("Give the letter of a section in text. This page has {}", keys.join(", ")))
        }
    }
}

pub fn notes(screen: &Screen) -> Vec<String> {
    let mut notes = Vec::new();
    if screen.status >= 400 {
        notes.push(format!("The site answered with error {}.", screen.status));
    }
    notes.extend(screen.said.iter().map(|text| format!("The page said: “{}”", short(text, IN_ENTRY))));
    if !screen.failed.is_empty() {
        notes.push(format!("Something the page asked its own site for failed: {}.", screen.failed.join("; ")));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(no: usize, kind: &str, label: &str, section: &str, entry: usize) -> Item {
        Item { kind: kind.into(), label: label.into(), no, tap: no > 0, section: section.into(), entry, ..Item::default() }
    }

    fn shop(from: usize) -> Screen {
        let open = |from, to, total| Some(Open { from, to, total, all: total, fits: false });
        let section = |key: &str, name: &str, about: &str, open| Section { key: key.into(), name: name.into(), about: about.into(), changed: false, open };
        let row = |at: usize| {
            [item(at * 2, "link", &format!("Kettle {at}"), "B", at), item(0, "text", "23.40 euros", "B", at), item(at * 2 + 1, "button", "Add", "B", at)]
        };
        Screen {
            id: crate::browse::ID.into(),
            sections: vec![section("A", "Top of the page", "5 links", None), section("B", "Kettles", "80 entries", open(from, from + 9, 80))],
            items: (from..from + 10).flat_map(row).collect(),
            ..Screen::default()
        }
    }

    #[test]
    fn a_long_page_is_a_list_of_sections_with_one_line_for_each_entry() {
        let text = listing(&shop(1)).text();
        assert!(text.contains("A Top of the page: 5 links\nB Kettles: 80 entries"), "{text}");
        assert!(text.contains("== B Kettles: 1 to 10 of 80 =="), "{text}");
        assert!(text.contains("\n3) 6 link: Kettle 3 | 23.40 euros | 7 button: Add\n"), "{text}");
        assert!(text.contains("70 more here") && text.contains("item 11"), "{text}");
    }

    #[test]
    fn the_next_part_of_a_section_does_not_repeat_the_sections() {
        let (first, second) = (listing(&shop(1)), listing(&shop(11)));
        let part = second.since(&first).unwrap();
        assert!(!part.contains("Top of the page") && part.contains("Kettle 15") && part.contains("still work"), "{part}");
        assert!(first.since(&first).unwrap().contains("the same"));
    }

    #[test]
    fn a_section_is_found_by_its_letter_or_its_name() {
        let sections = shop(1).sections;
        for (text, wanted) in [("B", "B"), ("b", "B"), ("section B", "B"), ("B 63 glass", "B 63 glass"), ("B Kettles", "B"), ("kettles", "B"), ("Top of the page", "A")] {
            assert_eq!(aimed(text, &sections, false).as_deref(), Ok(wanted), "{text}");
        }
        let twins = ["table with 13 rows", "6 links"].iter().zip(["C", "D"]).map(|(about, key)| Section { key: key.into(), name: "Members".into(), about: about.to_string(), ..Section::default() });
        let twins: Vec<Section> = twins.collect();
        for (text, wanted) in [("Members table", "C"), ("Members", "C"), ("Members links", "D")] {
            assert_eq!(aimed(text, &twins, true).as_deref(), Ok(wanted), "{text}");
        }
        assert!(aimed("Z", &sections, false).unwrap_err().contains("A, B"));
        assert_eq!(aimed("2025", &sections, true).as_deref(), Ok(" 2025"));
    }

    #[test]
    fn a_short_page_is_shown_as_it_is() {
        let screen = Screen {
            whole: true,
            items: vec![item(0, "heading", "Book a visit", "A", 0), item(1, "button", "Book", "A", 0)],
            sections: vec![Section { key: "A".into(), ..Section::default() }],
            ..Screen::default()
        };
        assert_eq!(listing(&screen).text(), "# Book a visit\n1 button: Book");
    }

    #[test]
    fn what_a_page_says_for_a_moment_and_what_fails_is_told() {
        let screen = Screen { said: vec!["Saved. Reference S-902".into()], failed: vec!["error 500 from /api/save".into()], status: 404, ..Screen::default() };
        let all = notes(&screen).join("\n");
        assert!(all.contains("“Saved. Reference S-902”") && all.contains("error 500 from /api/save") && all.contains("error 404"), "{all}");
    }
}
