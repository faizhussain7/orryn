use super::Run;
use crate::projects::File;

fn filed(replies: &[&str], files: &[(&str, &str)]) -> Run {
    let mut run = Run::with(replies);
    run.state.write().change_project("Work", |project| {
        project.instruct("Answer in Spanish");
        for (name, text) in files {
            project.add(File::new(name, text)).unwrap();
        }
    });
    run.chat.project = Some("Work".into());
    run
}

#[test]
fn a_new_chat_in_a_project_follows_its_instructions_and_knows_its_files() {
    let mut run = filed(&["Son dos semanas.", "Sí."], &[("plan.txt", "The launch takes two weeks.")]);
    run.ask("How long does the launch take?");
    let seen = run.model.script.seen(0);
    assert!(seen.context.contains("Answer in Spanish") && seen.context.contains("\"Work\""), "{}", seen.context);
    assert!(seen.last_user().contains("two weeks") && seen.last_user().contains("plan.txt"));
    let state = run.state.read();
    assert_eq!(state.sessions[0].folder.as_deref(), Some("Work"));
    drop(state);
    run.ask("Are you sure?");
    assert!(run.model.script.seen(1).last_user().contains("two weeks"));
}

#[test]
fn a_chat_outside_the_project_sees_nothing_of_it() {
    let mut run = filed(&["Hello.", "Hello."], &[("plan.txt", "The launch takes two weeks.")]);
    run.chat.project = None;
    run.ask("How long does the launch take?");
    let seen = run.model.script.seen(0);
    assert!(!seen.context.contains("Spanish") && !seen.last_user().contains("two weeks"));
    let id = run.chat.session_id.clone();
    run.state.write().file_session(&id, Some("work"));
    run.ask("And now?");
    assert!(run.model.script.seen(1).context.contains("Answer in Spanish"));
}

#[test]
fn a_file_that_does_not_fit_is_named_and_can_be_opened() {
    let long = "Plain words about nothing in particular.\n".repeat(2_000);
    let read = "<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"team.txt\"}}</tool_call>";
    let mut run = filed(&[read, "Ana y Ravi."], &[("rent.txt", &format!("The rent is 900.\n{long}")), ("team.txt", "Ana and Ravi")]);
    run.ask("How much is the rent?");
    let script = &run.model.script;
    let first = script.seen(0);
    assert!(first.last_user().contains("The rent is 900") && first.last_user().contains("\"team.txt\""));
    assert!(!first.last_user().contains("Ravi"));
    assert!(script.seen(1).results[0].contains("Ana and Ravi"), "{:?}", script.seen(1).results);
}

#[test]
fn renaming_and_removing_a_project_takes_its_chats_along() {
    let run = filed(&[], &[("plan.txt", "Two weeks")]);
    let mut state = run.state.write();
    state.upsert_session(crate::state::ChatSession { id: "a".into(), folder: Some("Work".into()), ..Default::default() });
    assert_eq!(state.change_folder("Work", Some("Spring launch")).as_deref(), Some("Spring launch"));
    assert_eq!(state.sessions[0].folder.as_deref(), Some("Spring launch"));
    assert!(state.project("Work").is_none() && state.project("Spring launch").unwrap().files.len() == 1);
    assert_eq!(state.add_project("spring LAUNCH").as_deref(), Some("Spring launch"));
    assert_eq!(state.projects.len(), 1);
    state.add_project("Travel");
    assert_eq!(state.change_folder("Travel", Some("Spring launch")).as_deref(), Some("Spring launch"));
    assert_eq!((state.projects.len(), state.folders()), (1, vec!["Spring launch".to_string()]));
    state.change_folder("Spring launch", None);
    assert!(state.projects.is_empty() && state.sessions[0].folder.is_none() && state.sessions.len() == 1);
}
