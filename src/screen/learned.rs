use serde::{Deserialize, Serialize};

use super::steps::{Place, Step, Target};
use super::{Item, items, named, words};
use crate::tools::ToolCall;

const FEWEST: usize = 2;
const MOST: usize = 15;
const LABEL: usize = 5;
const NEIGHBOURS: usize = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub asked: String,
    pub steps: Vec<Step>,
    #[serde(default)]
    pub used: u32,
}

impl Task {
    pub fn fits(&self, request: &str) -> bool {
        words(&self.asked) == words(request)
    }

    pub fn outline(&self) -> String {
        self.steps.iter().map(Step::to_string).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Default)]
pub struct Trail {
    steps: Vec<Kept>,
    spoiled: bool,
}

pub struct Kept {
    step: Step,
    changing: Vec<String>,
}

fn one_of_many(item: &Item, all: &[Item]) -> bool {
    let alike = |other: &&Item| match (item.place, other.place) {
        (Some(one), Some(two)) => one[0] == two[0] && one[2] == two[2] && one[1] != two[1],
        _ => !item.tag.is_empty() && item.tag == other.tag && item.label != other.label,
    };
    all.iter().filter(|other| other.tap && other.kind == item.kind).filter(alike).count() >= NEIGHBOURS
}

fn settled(on: &mut Target, all: &[Item], changing: &mut Vec<String>) -> Option<()> {
    if let Target::Item(number) = *on {
        let item = all.get(number.checked_sub(1)?)?;
        if item.label.is_empty() || named(&item.label, all) != Ok(number) {
            return None;
        }
        let label = words(&item.label);
        let numbers = label.iter().any(|word| word.contains(|c: char| c.is_numeric()));
        if !item.edit && (numbers || label.len() > LABEL || one_of_many(item, all)) {
            changing.push(item.label.clone());
        }
        *on = Target::Named(item.label.clone());
    }
    (!matches!(on, Target::At(..))).then_some(())
}

pub fn before(call: &ToolCall) -> Option<Kept> {
    let mut step = match call {
        ToolCall::UseApp { app, .. } => Step::Open(app.clone()),
        ToolCall::Step(step) => step.clone(),
        _ => return None,
    };
    if super::on_web() && !matches!(step, Step::Open(_)) || matches!(step, Step::Picture | Step::Point { .. }) {
        return None;
    }
    let (all, mut changing) = (items(), Vec::new());
    for on in step.targets_mut() {
        settled(on, &all, &mut changing)?;
    }
    Some(Kept { step, changing })
}

impl Trail {
    pub fn add(&mut self, kept: Option<Kept>, ok: bool, moved: bool) {
        match kept {
            Some(kept) if ok => {
                if moved || !matches!(kept.step, Step::Look | Step::Tap { .. } | Step::Scroll { .. } | Step::Swipe { .. }) {
                    self.steps.push(kept);
                }
            }
            _ => self.fumble(),
        }
    }

    pub fn fumble(&mut self) {
        self.spoiled = true;
    }

    pub fn learned(&self, request: &str) -> Option<Task> {
        let said = words(request);
        let whole = format!(" {} ", said.join(" "));
        let named = |label: &String| words(label).iter().any(|word| word.chars().count() > 2 && said.contains(word));
        let given = |step: &Step| match step {
            Step::Type { text, .. } => whole.contains(&format!(" {} ", words(text).join(" "))),
            _ => true,
        };
        let starts = matches!(
            self.steps.first().map(|kept| &kept.step),
            Some(Step::Open(_) | Step::Go(Place::Home | Place::Notifications | Place::Controls))
        );
        let sound = !self.spoiled
            && starts
            && !said.is_empty()
            && (FEWEST..=MOST).contains(&self.steps.len())
            && self.steps.iter().all(|kept| given(&kept.step) && kept.changing.iter().all(named));
        sound.then(|| Task {
            asked: request.trim().to_string(),
            steps: self.steps.iter().map(|kept| kept.step.clone()).collect(),
            used: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(step: &str, changing: &[&str]) -> Option<Kept> {
        let step = crate::screen::steps::read(step)?;
        Some(Kept { step, changing: changing.iter().map(ToString::to_string).collect() })
    }

    fn trail(steps: &[(&str, &[&str])]) -> Trail {
        let mut trail = Trail::default();
        for (step, changing) in steps {
            trail.add(kept(step, changing), true, true);
        }
        trail
    }

    #[test]
    fn only_a_task_that_can_be_repeated_is_kept() {
        type Case<'a> = (&'a str, &'a [(&'a str, &'a [&'a str])], bool);
        let cases: &[Case] = &[
            ("Play my Workout list in Music", &[("open Music", &[]), ("tap 'Library'", &[]), ("tap 'Workout'", &["Workout"])], true),
            ("Öffne Notizen und schreibe Milch", &[("open Notizen", &[]), ("tap 'Neu'", &[]), ("type 'Milch'", &[])], true),
            ("Open my newest mail", &[("open Mail", &[]), ("tap 'Your parcel is here'", &["Your parcel is here"])], false),
            ("Reply to Sam", &[("open Chat", &[]), ("tap 'Sam'", &["Sam"]), ("type 'On my way' enter", &[])], false),
            ("Play music", &[("tap 'Library'", &[]), ("tap 'Play'", &[])], false),
            ("Open Music", &[("open Music", &[])], false),
        ];
        for (request, steps, wanted) in cases {
            assert_eq!(trail(steps).learned(request).is_some(), *wanted, "{request}");
        }
    }

    #[test]
    fn a_failed_step_spoils_the_task_and_an_idle_one_is_left_out() {
        let steps: &[(&str, &[&str])] = &[("open Music", &[]), ("tap 'Play'", &[])];
        let mut failed = trail(steps);
        failed.add(None, true, true);
        assert!(failed.learned("play").is_none());
        let mut idle = trail(steps);
        idle.add(kept("tap 'Nothing'", &[]), true, false);
        assert_eq!(idle.learned("play").map(|task| task.steps.len()), Some(2));
    }

    #[test]
    fn the_same_request_is_recognised_however_it_is_written() {
        let task = Task { asked: "Play my workout list!".into(), steps: Vec::new(), used: 0 };
        assert!(task.fits("play my  Workout list"));
        assert!(!task.fits("play my list"));
    }

    #[test]
    fn a_row_in_a_list_is_told_from_a_fixed_button() {
        let item = |label: &str, place: [i32; 4]| Item {
            kind: "button".into(),
            label: label.into(),
            value: String::new(),
            tap: true,
            edit: false,
            tag: String::new(),
            place: Some(place),
        };
        let all = [
            item("Ana", [0, 100, 1000, 80]),
            item("Ben", [0, 180, 1000, 80]),
            item("Cem", [0, 260, 1000, 80]),
            item("New chat", [800, 900, 150, 60]),
        ];
        let mut changing = Vec::new();
        for (number, wanted) in [(1, 1), (4, 1)] {
            let mut on = Target::Item(number);
            settled(&mut on, &all, &mut changing).unwrap();
            assert_eq!(changing.len(), wanted, "{number}");
            assert!(matches!(on, Target::Named(_)));
        }
    }
}
