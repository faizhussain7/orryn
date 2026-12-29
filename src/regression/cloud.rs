use super::Run;
use crate::agent::Answer;
use crate::cloud::{Account, Kind, Model, Service, model_id};
use crate::mcp::Rule;

const CHATS: &str = "<tool_call>{\"name\":\"search_chats\",\"arguments\":{\"about\":\"Rome hotel\"}}</tool_call>";

fn at(mut run: Run, service: Service, base: &str) -> Run {
    let mut account = Account::new(service, base, "key");
    account.models = vec![Model { id: "big".into(), name: "Big".into(), tools: true, sees: true, ..Model::default() }];
    let id = model_id(&account.id, "big");
    {
        let mut state = run.state.write();
        state.add_cloud(account);
        state.use_model(id);
    }
    run.answers.clear();
    run
}

pub(super) fn far(replies: &[&str]) -> Run {
    at(Run::with(replies), Service::OpenRouter, "")
}

pub(super) fn everything(run: &Run) -> String {
    let seen = run.model.script.seen.lock().unwrap();
    seen.iter().map(|one| format!("{} {:?} {:?}\n", one.context, one.users, one.results)).collect()
}

fn remember(run: &Run, fact: &str) {
    run.state.write().add_memory(fact).unwrap();
}

#[test]
fn memories_are_asked_about_once_in_a_chat() {
    let mut run = far(&["Hello.", "Again."]);
    remember(&run, "My cat is Miso");
    run.answers = vec![Answer::Yes];
    run.state.write().settings.cloud.set(Kind::Files, Rule::Off);
    run.ask("Hi");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    assert_eq!(run.asked[0].title, "Send this to the cloud?");
    assert!(run.asked[0].note.as_ref().unwrap().contains("Big runs at OpenRouter"));
    assert_eq!(run.state.read().settings.cloud.get(Kind::Memories), Rule::Allow);
    run.ask("Hi again");
    assert_eq!(run.asked.len(), 1);
    assert!(run.model.script.seen(1).context.contains("Miso"));
}

#[test]
fn a_no_keeps_memories_here_for_the_whole_chat() {
    let mut run = far(&["Hello.", "Again."]);
    remember(&run, "My cat is Miso");
    run.answers = vec![Answer::No, Answer::No];
    run.ask("Hi");
    run.ask("What is my cat called?");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    assert!(!everything(&run).contains("Miso"), "{}", everything(&run));
}

#[test]
fn a_file_that_was_not_allowed_never_leaves() {
    let mut run = far(&["I cannot see the file."]);
    run.chat.attachment = Some(("lease.txt".into(), "The rent is 900 a month.".into()));
    run.answers = vec![Answer::No];
    run.ask("What is the rent?");
    assert_eq!(run.asked[0].text, "lease.txt");
    let sent = everything(&run);
    assert!(!sent.contains("900") && !sent.contains("lease.txt") && sent.contains("did not allow"), "{sent}");
}

#[test]
fn the_files_of_a_project_stay_here_after_a_no_and_it_is_asked_once() {
    let mut run = far(&["I cannot see them.", "Still not."]);
    run.state.write().change_project("Home", |project| {
        project.instruct("Be brief");
        project.add(crate::projects::File::new("lease.txt", "The rent is 900 a month.")).unwrap();
    });
    run.chat.project = Some("Home".into());
    run.answers = vec![Answer::No, Answer::No];
    run.ask("What is the rent?");
    run.ask("Please look again");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    let sent = everything(&run);
    assert!(!sent.contains("900") && sent.contains("Be brief") && sent.contains("did not allow"), "{sent}");
}

#[test]
fn a_tool_that_reads_private_things_waits_for_a_yes() {
    let mut run = far(&[CHATS, "I could not look."]);
    run.answers = vec![Answer::No];
    run.ask("Which hotel did we pick?");
    assert_eq!(run.asked.len(), 1);
    assert!(run.model.script.seen(1).results[0].contains("did not allow"));
}

#[test]
fn what_a_local_model_answered_is_not_passed_on_without_a_yes() {
    let mut run = Run::with(&["The code is 4711.", "I do not know it."]);
    run.ask("Remind me of the door code");
    let mut run = at(run, Service::OpenRouter, "");
    run.answers = vec![Answer::No];
    run.ask("What was it?");
    assert_eq!(run.asked.len(), 1, "{:?}", run.asked);
    let last = run.model.script.seen(1);
    assert_eq!(last.users.len(), 1, "{:?}", last.users);
    assert!(!last.users[0].contains("door code"));
}

#[test]
fn what_was_read_aloud_or_printed_waits_for_a_yes() {
    let mut run = far(&["All right."]);
    run.answers = vec![Answer::No];
    run.hear("How long will it last?", Some("Battery at 31%"));
    assert!(!everything(&run).contains("31%"), "{}", everything(&run));
    let mut run = far(&["Never said."]);
    run.answers = vec![Answer::No];
    let answer = run.ask(&format!("{}\nsecret-token", crate::tools::RAN)).to_string();
    assert_eq!((answer.as_str(), run.model.script.calls()), ("Nothing was sent.", 0));
}

#[test]
fn the_settings_answer_for_the_user() {
    let mut run = far(&["Hello."]);
    remember(&run, "My cat is Miso");
    run.state.write().settings.cloud.set(Kind::Memories, Rule::Off);
    run.ask("Hi");
    assert!(run.asked.is_empty() && !everything(&run).contains("Miso"));
    let mut run = far(&["Hello."]);
    remember(&run, "My cat is Miso");
    run.state.write().settings.cloud.set(Kind::Memories, Rule::Allow);
    run.ask("Hi");
    assert!(run.asked.is_empty() && everything(&run).contains("Miso"));
}

#[test]
fn nothing_is_asked_when_nothing_leaves() {
    let mut run = Run::with(&["Hello."]);
    remember(&run, "My cat is Miso");
    run.ask("Hi");
    assert!(everything(&run).contains("Miso"));
    let mut run = at(Run::with(&["Hello."]), Service::Other, "http://127.0.0.1:11434/v1");
    remember(&run, "My cat is Miso");
    run.ask("Hi");
    assert!(run.asked.is_empty() && everything(&run).contains("Miso"));
}

#[test]
fn work_in_the_background_never_uses_the_cloud() {
    let run = far(&[]);
    let state = std::sync::Arc::new(parking_lot::RwLock::new(crate::state::OrrynState::ephemeral()));
    std::mem::swap(&mut *state.write(), &mut *run.state.write());
    assert!(state.read().in_cloud().is_some());
    assert!(!crate::llm::build_quiet_engine(&state).ready());
    let id = state.read().settings.active_model.clone().map(crate::llm::Route::Chosen);
    assert!(crate::llm::build_engine(&state, id.as_ref(), None, false).label().ends_with("cloud"));
}

#[test]
fn a_cloud_reply_carries_its_mark_and_is_not_judged() {
    let mut run = far(&["I will open Mail now."]);
    run.ask("Open Mail");
    let tag = run.chat.messages.last().unwrap().model_tag.clone().unwrap();
    assert!(crate::cloud::was_cloud(&tag), "{tag}");
    assert_eq!(*run.model.script.checks.lock().unwrap(), 0);
}
