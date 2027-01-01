use serde_json::{Value, json};

use super::Run;
use crate::access::Access;
use crate::bench;
use crate::chat::Chat;

struct Cleared(String);

impl Drop for Cleared {
    fn drop(&mut self) {
        bench::clear(&self.0);
    }
}

fn call(name: &str, args: Value) -> String {
    format!("<tool_call>{}</tool_call>", json!({ "name": name, "arguments": args }))
}

fn save(path: &str, text: &str) -> String {
    call("write_file", json!({ "path": path, "text": text }))
}

#[test]
fn notes_and_drafts_need_no_question_and_are_there_the_next_time() {
    let notes = save("@bench/notes.md", "Found: the lease ends in May. Tried: the old address, which failed.");
    let mut run = Run::with(&[&notes, &save("@bench/drafts/letter.txt", "Dear landlord"), "Saved.", "In May."]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.state.write().settings.access = Access::Ask;
    run.ask("Look into my lease");
    assert!(run.asked.is_empty());
    assert!(run.chat.messages.last().unwrap().blocks.is_empty());
    run.ask("When does it end?");
    let question = run.model.script.seen(3).users.last().unwrap().clone();
    assert!(question.contains("lease ends in May") && question.contains("drafts/"), "{question}");
    run.chat = Chat::restore(&run.state);
    run.chat.new_session(&run.state);
    run.model.script.say(&["Hello."]);
    run.ask("Hi");
    let question = run.model.script.seen(4).users.last().unwrap().clone();
    assert!(!question.contains("lease"), "{question}");
}

#[test]
fn with_plan_first_the_bench_can_be_used_before_the_plan() {
    let mut run = Run::with(&[&save("@bench/notes.md", "The tickets are in Downloads"), "Nothing has to change."]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.state.write().settings.plan_first = true;
    run.ask("Where are my tickets?");
    let result = run.model.script.seen(1).results[0].clone();
    assert!(result.contains("Saved @bench/notes.md"), "{result}");
}

#[test]
fn a_web_page_is_read_with_its_code() {
    let page = "<html><style>h1 { color: red }</style><h1>Bakery</h1></html>";
    let mut run = Run::with(&[&save("@bench/site/index.html", page), &call("read_file", json!({ "path": "@bench/site/index.html" })), "Read."]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.ask("Make the heading blue");
    let read = run.model.script.seen(2).results.last().unwrap().clone();
    assert!(read.contains(page), "{read}");
}

#[cfg(unix)]
#[test]
fn a_command_that_goes_to_its_own_folder_again_still_runs() {
    let again = |command: &str| call("run_command", json!({ "command": command, "folder": "@bench/site" }));
    let mut run = Run::with(&[
        &save("@bench/site/a.txt", "forty one pages"),
        &again("cd @bench/site && cat a.txt"),
        &again("cd \"@bench/site\" && cat a.txt && mkdir -p next"),
        &again("cd next && pwd"),
        "Done.",
    ]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.state.write().settings.access = Access::Full;
    run.ask("Count the pages");
    let told = |at: usize| run.model.script.seen(at).results.last().unwrap().clone();
    assert!(told(2).contains("forty one pages") && told(3).contains("forty one pages"), "{}\n{}", told(2), told(3));
    assert!(told(4).contains("site/next"), "{}", told(4));
}

#[cfg(unix)]
#[test]
fn a_command_works_with_the_files_of_the_bench() {
    let command = |command: &str, folder: &str| call("run_command", json!({ "command": command, "folder": folder }));
    let mut run = Run::with(&[
        &save("@bench/a.txt", "three words here"),
        &command("wc -w < a.txt > count.txt", "@bench"),
        &command("cat @bench/count.txt; pwd", "@bench"),
        "Three.",
    ]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.state.write().settings.access = Access::Run;
    run.ask("How many words?");
    let result = run.model.script.seen(3).results.last().unwrap().clone();
    assert!(result.contains('3') && result.contains("\n@bench\n"), "{result}");
    assert!(run.asked.is_empty());
}

#[test]
fn a_copy_that_is_not_there_is_said_so_without_a_question() {
    let copy = call("workbench", json!({ "do": "copy", "folder": "orryn-no-such-folder-93" }));
    let keep = call("workbench", json!({ "do": "keep", "folder": "orryn-no-such-folder-93" }));
    let mut run = Run::with(&[&copy, &keep, "There is no such folder."]);
    let _cleared = Cleared(run.chat.session_id.clone());
    run.ask("Try it in a copy");
    let results = run.model.script.seen(2).results.clone();
    assert!(results[1].contains("no longer in the Workbench"), "{results:?}");
    assert!(run.asked.is_empty());
}
