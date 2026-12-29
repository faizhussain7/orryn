use std::sync::Arc;

use super::{GIVE, Pair, TIME, WAIT, computer, phone};
use crate::agent::Answer;
use crate::cloud::{Account, Kind, Model, Service, model_id};
use crate::link::wire::Line;
use crate::link::{Asked, Told, key};
use crate::mcp::Rule;
use crate::regression::Run;

const LIST: &str = "<tool_call>{\"name\":\"list_folder\",\"arguments\":{\"path\":\"no such folder of orryn\"}}</tool_call>";

fn with_gemini(run: &Run) {
    let mut service = Account::new(Service::Gemini, "", "k");
    service.models = vec![Model { id: "flash".into(), name: "Gemini Flash".into(), context: 100_000, tools: true, ..Model::default() }];
    let id = model_id(&service.id, "flash");
    let mut state = run.state.write();
    state.add_cloud(service);
    state.settings.active_model = Some(id);
}

fn call(pair: &Pair) -> Line {
    let secret = key(&pair.account.key).unwrap();
    Line::call(pair.account.base.parse().unwrap(), Some(&secret)).ok().unwrap()
}

fn done(line: &Line) -> String {
    loop {
        match line.hear::<Told>(WAIT).unwrap().expect("the task never ended") {
            Told::Done(text) => return text,
            Told::Refused(problem) => panic!("{problem}"),
            _ => {}
        }
    }
}

#[test]
fn the_chosen_cloud_model_does_the_work_on_a_device_without_a_model() {
    let mut pair = computer(&[], true);
    let empty = Run::with(&[]);
    pair.computer.model = crate::llm::scripted::install(&empty.state, &[]);
    let mut phone = phone(&[GIVE, TIME, "It is noon there.", "Noon."], &[Answer::Yes], &pair.account);
    with_gemini(&phone);
    let answer = phone.ask("What time is it on my computer?").to_string();
    assert!(answer.contains("Noon."), "{answer}");
    assert_eq!(phone.model.script.calls(), 4);
    let state = pair.computer.state.read();
    let tag = state.sessions[0].messages.last().unwrap().model_tag.clone().unwrap();
    assert!(tag.contains("Gemini Flash") && crate::cloud::was_cloud(&tag), "{tag}");
}

#[test]
fn files_of_the_other_device_are_sent_to_the_cloud_only_after_a_yes_asked_once_in_each_chat() {
    let pair = computer(&["Never."], true);
    let script = [GIVE, LIST, "Nothing.", "Nothing there."];
    let twice: Vec<&str> = script.into_iter().chain(script).collect();
    let mut phone = phone(&twice, &[Answer::Yes, Answer::Yes], &pair.account);
    with_gemini(&phone);
    phone.ask("List that folder on my computer");
    let asked: Vec<String> = phone.asked.iter().map(|ask| format!("{} {}", ask.title, ask.note.clone().unwrap_or_default())).collect();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[0].starts_with("Send this to the cloud?"), "{asked:?}");
    assert!(asked[1].starts_with("Allow this on your other device?") && asked[1].contains("Send this to the cloud?"), "{asked:?}");
    phone.ask("List it on my computer again please");
    assert_eq!(phone.asked.len(), 2, "it asked again in the same chat");
    assert_eq!(pair.computer.model.script.calls(), 0);
}

#[test]
fn what_the_other_device_never_sends_stays_there() {
    let pair = computer(&["Never."], true);
    pair.computer.state.write().settings.cloud.set(Kind::Files, Rule::Off);
    let mut phone = phone(&[GIVE, LIST, "Not allowed.", "It was not allowed."], &[Answer::Yes], &pair.account);
    with_gemini(&phone);
    phone.ask("List that folder on my computer");
    let told = &phone.model.script.seen(2).results[0];
    assert!(told.contains("NOT DONE"), "{told}");
}

#[test]
fn memories_of_the_other_device_are_not_sent_along() {
    let pair = computer(&["Never."], true);
    pair.computer.state.write().add_memory("The cat is called Miso").unwrap();
    let mut phone = phone(&[GIVE, "Done there.", "Done."], &[Answer::Yes], &pair.account);
    with_gemini(&phone);
    phone.ask("Do that on my computer");
    assert_eq!(phone.asked.len(), 1);
    assert!(!phone.model.script.seen(1).context.contains("Miso"));
}

#[test]
fn an_older_orryn_still_gets_its_task_done_by_the_model_there() {
    let pair = computer(&["It is noon there."], true);
    let line = call(&pair);
    line.say(&serde_json::json!({ "Work": { "job": "Say what time it is there" } })).unwrap();
    assert_eq!(done(&line), "It is noon there.");
    assert_eq!(pair.computer.model.script.calls(), 1);
}

#[test]
fn a_task_ends_when_the_device_that_thinks_for_it_is_gone() {
    let pair = computer(&["Never."], true);
    let line = call(&pair);
    let model = serde_json::json!({ "id": "", "name": "Big" });
    line.say(&serde_json::json!({ "Work": { "job": "Say hello", "loaned": { "chat": "c", "model": model } } })).unwrap();
    while !matches!(line.hear::<Told>(WAIT).unwrap().expect("it never asked for thoughts"), Told::Think(..)) {}
    drop(line);
    let state = pair.computer.state.clone();
    super::until("the task did not end", || {
        let state = state.read();
        let last = state.sessions.first().and_then(|chat| chat.messages.last());
        last.is_some_and(|reply| reply.unfinished.is_none() && reply.body.contains("connection to My phone broke"))
    });
    assert_eq!(pair.computer.model.script.calls(), 0);
}

#[test]
fn words_of_an_earlier_thought_are_left_out() {
    let pair = computer(&["Never."], true);
    let line = Arc::new(call(&pair));
    let model = serde_json::json!({ "id": "", "name": "Big" });
    line.say(&serde_json::json!({ "Work": { "job": "Say hello", "loaned": { "chat": "c", "model": model } } })).unwrap();
    let turn = loop {
        if let Told::Think(turn, _) = line.hear::<Told>(WAIT).unwrap().expect("it never asked for thoughts") {
            break turn;
        }
    };
    line.say(&Asked::Told(turn + 7, Told::Piece("Old words. ".into()))).unwrap();
    line.say(&Asked::Told(turn, Told::Piece("Hello there.".into()))).unwrap();
    line.say(&Asked::Told(turn, Told::Thought { stats: Default::default(), used: 0, size: 0 })).unwrap();
    assert_eq!(done(&line), "Hello there.");
}
