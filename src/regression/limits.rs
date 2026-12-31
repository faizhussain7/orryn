use serde_json::{Value, json};

use super::Run;
use super::cloud::far;
use super::services::{connected, letters, notes, tool};
use crate::access::Access;
use crate::cloud::Kind;
use crate::mcp::Rule;
use crate::skills::Origin;
use crate::skills::limits::Power;

fn call(name: &str, args: Value) -> String {
    format!("<tool_call>{}</tool_call>", json!({ "name": name, "arguments": args }))
}

fn skill() -> String {
    call("use_skill", json!({ "name": "letters" }))
}

fn without(run: &Run, power: Power) {
    run.state.write().limit_skill("letters", power, false);
}

fn refused(result: &str) -> bool {
    result.contains("NOT DONE") && result.contains("letters")
}

#[test]
fn a_skill_is_kept_from_what_the_user_turned_off_for_it() {
    let chats = call("search_chats", json!({ "about": "Rome" }));
    let command = call("run_command", json!({ "command": "echo hello-there" }));
    let app = call("use_app", json!({ "app": "Notes", "task": "Open it" }));
    let page = call("browse", json!({ "target": "https://example.invalid/a" }));
    let device = call("device_info", json!({ "about": "battery" }));
    let draft = call("write_file", json!({ "path": "@bench/letter.md", "text": "Dear Sam" }));
    let own = call("write_file", json!({ "path": "Documents/orryn-never-written.md", "text": "Dear Sam" }));
    let service = call("notes_add", json!({ "title": "Milk" }));
    for (power, tried, barred) in [
        (Power::Personal, &chats, true),
        (Power::Commands, &command, true),
        (Power::Services, &command, true),
        (Power::Apps, &app, true),
        (Power::Web, &page, true),
        (Power::Changes, &own, true),
        (Power::Services, &service, true),
        (Power::Web, &chats, false),
        (Power::Web, &device, false),
        (Power::Changes, &draft, false),
        (Power::Files, &service, false),
    ] {
        let (home, log) = notes();
        let mut run = Run::with(&[&skill(), tried, "Done."]);
        let _dir = letters(&run, Origin::Own);
        connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
        let server = run.state.read().servers[0].id.clone();
        run.state.write().change_server(&server, |server| server.set_rule("add", Rule::Allow));
        run.state.write().settings.access = Access::Full;
        without(&run, power);
        run.ask("Write a letter to Sam");
        let last = run.model.script.seen(2);
        assert_eq!(last.results.len(), 2, "{power:?} {tried}");
        assert_eq!(refused(&last.results[1]), barred, "{power:?} {tried}: {:?}", last.results);
        assert!(!last.results[1].contains("hello-there"), "{:?}", last.results);
        if barred {
            assert!(log.lock().iter().all(|sent| sent["name"] != "add") && run.asked.is_empty(), "{power:?} {tried}");
        }
        crate::bench::clear(&run.chat.session_id);
    }
}

#[test]
fn limits_end_with_the_answer_and_other_skills_do_not_have_them() {
    let chats = call("search_chats", json!({ "about": "Rome" }));
    let mut run = Run::with(&[&skill(), "Dear Sam.", &chats, "Nothing."]);
    let _dir = letters(&run, Origin::Own);
    without(&run, Power::Personal);
    run.ask("Write a letter to Sam");
    run.ask("What did I say about Rome?");
    let last = run.model.script.seen(3);
    assert!(!last.results.iter().any(|result| refused(result)), "{:?}", last.results);
    run.state.write().move_limits("letters", Some("notes"));
    assert!(run.state.read().settings.skill_limits.contains_key("notes"));
    run.state.write().move_limits("notes", None);
    assert!(run.state.read().settings.skill_limits.is_empty());
}

#[test]
fn a_skill_in_the_same_step_already_limits_what_comes_after_it() {
    let both = format!("{}{}", skill(), call("search_chats", json!({ "about": "Rome" })));
    let mut run = Run::with(&[&both, "Done."]);
    let _dir = letters(&run, Origin::Own);
    without(&run, Power::Personal);
    run.ask("Write a letter to Sam");
    let last = run.model.script.seen(1);
    assert!(last.results[0].contains("Sign every letter") && refused(&last.results[1]), "{:?}", last.results);
}

#[test]
fn a_skill_started_with_a_slash_opens_no_link_when_the_web_is_off_for_it() {
    let mut run = Run::with(&["Dear Sam."]);
    let _dir = letters(&run, Origin::Own);
    run.state.write().settings.web_search = true;
    without(&run, Power::Web);
    run.ask("/letters about https://example.invalid/party");
    let sent = run.model.script.seen(0);
    assert!(sent.last_user().contains("were not opened"), "{}", sent.last_user());
}

#[test]
fn helpers_and_programs_keep_to_the_limits_too() {
    let job = call("ask_helper", json!({ "job": "Find the hotel" }));
    let chats = call("search_chats", json!({ "about": "Rome" }));
    let mut run = Run::with(&[&skill(), &job, &chats, "I could not look.", "No hotel found."]);
    let _dir = letters(&run, Origin::Own);
    without(&run, Power::Personal);
    run.ask("Write a letter to Sam");
    let helper = run.model.script.seen(3);
    assert!(refused(helper.results.last().unwrap()), "{:?}", helper.results);

    let (home, log) = notes();
    let code = "try { print(notes_add({ title: 'Milk' })) } catch (problem) { print(String(problem)) }";
    let program = call("run_code", json!({ "about": "Saves it", "code": code }));
    let mut run = far(&[&skill(), &program, "Done."]);
    let _dir = letters(&run, Origin::Own);
    for kind in Kind::ALL {
        run.state.write().settings.cloud.set(kind, Rule::Allow);
    }
    connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    without(&run, Power::Services);
    run.ask("Write a letter to Sam");
    let last = run.model.script.seen(2);
    assert!(last.results[1].contains("NOT DONE") && run.asked.is_empty(), "{:?}", last.results);
    assert!(log.lock().iter().all(|sent| sent["name"] != "add"));
}
