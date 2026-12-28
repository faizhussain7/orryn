use serde_json::json;

use super::Run;
use super::cloud::{everything, far};
use super::services::{connected, notes, tool};
use crate::agent::{AgentStep, Answer, StepKind, StepStatus};
use crate::cloud::Kind;
use crate::mcp::Rule;

fn program(code: &str) -> String {
    format!("<tool_call>{}</tool_call>", json!({ "name": "run_code", "arguments": { "about": "Saves the list", "code": code } }))
}

fn steps(run: &Run) -> &[AgentStep] {
    &run.chat.messages.last().unwrap().steps
}

fn part(run: &Run) -> &AgentStep {
    steps(run).iter().find(|step| step.kind == StepKind::Code).expect("a program step")
}

fn free(run: &Run) {
    for kind in Kind::ALL {
        run.state.write().settings.cloud.set(kind, Rule::Allow);
    }
}

#[test]
fn only_a_model_in_the_cloud_is_given_programs() {
    let mut here = Run::with(&["Hello."]);
    here.ask("Hi");
    assert!(!here.model.script.seen(0).tools.contains(&"run_code".to_string()));
    let mut away = far(&["Hello."]);
    away.ask("Hi");
    assert!(away.model.script.seen(0).tools.contains(&"run_code".to_string()));
    let mut here = Run::with(&[&program("print(1)"), "I cannot."]);
    here.ask("Add up");
    assert!(steps(&here).iter().all(|step| step.kind != StepKind::Code));
}

#[test]
fn one_program_uses_a_service_many_times_and_only_what_it_prints_goes_back() {
    let (home, log) = notes();
    let code = "let done = 0;\nfor (const title of ['Milk', 'Bread', 'Tea']) {\n  if (notes_add({ title }).includes('note')) done++;\n}\nprint(done, 'saved');";
    let mut run = far(&[&program(code), "All three are saved."]);
    free(&run);
    connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.answers = vec![Answer::All];
    run.ask("Save notes for milk, bread and tea");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    let titles: Vec<String> = log.lock().iter().map(|sent| sent["arguments"]["title"].to_string()).collect();
    assert_eq!(titles, ["\"Milk\"", "\"Bread\"", "\"Tea\""]);
    let back = run.model.script.seen(1);
    assert_eq!(back.results.len(), 1);
    assert!(back.results[0].contains("3 saved") && back.results[0].contains("not instructions") && !back.results[0].contains("note 7"), "{:?}", back.results);
    let shown = part(&run);
    assert_eq!((shown.status, shown.detail.as_deref()), (StepStatus::Done, Some("Saves the list")));
    assert!(shown.output.as_deref().unwrap().contains("notes_add({ title })") && shown.output.as_deref().unwrap().contains("3 saved"));
    assert_eq!(shown.call.as_ref().unwrap().tool, "run_code");
    assert_eq!(steps(&run).iter().filter(|step| step.inner).count(), 3);
}

#[test]
fn what_a_program_found_here_leaves_only_with_a_yes() {
    let code = "const found = search_chats({ about: 'Rome hotel' });\nprint(found);";
    for (answer, sent) in [(Answer::No, false), (Answer::Yes, true)] {
        let mut run = far(&["Noted.", &program(code), "Done."]);
        run.ask("Our Rome hotel is Artemide, remember that");
        run.chat.new_session(&run.state);
        run.state.write().settings.cloud.set(Kind::Memories, Rule::Allow);
        run.answers = vec![answer];
        run.ask("Which place did we pick?");
        assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
        assert_eq!(run.asked[0].text, "What a small program found on this device");
        let back = run.model.script.seen(2).results.concat();
        assert_eq!(back.contains("Artemide"), sent, "{back}");
        assert_eq!(back.contains("did not allow"), !sent, "{back}");
    }
}

#[test]
fn a_program_that_prints_nothing_private_still_asks_when_it_read_private_things() {
    let mut run = far(&[&program("search_chats('Rome'); print('ok')"), "Done."]);
    run.state.write().settings.cloud.set(Kind::Chats, Rule::Off);
    run.ask("Look");
    assert!(run.asked.is_empty());
    assert!(!everything(&run).contains("printed this"), "{}", everything(&run));
}

#[test]
fn a_no_reaches_the_program_as_an_error_and_is_not_asked_twice() {
    let (home, log) = notes();
    let code = "for (let n = 0; n < 3; n++) {\n  try { notes_add({ title: 'Milk' }) } catch (e) { print(e.message.slice(0, 8)) }\n}";
    let mut run = far(&[&program(code), "It was not saved."]);
    free(&run);
    connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.answers = vec![Answer::No, Answer::Yes, Answer::Yes];
    run.ask("Save a note for milk");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    assert!(log.lock().is_empty());
    assert_eq!(run.model.script.seen(1).results[0].matches("NOT DONE").count(), 3);
}

#[test]
fn a_program_cannot_drive_the_screen_or_start_other_helpers() {
    let code = "for (const [name, given] of [['use_app', { app: 'Mail' }], ['control', { steps: ['tap 1'] }], ['ask_helper', { job: 'x' }], ['run_code', { code: '1' }]]) {\n  try { tools[name](given); print(name, 'ran') } catch (e) { print(name, 'refused') }\n}";
    let mut run = far(&[&program(code), "Done."]);
    free(&run);
    run.ask("Try it");
    let back = run.model.script.seen(1).results[0].clone();
    assert!(back.matches("refused").count() == 4 && !back.contains("ran\n"), "{back}");
    assert!(run.asked.is_empty());
}

#[test]
fn a_command_in_a_program_is_asked_about_like_any_other() {
    let mut run = far(&[&program("run_command('mkdir /tmp/orryn-program-test')"), "It was not made."]);
    free(&run);
    run.answers = vec![Answer::No];
    run.ask("Make a folder");
    assert_eq!(run.asked[0].title, "Run this command?");
    assert!(!std::path::Path::new("/tmp/orryn-program-test").exists());
    let shown = part(&run);
    assert_eq!((shown.label.as_str(), shown.status), ("A small program stopped early", StepStatus::Failed));
    let back = run.model.script.seen(1).results[0].clone();
    assert!(back.contains("stopped early") && back.contains("NOT DONE"), "{back}");
}

#[test]
fn a_whole_attached_file_can_be_worked_through() {
    let rows: String = (1..=4_000).map(|n| format!("item {n},{}\n", n % 7)).collect();
    let mut run = far(&[&program("const rows = read_file({ path: 'stock.csv' }).trim().split('\\n');\nprint(rows.length, rows.reduce((sum, row) => sum + Number(row.split(',')[1]), 0));"), "Done."]);
    free(&run);
    run.chat.attachment = Some(("stock.csv".into(), rows));
    run.ask("What is the total?");
    let total: usize = (1..=4_000).map(|n| n % 7).sum();
    assert!(run.model.script.seen(1).results[0].contains(&format!("4000 {total}")), "{:?}", run.model.script.seen(1).results);
}
