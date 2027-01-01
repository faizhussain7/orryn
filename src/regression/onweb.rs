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

fn booked(form: &str) -> (Vec<String>, Vec<String>, String) {
    let page = call("browse", json!({ "target": "https://clinic.example/book" }));
    let (stage, mut run) = at_the_desk(&[&page, form, "It is filled in."], 4);
    run.ask("Open clinic.example/book and fill in Sara Khan, sara@example.com, first visit");
    let result = run.model.script.seen(2).results.last().unwrap().clone();
    let asked = run.asked.iter().map(|ask| format!("{} {}", ask.title, ask.text)).collect();
    (stage.took(), asked, result)
}

#[test]
fn a_form_is_understood_in_every_shape_a_model_writes_it() {
    let pairs = json!(["Full name = Sara Khan", "2 = sara@example.com", "This is my first visit = on"]);
    let shapes = [
        json!({ "action": "fill", "fields": pairs }),
        json!({ "action": "fill", "fields": pairs.to_string() }),
        json!({ "action": "fill", "text": "1 = Sara Khan, 2 = sara@example.com, 3 = on" }),
        json!({ "action": "fill", "text": "[\"1 = Sara Khan\", \"2 = sara@example.com\", \"3 = on\"]" }),
        json!({ "action": "fill", "fields": { "Full name": "Sara Khan", "Email": "sara@example.com", "3": true } }),
        json!({ "action": "fill", "fields": [{ "item": 1, "value": "Sara Khan" }, { "name": "Email", "value": "sara@example.com" }, { "item": 3, "value": "yes" }] }),
    ];
    for shape in shapes {
        let (did, _, result) = booked(&call("browser", shape.clone()));
        for wanted in ["typed: Sara Khan", "typed: sara@example.com", "ticked: on"] {
            assert!(did.iter().any(|one| one.contains(wanted)), "{shape} {wanted}: {did:?} {result}");
        }
        assert!(result.contains("Nothing is sent yet"), "{shape}: {result}");
    }
}

#[test]
fn one_field_can_be_filled_alone() {
    let (did, ..) = booked(&call("browser", json!({ "action": "fill", "item": 1, "text": "Sara Khan" })));
    assert!(did.iter().any(|one| one.contains("typed: Sara Khan")), "{did:?}");
}

#[test]
fn a_form_is_sent_after_one_question_that_shows_all_of_it() {
    let form = call("browser", json!({ "action": "fill", "fields": ["1 = Sara Khan", "2 = sara@example.com"], "text": "Book the visit" }));
    let (did, asked, _) = booked(&form);
    let at = |what: &str| did.iter().position(|one| one.contains(what)).unwrap_or_else(|| panic!("{what}: {did:?}"));
    assert!(at("sara@example.com") < at("clicked: Book the visit"), "{did:?}");
    let form: Vec<&String> = asked.iter().filter(|ask| ask.contains("Book the visit")).collect();
    assert_eq!(form.len(), 1, "{asked:?}");
    assert!(form[0].contains("Sara Khan") && form[0].contains("sara@example.com"), "{form:?}");
}

#[test]
fn words_go_into_the_field_that_was_just_pressed() {
    let steps = call("control", json!({ "steps": ["tap 2", "type 'sara@example.com'"] }));
    let (did, _, result) = booked(&steps);
    assert!(did.iter().any(|one| one.contains("typed: sara@example.com")), "{did:?} {result}");
}

#[test]
fn what_worked_on_a_site_is_kept_and_told_the_next_time() {
    let page = call("browse", json!({ "target": "https://clinic.example/book?from=mail" }));
    let form = call("browser", json!({ "action": "fill", "fields": ["1 = Sara Khan", "2 = sara@example.com"], "text": "Book the visit" }));
    let (_stage, mut run) = at_the_desk(&[&page, &form, "It is booked.", &page, "I see the form."], 4);
    run.ask("Book an eye test at clinic.example for Sara Khan");
    let ways = run.state.read().ways.clone();
    assert_eq!(ways.len(), 1, "{ways:?}");
    assert_eq!(ways[0].steps, ["open https://clinic.example/book", "fill “Full name”, “Email”, then press “Book the visit”"]);
    run.ask("Book a dental visit at clinic.example for Omar Reed");
    let told = run.model.script.seen(4).results.last().unwrap().clone();
    let way = told.lines().find(|line| line.contains("these steps worked on clinic.example before")).expect(&told);
    assert!(way.contains("fill “Full name”") && !way.contains("Sara"), "{way}");
    run.state.write().settings.learn_tasks = false;
    assert!(run.state.read().known_ways().is_empty());
}

#[test]
fn a_web_address_looked_for_as_a_file_leads_to_the_browser() {
    let file = call("read_file", json!({ "path": "kettles.example/north" }));
    let mut run = Run::with(&[&file, "I will open it in the browser."]);
    run.ask("Open kettles.example/north");
    let result = run.model.script.seen(1).results.last().unwrap().clone();
    assert!(result.contains("open it with browse"), "{result}");
}

#[test]
fn details_go_to_another_site_only_after_a_question() {
    let first = call("browse", json!({ "target": "https://wikipedia.org" }));
    let other = call("browse", json!({ "target": "https://clinic.example/book" }));
    let form = call("browser", json!({ "action": "fill", "fields": ["1 = Sara Khan", "2 = sara@example.com"] }));
    let (stage, mut run) = at_the_desk(&[&first, &other, &form, "Done."], 0);
    run.state.write().settings.access = crate::access::Access::Run;
    run.answers = vec![crate::agent::Answer::No; 4];
    run.ask("I am Sara Khan, sara@example.com. Open wikipedia.org and tell me how tall the tower is");
    let asked: Vec<String> = run.asked.iter().map(|ask| format!("{} {}", ask.title, ask.text)).collect();
    assert!(asked.iter().any(|ask| ask.contains("clinic.example") && ask.contains("sara@example.com")), "{asked:?} {:?}", run.model.script.seen(3).results);
    let did = stage.took();
    assert!(!did.iter().any(|one| one.contains("typed")), "{did:?}");
}

#[test]
fn orryn_waits_while_the_user_has_the_page() {
    use crate::browse::control::{take_over, wait_for_user};
    let _stage = super::stage::Stage::set();
    let stop = crate::agent::Stop::default();
    assert!(!wait_for_user(&stop), "nobody has the page");
    take_over(true);
    let waiting = std::thread::spawn({
        let stop = stop.clone();
        move || wait_for_user(&stop)
    });
    std::thread::sleep(std::time::Duration::from_millis(450));
    assert!(!waiting.is_finished() && crate::browse::view().yours);
    take_over(false);
    assert!(waiting.join().unwrap(), "the page is looked at again after the user had it");
    take_over(true);
    stop.end();
    wait_for_user(&stop);
    assert!(!crate::browse::view().held, "a stopped reply gives the page free");
}

#[test]
fn a_website_in_the_request_is_told_apart_from_a_file() {
    let (_stage, mut run) = at_the_desk(&["Yes."], 0);
    run.ask("Look up the code on help.example and read notes.txt");
    let asked = run.model.script.seen(0).last_user().to_string();
    assert!(asked.contains("help.example is a website") && !asked.contains("notes.txt is"), "{asked}");
}

#[test]
fn a_chat_with_the_web_off_opens_no_page() {
    let page = call("browse", json!({ "target": "https://wikipedia.org" }));
    let (stage, mut run) = at_the_desk(&["Hello.", &page, "The web is off here."], 4);
    run.ask("Good morning");
    let chat = run.chat.session_id.clone();
    run.chat.persist(&run.state);
    run.state.write().let_reach(&chat, crate::state::Reach::Web, false);
    run.ask("Open wikipedia.org");
    assert!(stage.took().is_empty());
    assert!(!run.model.script.seen(1).tools.iter().any(|tool| tool == "browse"));
}

#[test]
fn two_pages_open_side_by_side_from_the_first_step() {
    let first = call("browse", json!({ "target": "wikipedia.org", "new_tab": "True" }));
    let second = call("browser", json!({ "action": "tab_open", "text": "clinic.example/book" }));
    let (stage, mut run) = at_the_desk(&[&first, &second, "Both are open."], 4);
    run.ask("Open wikipedia.org and clinic.example/book in two tabs");
    let did = stage.took();
    assert!(did.iter().any(|one| one.contains("wikipedia.org")), "{did:?}");
    let last = run.model.script.seen(2).results.last().unwrap().clone();
    assert!(last.contains("Opened in a new tab") && last.contains("Full name"), "{last}");
}

#[test]
fn the_name_of_a_link_on_the_page_opens_that_link_and_searches_nothing() {
    let first = call("browse", json!({ "target": "https://help.example" }));
    for (next, page) in [
        (call("browser", json!({ "action": "tab_open", "text": "E-417: the machine stops" })), "https://help.example/page-1"),
        (call("browser", json!({ "action": "tab_open", "item": 2 })), "https://help.example/page-2"),
        (call("browse", json!({ "target": "Opening hours" })), "https://help.example/page-2"),
    ] {
        let (stage, mut run) = at_the_desk(&[&first, &next, "Done."], 4);
        run.ask("What does E-417 mean on https://help.example");
        let did = stage.took();
        assert!(did.iter().any(|one| one.ends_with(page)), "{next}: {did:?}");
        assert!(!did.iter().any(|one| one.contains("duckduckgo")), "{next}: {did:?}");
    }
}
