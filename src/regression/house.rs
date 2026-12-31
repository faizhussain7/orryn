use serde_json::json;

use super::Run;
use super::turns::{at_the_desk, call};
use crate::access::Access;
use crate::agent::Answer;
use crate::house::{About, BARRED, HouseRule};

fn rule(run: &Run, about: About, name: &str, allow: bool) {
    run.state.write().settings.house.set(HouseRule { about, name: name.into(), allow });
}

fn result(run: &Run, at: usize) -> String {
    run.model.script.seen(at).results.last().unwrap().clone()
}

#[test]
fn a_site_that_is_barred_is_never_opened_even_when_all_is_allowed() {
    let read = call("browse", json!({ "target": "https://shop.example.com/a" }));
    let both = call("browse", json!({ "target": ["https://example.com/a", "https://www.example.com/b"] }));
    let mut run = Run::with(&[&read, &both, "Your rule is in the way."]);
    run.state.write().settings.access = Access::Full;
    run.state.write().settings.web_search = true;
    rule(&run, About::Site, "example.com", false);
    run.ask("Open https://shop.example.com/a");
    assert!(result(&run, 1).contains(BARRED), "{}", result(&run, 1));
    assert!(result(&run, 2).contains(BARRED), "{}", result(&run, 2));
    let steps = &run.chat.messages[1].steps;
    assert!(steps.iter().any(|step| step.label.contains("your rule")), "{steps:?}");
}

#[test]
fn an_app_that_is_barred_is_not_opened_and_one_that_is_allowed_does_not_ask() {
    let open = call("use_app", json!({ "app": "WhatsApp", "task": "read the last message" }));
    let (stage, mut run) = at_the_desk(&[&open, "I stay out of it."], 0);
    rule(&run, About::App, "whatsapp", false);
    run.ask("Open WhatsApp and read the last message");
    assert!(run.asked.is_empty() && result(&run, 1).contains(BARRED));
    assert!(!stage.took().iter().any(|did| did.contains("came to the front")));
    drop((stage, run));
    let (stage, mut run) = at_the_desk(&[&open, "Read."], 0);
    rule(&run, About::App, "WhatsApp", true);
    run.ask("Open WhatsApp and read the last message");
    assert!(run.asked.is_empty(), "{:?}", run.asked);
    assert!(stage.took().iter().any(|did| did.contains("came to the front")));
}

#[test]
fn a_command_and_a_helper_keep_to_the_rules_too() {
    let command = call("run_command", json!({ "command": "ls Documents/orryn-taxes-93" }));
    let helper = call("ask_helper", json!({ "job": "List the folder orryn-taxes-93" }));
    let mut run = Run::with(&[&command, &helper, &command, "I may not.", "It is closed to me."]);
    run.state.write().settings.access = Access::Full;
    rule(&run, About::Folder, "Documents/orryn-taxes-93", false);
    run.ask("List my taxes");
    assert!(result(&run, 1).contains(BARRED));
    assert!(result(&run, 3).contains(BARRED), "{}", result(&run, 3));
}

#[test]
fn always_allow_on_an_app_makes_a_rule_and_leaves_the_mode_alone() {
    let open = call("use_app", json!({ "app": "WhatsApp", "task": "read the last message" }));
    let (_stage, mut run) = at_the_desk(&[&open, "Read."], 0);
    run.answers = vec![Answer::Yes];
    run.ask("Open WhatsApp and read the last message");
    assert_eq!(run.asked.len(), 1);
    assert_eq!(run.state.read().settings.house.app("", "WhatsApp"), Some(true));
    assert_eq!(run.state.read().settings.access, Access::Ask);
}

#[test]
fn settings_saved_before_there_were_rules_still_open() {
    let mut old = serde_json::to_value(crate::state::AppSettings::default()).unwrap();
    for name in ["house", "plan_first", "second_search"] {
        old.as_object_mut().unwrap().remove(name);
    }
    let settings: crate::state::AppSettings = serde_json::from_value(old).unwrap();
    assert!(settings.house.rules().is_empty() && !settings.plan_first);
}
