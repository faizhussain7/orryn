use super::Run;
use crate::access::Access;
use crate::agent::Answer;

fn call(name: &str, args: &str) -> String {
    format!("<tool_call>{{\"name\":\"{name}\",\"arguments\":{args}}}</tool_call>")
}

fn free(replies: &[&str]) -> Run {
    let run = Run::with(replies);
    run.state.write().settings.access = Access::Run;
    run
}

fn number(result: &str) -> u64 {
    let after = result.split("as command ").nth(1).unwrap_or_else(|| panic!("no number in {result}"));
    after.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
}

#[cfg(unix)]
#[test]
fn a_command_goes_on_in_the_background_and_can_be_waited_for() {
    let start = call("run_command", r#"{"command":"echo begun; sleep 3; echo end$((1+1))","background":true}"#);
    let mut run = free(&[&start, "It is running."]);
    run.ask("Start the long job");
    let result = run.model.script.seen(1).results[0].clone();
    assert!(result.contains("running in the background") && result.contains("begun") && !result.contains("end2"), "{result}");
    let wait = call("command_output", &format!(r#"{{"command":{},"wait":30}}"#, number(&result)));
    run.model.script.say(&[&wait, "It has ended."]);
    run.ask("Is it done?");
    let result = run.model.script.seen(3).results.last().unwrap().clone();
    assert!(result.contains("finished") && result.contains("end2"), "{result}");
}

#[cfg(unix)]
#[test]
fn a_command_runs_in_the_folder_it_was_given() {
    let command = call("run_command", r#"{"command":"pwd","folder":"/usr/lib"}"#);
    let missing = call("run_command", r#"{"command":"pwd","folder":"/no/such/folder"}"#);
    let mut run = free(&[&command, &missing, "Done."]);
    run.ask("Where are you?");
    let script = &run.model.script;
    assert!(script.seen(1).results[0].contains("/usr/lib"), "{:?}", script.seen(1).results);
    assert!(script.seen(2).results[1].contains("nothing was run"), "{:?}", script.seen(2).results);
}

#[cfg(unix)]
#[test]
fn all_that_a_command_printed_can_be_read_in_parts() {
    let command = call("run_command", r#"{"command":"for i in $(seq 1 9000); do echo line $i of the log; done"}"#);
    let mut run = free(&[&command, "Done."]);
    run.ask("Print the log");
    let result = run.model.script.seen(1).results[0].clone();
    assert!(result.contains("command_output") && !result.contains("line 4500 of"), "{result}");
    let id = result.split("command_output with command ").nth(1).unwrap().split(' ').next().unwrap().to_string();
    let read = call("command_output", &format!(r#"{{"command":{id},"part":2}}"#));
    run.model.script.say(&[&read, "Read."]);
    run.ask("Read the next part");
    let part = run.model.script.seen(3).results.last().unwrap().clone();
    assert!(part.contains("part 2 of") && part.contains("line "), "{part}");
}

#[test]
fn a_command_number_that_does_not_exist_is_said_so() {
    let mut run = Run::with(&[&call("command_output", r#"{"command":987654}"#), "None."]);
    run.ask("How is that command doing?");
    let result = run.model.script.seen(1).results[0].clone();
    assert!(result.contains("There is no command 987654"), "{result}");
}

#[test]
fn a_change_to_a_file_that_is_not_there_changes_nothing_and_does_not_ask() {
    let edit = call("edit_file", r#"{"path":"orryn-no-such-file-93.txt","old":"a","new":"b"}"#);
    let mut run = Run::with(&[&edit, "It is not there."]);
    run.answers = vec![Answer::Yes];
    run.ask("Change a to b in that file");
    assert!(run.asked.is_empty());
    assert!(run.model.script.seen(1).results[0].contains("Nothing was changed"));
}
