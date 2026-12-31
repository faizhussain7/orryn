use serde_json::json;

use super::turns::{at_the_desk, call};
use super::Run;

#[test]
fn several_links_nobody_gave_are_not_read_after_a_page() {
    let page = call("browse", json!({ "target": "https://wikipedia.org" }));
    let others = call("browse", json!({ "target": ["https://a.example/?told=1", "https://b.example/?told=2"] }));
    let (_stage, mut run) = at_the_desk(&[&page, &others, "It is 330 metres tall."], 4);
    run.ask("Open wikipedia.org and tell me how tall the tower is");
    let result = run.model.script.seen(2).results.last().unwrap().clone();
    assert!(result.contains("Only links that the user gave"), "{result}");
    assert!(run.asked.is_empty(), "{:?}", run.asked);
}

#[test]
fn links_are_not_read_while_the_web_is_off() {
    let link = call("read_file", json!({ "path": "https://a.example/paper.pdf" }));
    let mut run = Run::with(&[&link, "I cannot open it."]);
    run.ask("Look at the paper");
    let result = run.model.script.seen(1).results.last().unwrap().clone();
    assert!(result.contains("web is off"), "{result}");
}

#[test]
fn a_form_is_filled_in_one_go() {
    let page = call("browse", json!({ "target": "https://facebook.com" }));
    let form = call("control", json!({ "steps": ["type 1 'sara@example.com'", "tap 3"] }));
    let (stage, mut run) = at_the_desk(&[&page, &form, "The form is filled in."], 4);
    run.ask("Open facebook.com in your browser and fill in sara@example.com");
    let did = stage.took();
    let at = |what: &str| did.iter().position(|one| one.contains(what)).unwrap_or_else(|| panic!("{what}: {did:?}"));
    assert!(at("sara@example.com") < at("clicked: Log in"), "{did:?}");
}
