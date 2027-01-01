use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::steps::{Place, Step, Target};
use super::{Item, Screen, item, items, page, short, words};
use crate::browse::{self, site_of};
use crate::tools::ToolCall;

const FEWEST: usize = 2;
const MOST: usize = 12;
const LIKE: f32 = 0.3;
const SAME: f32 = 0.6;
const NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub site: String,
    pub asked: String,
    pub steps: Vec<String>,
    #[serde(default)]
    pub used: u32,
}

impl Way {
    fn likeness(&self, request: &str) -> f32 {
        let place: Vec<String> = words(&self.site);
        let told = |text: &str| words(text).into_iter().filter(|word| !place.contains(word)).collect::<HashSet<_>>();
        let (one, two) = (told(&self.asked), told(request));
        2.0 * one.intersection(&two).count() as f32 / (one.len() + two.len()).max(1) as f32
    }

    pub fn replaces(&self, other: &Self) -> bool {
        self.site == other.site && self.likeness(&other.asked) >= SAME
    }

    pub fn outline(&self) -> String {
        self.steps.join(", ")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Open(String),
    Done(String),
    Back,
}

#[derive(Default)]
pub struct Walk {
    pub known: Vec<Way>,
    told: HashSet<String>,
    steps: Vec<(String, String)>,
}

fn plain(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

fn called(found: &Item) -> Option<String> {
    let name = found.label.split(" (").next().unwrap_or_default().trim();
    (!name.is_empty()).then(|| format!("“{}”", short(name, NAME)))
}

fn thing(found: Option<&Item>) -> Option<String> {
    let found = found?;
    if found.entry > 0 { Some("the entry that fits".into()) } else { called(found) }
}

fn on(target: &Target, all: &[Item]) -> Option<String> {
    match target {
        Target::Item(number) => thing(super::position(all, *number).map(|at| &all[at])),
        Target::Named(name) => thing(all.iter().find(|one| one.label == *name)).or_else(|| Some(format!("“{}”", short(name, NAME)))),
        _ => None,
    }
}

fn section(text: &str, all: &[page::Section]) -> Option<String> {
    let key = text.split_whitespace().next()?;
    all.iter().find(|one| one.key.eq_ignore_ascii_case(key)).map(|one| format!("“{}”", short(&one.name, NAME)))
}

pub fn part(call: &ToolCall) -> Option<Part> {
    let done = |words: String| Some(Part::Done(words));
    match call {
        ToolCall::Browse { url, .. } if browse::searched(url).is_none() => Some(Part::Open(url.clone())),
        ToolCall::Step(step) => {
            let all = items();
            match step {
                Step::Go(Place::Back) => Some(Part::Back),
                Step::Tap { on: target, .. } => done(format!("press {}", on(target, &all)?)),
                Step::Pick { from, .. } => done(format!("choose in {}", on(from, &all)?)),
                Step::Type { into, enter, .. } => {
                    let end = if *enter { " and press enter" } else { "" };
                    done(format!("type into {}{end}", on(into, &all)?))
                }
                _ => None,
            }
        }
        ToolCall::Browser { action, item: number, text, fields, .. } => {
            let named = |number: usize| thing(item(number).as_ref());
            match action.as_str() {
                "section" => done(format!("open the section {}", section(text, &super::sections())?)),
                "collect" => done(format!("collect the list {}", section(text, &super::sections())?)),
                "search" => done("use the site's search".into()),
                "extract" => done(format!("extract {}", short(text, NAME))),
                "page_tool" => done(format!("use the page tool {}", short(text, NAME))),
                "select" => done(format!("choose in {}", named(*number)?)),
                "check" => done(format!("tick or untick {}", named(*number)?)),
                "download" => done(format!("download {}", named(*number)?)),
                "fill" => {
                    let names: Vec<String> = fields.iter().filter_map(|(on, _)| called(&item(on.parse().ok()?)?)).collect();
                    let sent = named(*number).map(|name| format!(", then press {name}")).unwrap_or_default();
                    (!names.is_empty()).then(|| Part::Done(format!("fill {}{sent}", names.join(", "))))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

impl Walk {
    pub fn add(&mut self, part: Option<Part>, from: Option<String>) {
        let (url, step) = match part {
            Some(Part::Open(url)) => (url, None),
            Some(Part::Done(step)) => match from {
                Some(from) if browse::searched(&from).is_none() => (from, Some(step)),
                _ => return,
            },
            Some(Part::Back) => {
                self.steps.pop();
                return;
            }
            None => return,
        };
        let site = site_of(&url);
        if step.is_none() || !self.steps.iter().any(|(known, _)| *known == site) {
            self.put(site.clone(), format!("open {}", plain(&url)));
        }
        if let Some(step) = step {
            self.put(site, step);
        }
    }

    fn put(&mut self, site: String, step: String) {
        if self.steps.last().is_none_or(|last| last.1 != step) {
            self.steps.push((site, step));
        }
    }

    pub fn hint(&mut self, screen: &Screen, request: &str) -> Option<String> {
        let site = site_of(&screen.url);
        if site.is_empty() || !self.told.insert(site.clone()) {
            return None;
        }
        let near = self.known.iter().filter(|way| way.site == site).map(|way| (way.likeness(request), way));
        let (_, way) = near.filter(|(like, _)| *like >= LIKE).max_by(|one, two| one.0.total_cmp(&two.0))?;
        let steps: Vec<String> = way.steps.iter().enumerate().map(|(at, step)| format!("{}. {step}", at + 1)).collect();
        Some(format!(
            "For a task like this, these steps worked on {site} before: {}. Do the same with the values of this task. If the page is different now, find the new way.",
            steps.join("; ")
        ))
    }

    pub fn learned(&self, request: &str) -> Vec<Way> {
        let mut sites: Vec<&String> = Vec::new();
        for (site, _) in &self.steps {
            if !sites.contains(&site) {
                sites.push(site);
            }
        }
        let way = |site: &String| Way {
            site: site.clone(),
            asked: request.trim().to_string(),
            steps: self.steps.iter().filter(|(one, _)| one == site).map(|(_, step)| step.clone()).collect(),
            used: 1,
        };
        sites.into_iter().map(way).filter(|way| (FEWEST..=MOST).contains(&way.steps.len())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = "https://clinic.example/book?ref=7";

    fn done(words: &str) -> Option<Part> {
        Some(Part::Done(words.into()))
    }

    fn walked() -> Walk {
        let mut walk = Walk::default();
        walk.add(Some(Part::Open(BOOK.into())), None);
        walk.add(done("fill “Full name”, “Visit”, then press “Book the visit”"), Some(BOOK.into()));
        walk
    }

    #[test]
    fn a_way_keeps_the_steps_of_each_site_without_what_was_typed() {
        let mut walk = walked();
        walk.add(done("press “Members”"), Some("https://club.example/home".into()));
        let ways = walk.learned("Book an eye test for Sara Khan");
        assert_eq!(ways.len(), 2);
        assert_eq!(ways[0].steps[0], "open https://clinic.example/book");
        assert_eq!(ways[1].steps, ["open https://club.example/home", "press “Members”"]);
        assert!(!ways[0].outline().contains("Sara"));
    }

    #[test]
    fn a_wrong_turn_is_left_out() {
        let mut walk = walked();
        walk.add(done("press “Prices”"), Some(BOOK.into()));
        walk.add(Some(Part::Back), Some(BOOK.into()));
        assert_eq!(walk.learned("Book a visit")[0].steps.len(), 2);
    }

    #[test]
    fn a_page_that_was_only_opened_is_no_way() {
        let mut walk = Walk::default();
        walk.add(Some(Part::Open(BOOK.into())), None);
        walk.add(done("press “A result”"), Some(browse::search_for(&crate::web::Search { words: "clinic".into(), since: crate::web::Since::Any })));
        assert!(walk.learned("Book a visit").is_empty());
    }

    #[test]
    fn a_way_is_told_once_and_only_for_a_task_like_it() {
        let known = walked().learned("Book an eye test at clinic.example for Sara on 12 January");
        let screen = Screen { url: "https://www.clinic.example/".into(), ..Screen::default() };
        let mut walk = Walk { known: known.clone(), ..Walk::default() };
        let hint = walk.hint(&screen, "Book a dental visit at clinic.example for Omar on 3 March").unwrap();
        assert!(hint.contains("2. fill “Full name”") && !hint.contains("Sara"), "{hint}");
        assert!(walk.hint(&screen, "Book a dental visit").is_none(), "told twice");
        let mut other = Walk { known, ..Walk::default() };
        assert!(other.hint(&screen, "What are the opening hours?").is_none());
    }

    #[test]
    fn a_new_way_takes_the_place_of_the_old_one_for_the_same_task() {
        let way = |asked: &str, step: &str| Way { site: "clinic.example".into(), asked: asked.into(), steps: vec![step.into()], used: 1 };
        let old = way("Book an eye test for Sara", "press “Book”");
        assert!(way("Book an eye test for Omar", "press “Make an appointment”").replaces(&old));
        assert!(!way("Cancel my appointment", "press “Cancel”").replaces(&old));
    }
}
