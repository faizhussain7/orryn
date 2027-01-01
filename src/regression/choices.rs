use serde_json::json;

use super::Run;
use super::turns::call;
use crate::access::Access;
use crate::agent::{Answer, StepKind, first};
use crate::testutil::TempDir;

fn question(text: &str) -> String {
    call("ask_user", json!({ "question": text, "choices": ["The blue one", "The red one", "Both"] }))
}

fn result(run: &Run, at: usize) -> String {
    run.model.script.seen(at).results.last().unwrap().clone()
}

#[test]
fn the_choice_that_was_pressed_reaches_the_model() {
    let mut run = Run::with(&[&question("Which folder?"), "The red one it is."]);
    run.answers = vec![Answer::Pick(1)];
    assert_eq!(run.ask("Tidy my folder"), "The red one it is.");
    assert_eq!(run.asked[0].choices, ["The blue one", "The red one", "Both"]);
    assert!(result(&run, 1).contains("The user chose: The red one"));
    let steps = &run.chat.messages[1].steps;
    assert!(steps.iter().any(|step| step.kind == StepKind::Asked && step.label == "Which folder?"));
}

#[test]
fn leaving_it_to_orryn_lets_the_model_pick() {
    let mut run = Run::with(&[&question("Which folder?"), "I took the blue one."]);
    run.answers = vec![Answer::Yes];
    run.ask("Tidy my folder");
    assert!(result(&run, 1).contains("leaves it to you"));
}

#[test]
fn words_typed_at_a_question_are_the_answer() {
    let mut run = Run::with(&[&question("Which folder?"), "The green one then."]);
    run.say("Tidy my folder");
    run.until(|run| run.chat.messages.last().is_some_and(|reply| reply.ask.is_some()));
    run.say("The green one");
    assert_eq!(run.finish(), "The green one then.");
    let last = run.model.script.seen(run.model.script.calls() - 1);
    assert!(last.last_user().contains("The green one"), "{}", last.last_user());
}

#[test]
fn a_reply_asks_three_times_at_most() {
    let asks: Vec<String> = (1..=4).map(|at| question(&format!("Question {at}?"))).collect();
    let mut run = Run::with(&[&asks[0], &asks[1], &asks[2], &asks[3], "Done."]);
    run.answers = vec![Answer::Pick(0); 4];
    run.ask("Tidy my folder");
    assert_eq!(run.asked.len(), 3);
    assert!(result(&run, 4).contains("NOT ASKED"));
}

struct Job {
    run: Run,
    folder: TempDir,
}

impl Job {
    fn new(replies: impl FnOnce(&str, &str) -> Vec<String>) -> Self {
        let folder = TempDir::new();
        let make = call("run_command", json!({ "command": format!("mkdir '{}'", folder.path().join("made").display()) }));
        let plan = plan(&["Make the folder", "Say so"], 0);
        let replies = replies(&make, &plan);
        let run = Run::with(&replies.iter().map(String::as_str).collect::<Vec<_>>());
        run.state.write().settings.access = Access::Run;
        run.state.write().settings.plan_first = true;
        Self { run, folder }
    }

    fn made(&self) -> bool {
        self.folder.path().join("made").exists()
    }
}

fn plan(steps: &[&str], done: usize) -> String {
    call("plan", json!({ "steps": steps, "done": done }))
}

#[test]
fn nothing_changes_before_the_plan_is_agreed() {
    let mut job = Job::new(|make, plan| vec![make.into(), plan.into(), make.into(), "The folder is there.".into()]);
    job.run.answers = vec![Answer::Yes];
    assert_eq!(job.run.ask("Make a folder"), "The folder is there.");
    assert!(result(&job.run, 1).contains("wants to see the plan before anything changes"), "{}", result(&job.run, 1));
    assert_eq!(job.run.asked.len(), 1);
    assert_eq!(job.run.asked[0].title, first::TITLE);
    assert_eq!(job.run.asked[0].text, "1. Make the folder\n2. Say so");
    assert!(result(&job.run, 2).contains("agreed to this plan"));
    assert!(job.made());
}

#[test]
fn a_plan_that_is_only_told_is_shown_with_a_start_button() {
    let told = format!("Here is what I would do:\n{}", "1. Make the folder, then look at it again.\n".repeat(25));
    let mut job = Job::new(|make, plan| vec![told, plan.into(), make.into(), "The folder is there.".into()]);
    job.run.model.script.judge(&[true]);
    job.run.answers = vec![Answer::Yes];
    assert_eq!(job.run.ask("Make a folder"), "The folder is there.");
    assert_eq!(job.run.asked.len(), 1);
    assert!(job.made());
}

#[test]
fn a_plan_that_is_not_agreed_changes_nothing_and_the_next_words_plan_again() {
    let mut job = Job::new(|make, plan| {
        vec![plan.into(), "What should be different?".into(), make.into(), "I will wait.".into()]
    });
    job.run.state.write().settings.plan_first = false;
    job.run.answers = vec![Answer::No];
    assert_eq!(job.run.ask("/plan make a folder"), "What should be different?");
    assert!(result(&job.run, 1).contains("NOT AGREED"));
    job.run.ask("Call it something else");
    assert!(result(&job.run, 3).contains("wants to see the plan before anything changes"));
    assert!(!job.made());
}

#[test]
fn a_plan_changed_in_the_users_words_is_shown_again() {
    let other = plan(&["Make the folder only"], 0);
    let mut job = Job::new(|make, plan| vec![plan.into(), other, make.into(), "Made.".into()]);
    job.run.say("Make a folder");
    job.run.until(|run| run.chat.messages.last().is_some_and(|reply| reply.ask.is_some()));
    job.run.say("Leave out the last step");
    job.run.until(|run| run.chat.messages.last().and_then(|reply| reply.ask.as_ref()).is_some_and(|ask| ask.text == "1. Make the folder only"));
    job.run.answers = vec![Answer::Yes];
    assert_eq!(job.run.finish(), "Made.");
    assert_eq!(job.run.asked.last().unwrap().text, "1. Make the folder only");
    assert!(job.made());
}

#[test]
fn looking_needs_no_plan() {
    let look = call("run_command", json!({ "command": "ls /usr" }));
    let mut run = Run::with(&[&look, "There is a lib folder."]);
    run.state.write().settings.access = Access::Run;
    run.state.write().settings.plan_first = true;
    assert_eq!(run.ask("What is in /usr?"), "There is a lib folder.");
    assert!(run.asked.is_empty() && !result(&run, 1).contains("NOT DONE"));
}
