use super::Run;

#[test]
fn a_plain_question_gets_the_models_words() {
    let mut run = Run::with(&["Canberra."]);
    let answer = run.ask("What is the capital of Australia?").to_string();
    assert!(answer.contains("Canberra"), "{answer}");
    assert_eq!(run.model.script.calls(), 1);
}

#[test]
fn a_page_request_starts_from_a_working_page_and_a_bad_page_is_sent_back_once() {
    let bad = "```html\n<!doctype html><html><head><title>Todo</title></head><body><ul id=\"l\"></ul><script>localStorage.setItem('a','b')</script></body></html>\n```";
    let good = "```html\n<!doctype html><html><head><title>Todo</title></head><body><input id=\"t\"><button id=\"add\">Add</button><ul id=\"l\"></ul><script>document.getElementById('add').onclick=()=>{const li=document.createElement('li');li.textContent=document.getElementById('t').value;document.getElementById('l').append(li)}</script></body></html>\n```";
    let mut run = Run::with(&[bad, good]);
    let answer = run.ask("Make a to-do list I can add to and tick off").to_string();
    assert_eq!(run.model.script.calls(), 2, "{answer}");
    assert!(run.model.script.seen(0).last_user().contains("Start from this working page"));
    assert!(run.model.script.seen(1).last_user().to_lowercase().contains("localstorage"));
    assert!(answer.contains("id=\"add\"") && !answer.contains("localStorage"), "{answer}");
}

#[test]
fn a_timer_starts_from_a_page_that_already_has_pause() {
    let mut run = Run::with(&["```html\n<!doctype html><html><body><button>Start</button><button>Pause</button><button>Reset</button></body></html>\n```"]);
    run.ask("Make a countdown timer with start, pause and reset");
    let first = run.model.script.seen(0);
    assert!(first.last_user().contains("id=\"pause\""), "{}", first.last_user());
}

#[test]
fn writing_a_page_offers_only_the_reading_tools() {
    let mut run = Run::with(&["```html\n<!doctype html><html><body><p>Hi</p></body></html>\n```"]);
    run.ask("Make a page that says hi");
    let tools = run.model.script.seen(0).tools;
    let allowed = ["browse", "device_info", "list_events", "find_contacts"];
    assert!(tools.iter().all(|tool| allowed.contains(&tool.as_str())), "{tools:?}");
}

fn long_page() -> String {
    let rows: String = (0..45).map(|n| format!("<p>Row {n}</p>\n")).collect();
    format!("```html\n<!doctype html><html><head><title>Hello</title></head><body>\n<h1>Hello</h1>\n{rows}</body></html>\n```")
}

#[test]
fn a_tool_call_runs_and_the_result_reaches_the_model() {
    let mut run = Run::with(&[
        "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"battery\"}}</tool_call>",
        "Your battery is fine.",
    ]);
    let answer = run.ask("What is my battery level?").to_string();
    assert!(answer.contains("Your battery is fine"), "{answer}");
    assert_eq!(run.model.script.calls(), 2);
    assert!(!run.model.script.seen(1).results.is_empty());
    assert!(run.chat.messages.last().unwrap().steps.iter().any(|step| step.work()));
}

#[test]
fn a_damaged_tool_call_is_still_run() {
    let mut run = Run::with(&[
        "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"battery\",},}</tool_call>",
        "All good.",
    ]);
    let answer = run.ask("What is my battery level?").to_string();
    assert!(answer.contains("All good"), "{answer}");
    assert!(!run.model.script.seen(1).results.is_empty());
}

#[test]
fn a_blank_answer_after_a_tool_never_leaves_the_user_with_nothing() {
    let mut run = Run::with(&[
        "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"battery\"}}</tool_call>",
        "",
        "It is charging.",
    ]);
    let answer = run.ask("What is my battery level?").to_string();
    assert!(!answer.trim().is_empty(), "the answer came back empty");
    assert!(run.model.script.calls() >= 2);
}

#[test]
fn asking_for_a_change_edits_the_last_page_instead_of_writing_a_new_one() {
    let edit = "I changed the heading.\n```edit\n<<<<<<< FIND\n<h1>Hello</h1>\n=======\n<h1>Goodbye</h1>\n>>>>>>> END\n```";
    let mut run = Run::with(&[&long_page(), edit]);
    run.ask("Make a page that says hello");
    let answer = run.ask("Change the heading to Goodbye").to_string();
    assert!(answer.contains("<h1>Goodbye</h1>"), "{answer}");
    assert!(!answer.contains("<h1>Hello</h1>"), "{answer}");
}

#[test]
fn a_change_that_does_not_match_leaves_the_page_and_says_so() {
    let edit = "Done.\n```edit\n<<<<<<< FIND\n<h2>Nothing like this</h2>\n=======\n<h2>X</h2>\n>>>>>>> END\n```";
    let mut run = Run::with(&[&long_page(), edit, edit, edit]);
    run.ask("Make a page that says hello");
    let answer = run.ask("Change the heading to Goodbye").to_string();
    assert!(!answer.contains("<h2>X</h2>"), "{answer}");
}

#[test]
fn the_model_is_never_called_for_an_empty_prompt() {
    let mut run = Run::with(&["unused"]);
    assert!(!run.chat.send("   ", &run.state, std::sync::Arc::new(|| {})));
    assert_eq!(run.model.script.calls(), 0);
}

#[test]
fn a_second_question_in_a_chat_sees_the_first() {
    let mut run = Run::with(&["Zig is a language.", "It was made by Andrew Kelley."]);
    run.ask("What is Zig?");
    run.ask("Who made it?");
    let users = run.model.script.seen(1).users;
    assert!(users.iter().any(|text| text.contains("What is Zig?")), "{users:?}");
}
