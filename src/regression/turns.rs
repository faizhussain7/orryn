use std::sync::Arc;

use super::Run;
use crate::llm::Shape;
use crate::screen::show;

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
    let (first, last) = (run.model.script.seen(0), run.model.script.seen(2));
    assert_eq!(last.shape, Shape::Words);
    assert!(last.tools == first.tools && last.context == first.context, "the model has to read everything again");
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

const BATTERY: &str = "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"storage\"}}</tool_call>";

#[test]
fn an_answer_is_written_again_the_way_the_user_wants_and_both_stay() {
    let mut run = Run::with(&["The lease ends in June and the deposit is 1,350 euros.", "June, 1,350 euros."]);
    run.ask("What is in my lease?");
    assert_eq!(run.change(crate::chat::Change::Shorter), "June, 1,350 euros.");
    let asked = run.model.script.seen(1).last_user().to_string();
    assert!(asked.contains("What is in my lease?") && asked.contains("the deposit is 1,350 euros") && asked.contains("a third of its length"), "{asked}");
    let reply = run.chat.messages.last().unwrap().id;
    assert_eq!(run.chat.version(reply).map(|(_, all)| all), Some(2));
    assert_eq!(run.chat.messages.iter().filter(|message| message.user).count(), 1);
}

#[test]
fn a_reminder_after_a_tool_result_is_not_a_new_user_message() {
    let mut run = Run::with(&[BATTERY, "Now I check the rest.", BATTERY, "You have room."]);
    run.model.script.judge(&[true]);
    run.ask("How much storage do I have left?");
    let first = run.model.script.seen(1);
    let last = run.model.script.seen(2);
    assert_eq!(last.users.len(), first.users.len(), "{:?}", last.users);
    assert!(last.results.last().unwrap().contains("has not been done yet"), "{:?}", last.results);
}

#[test]
fn a_model_that_goes_in_circles_is_told_to_sum_up() {
    let mut run = Run::with(&[BATTERY, BATTERY, BATTERY, BATTERY, "You have room."]);
    assert_eq!(run.ask("How much storage do I have left?"), "You have room.");
    let last = run.model.script.seen(4);
    assert_eq!(last.shape, Shape::Words);
    assert!(last.results.last().unwrap().contains("No more steps"), "{:?}", last.results);
}

#[test]
fn a_reply_that_only_announces_a_step_is_followed_by_the_step() {
    for said in ["I am opening it now. Please wait.", "Lo estoy abriendo ahora.", "मैं अभी खोल रहा हूँ।"] {
        let mut run = Run::with(&[said, BATTERY, "You have room."]);
        run.model.script.judge(&[true]);
        let answer = run.ask("Check my storage yourself").to_string();
        assert_eq!(answer, "You have room.");
        assert_eq!(run.model.script.seen(0).shape, Shape::Free);
        assert_eq!(run.model.script.seen(1).shape, Shape::Call, "{said}");
        assert_eq!(run.model.script.seen(2).shape, Shape::Free);
    }
}

#[test]
fn an_answer_that_needs_no_step_is_left_alone() {
    let mut run = Run::with(&["Canberra."]);
    assert_eq!(run.ask("What is the capital of Australia?"), "Canberra.");
    assert_eq!(run.model.script.calls(), 1);
    assert_eq!(*run.model.script.checks.lock().unwrap(), 1);
}

#[test]
fn a_claim_of_work_that_never_happened_is_corrected() {
    let mut run = Run::with(&["I installed it."; 4]);
    run.model.script.judge(&[true; 4]);
    let answer = run.ask("Install Alfred").to_string();
    assert!(answer.contains("Nothing was done on this device"), "{answer}");
    assert_eq!(run.model.script.calls(), 3);
}

#[test]
fn a_long_claim_of_work_that_never_happened_is_corrected_too() {
    let claim = format!("The routine is set. {}", "It looks at the folder and tells you what is new. ".repeat(20));
    let mut run = Run::with(&[&claim, BATTERY, "Now it is done."]);
    run.model.script.judge(&[true]);
    assert_eq!(run.ask("Tell me when something new lands in my Downloads folder"), "Now it is done.");
    assert_eq!(run.model.script.calls(), 3);
}

#[test]
fn a_follow_up_question_still_has_the_facts_from_the_last_tool() {
    let mut run = Run::with(&[BATTERY, "You have room.", "Enough."]);
    run.ask("How much storage do I have left?");
    let found = run.model.script.seen(1).results.last().unwrap().clone();
    run.ask("Is that enough for a film?");
    let told = run.model.script.seen(2).results.last().unwrap().clone();
    assert!(told.contains("It gave: ") && told.len() < 500, "{found}\n---\n{told}");
}

#[test]
fn private_results_are_not_repeated_in_a_later_reply() {
    use crate::tools::may_repeat;
    use serde_json::json;
    assert!(may_repeat("device_info", &json!({ "about": "battery" })));
    for (tool, args) in [
        ("device_info", json!({ "about": "clipboard" })),
        ("find_contacts", json!({ "name": "Sara" })),
        ("read_file", json!({ "path": "a.txt" })),
        ("run_command", json!({ "command": "ls" })),
        ("browse", json!({ "target": "wikipedia.org" })),
        ("find_pictures", json!({ "about": "red panda" })),
    ] {
        assert!(!may_repeat(tool, &args), "{tool}");
    }
}

#[test]
fn the_opening_prompt_is_the_same_for_every_question() {
    let mut run = Run::with(&["One.", "Two.", "Three."]);
    run.ask("Say hi");
    run.ask("Quiz me on capitals");
    run.ask("Compare tea vs coffee");
    let seen = [0, 1, 2].map(|at| run.model.script.seen(at));
    assert!(seen.iter().all(|one| one.context == seen[0].context && one.tools == seen[0].tools));
    assert!(seen[1].last_user().contains("choose q1"));
    assert!(seen[0].context.contains(&chrono::Local::now().format("%-d %B %Y").to_string()), "{}", seen[0].context);
}

#[test]
fn a_spoken_turn_asks_for_a_short_answer_and_brings_its_facts() {
    let mut run = Run::with(&["You have a dentist visit at 3."]);
    let answer = run.hear("what is on my calendar today", Some("15:00 Dentist")).to_string();
    assert!(answer.contains("dentist"), "{answer}");
    let last = run.model.script.seen(0).last_user().to_string();
    assert!(last.contains(crate::agent::SPOKEN) && last.contains("15:00 Dentist"), "{last}");
}

#[test]
fn a_spoken_answer_is_in_the_language_that_was_heard() {
    for (heard, code, unsure, wanted) in [
        ("what can you do", "en", false, "Answer in English."),
        ("wrkan ydu", "en", true, "Answer in English."),
        ("आज मौसम कैसा है", "hi", false, "Answer in Hindi, in Devanagari"),
        ("آج موسم کیسا ہے", "ur", false, "Answer in Urdu."),
        ("raconte-moi une blague", "fr", false, "Answer in French."),
    ] {
        let mut run = Run::with(&["Okay."]);
        run.hear_in(heard, None, code, unsure);
        let last = run.model.script.seen(0).last_user().to_string();
        assert!(last.contains(wanted), "{last}");
        assert_eq!(last.contains("by their sound"), unsure, "{last}");
        assert!(code != "en" || !last.contains("Urdu") && !last.contains("Hindi"), "{last}");
    }
}

#[test]
fn a_translated_turn_is_only_the_sentence_with_no_tools_or_history() {
    let mut run = Run::with(&["Sure.", "¿Dónde está la estación?"]);
    run.ask("Remember that I like tea");
    let spoken = crate::agent::Spoken {
        language: "es".into(),
        from: Some("English".into()),
        ..Default::default()
    };
    assert!(run.chat.send_spoken("where is the station", spoken, &run.state, Arc::new(|| {})).is_some());
    run.finish();
    let seen = run.model.script.seen(1);
    assert!(seen.tools.is_empty() && seen.context.is_empty(), "{:?} {}", seen.tools, seen.context);
    assert_eq!(seen.users.len(), 1, "{:?}", seen.users);
    assert!(seen.last_user().starts_with("Translate this from English to Spanish."), "{}", seen.last_user());
    assert!(seen.last_user().ends_with("where is the station"), "{}", seen.last_user());
}

#[test]
fn a_locked_phone_gets_no_memories_and_no_device_tools() {
    let mut run = Run::with(&["Hello.", "Hello."]);
    let _ = run.state.write().add_memory("My door code is 4411");
    run.ask("what is on my calendar");
    let open = run.model.script.seen(0);
    assert!(open.context.contains("4411") && open.tools.iter().any(|tool| tool == "list_events"));
    run.chat.guest = true;
    run.ask("what is on my calendar");
    let locked = run.model.script.seen(1);
    assert!(!locked.context.contains("4411"), "{}", locked.context);
    assert!(!locked.tools.iter().any(|tool| tool == "list_events"), "{:?}", locked.tools);
}

pub(super) fn call(name: &str, arguments: serde_json::Value) -> String {
    format!("<tool_call>{}</tool_call>", serde_json::json!({ "name": name, "arguments": arguments }))
}

pub(super) fn at_the_desk(replies: &[&str], answers: usize) -> (super::stage::Stage, Run) {
    let stage = super::stage::Stage::set();
    let mut run = Run::with(replies);
    let mut state = run.state.write();
    state.settings.web_search = true;
    state.settings.access = crate::access::Access::Ask;
    drop(state);
    run.answers = vec![crate::agent::Answer::Yes; answers];
    (stage, run)
}

#[test]
fn a_site_opens_in_the_browser_the_user_named_and_nowhere_else() {
    let open = call("use_app", serde_json::json!({ "app": "Chrome", "task": "open the site", "link": "facebook.com" }));
    let (stage, mut run) = at_the_desk(&[&open, "Facebook is open in your Chrome."], 4);
    run.ask("No, open facebook.com in my Chrome, not yours");
    let did = stage.took();
    assert!(did.contains(&"Google Chrome went to: https://facebook.com".to_string()), "{did:?}");
    assert!(!did.iter().any(|one| one.starts_with("orryn's browser")), "{did:?}");
}

#[test]
fn naming_a_site_opens_nothing_until_the_model_decides() {
    let (stage, mut run) = at_the_desk(&["It is a social network."], 0);
    assert_eq!(run.ask("What is facebook.com?"), "It is a social network.");
    assert!(stage.took().is_empty());
}

#[test]
fn a_browser_says_where_it_is_and_how_to_go_elsewhere() {
    let first = call("use_app", serde_json::json!({ "app": "browser", "task": "read it", "link": "wikipedia.org" }));
    let again = call("use_app", serde_json::json!({ "app": "Chrome", "task": "type the mail on the Facebook page" }));
    let (_stage, mut run) = at_the_desk(&[&first, &again, "Done."], 6);
    run.ask("Open wikipedia.org in my browser, then type my mail on Facebook");
    let results = run.model.script.seen(2).results;
    let last = results.last().unwrap();
    assert!(last.contains("It is on wikipedia.org now") && last.contains("use_app again with link"), "{last}");
}

#[test]
fn a_terminal_opens_but_is_never_typed_in() {
    let open = call("use_app", serde_json::json!({ "app": "Terminal", "task": "find the newest file" }));
    let (stage, mut run) = at_the_desk(&[&open, "Terminal is open."], 1);
    run.ask("Open my terminal and find something");
    let result = run.model.script.seen(1).results.last().unwrap().clone();
    assert!(result.contains("run_command"), "{result}");
    assert_eq!(stage.took(), ["Terminal came to the front"]);
}

#[test]
fn saying_it_cannot_after_earlier_work_is_sent_back() {
    let open = call("use_app", serde_json::json!({ "app": "Chrome", "task": "open the site", "link": "facebook.com" }));
    let (_stage, mut run) = at_the_desk(&[&open, "I cannot control your Chrome.", "Facebook is open."], 4);
    run.model.script.judge(&[true, false]);
    assert_eq!(run.ask("Open facebook.com in my Chrome"), "Facebook is open.");
}

#[test]
fn work_in_the_users_browser_never_slips_into_orryns_own() {
    let open = call("use_app", serde_json::json!({ "app": "Chrome", "task": "type the mail", "link": "facebook.com" }));
    let wrong = call("browser", serde_json::json!({ "action": "extract", "item": "1" }));
    let again = call("browse", serde_json::json!({ "target": "https://www.facebook.com" }));
    let right = call("control", serde_json::json!({ "steps": ["type 5 'hussain@example.com'"] }));
    let (stage, mut run) = at_the_desk(&[&open, &wrong, &again, &right, "The mail is typed."], 6);
    run.ask("In my Chrome go to facebook.com and type hussain@example.com");
    for turn in [2, 3] {
        let result = run.model.script.seen(turn).results.last().unwrap().clone();
        assert!(result.contains("Google Chrome") && result.contains("control"), "{result}");
    }
    let did = stage.took();
    assert!(did.contains(&"Google Chrome typed: hussain@example.com".to_string()), "{did:?}");
    assert!(!did.iter().any(|one| one.starts_with("orryn's browser")), "{did:?}");
}

static SIGHTS: parking_lot::Mutex<Vec<show::Shown>> = parking_lot::Mutex::new(Vec::new());

#[test]
fn the_user_sees_each_step_in_another_app_and_answers_beside_the_button() {
    let open = call("use_app", serde_json::json!({ "app": "WhatsApp", "task": "send Sara Khan: I am late" }));
    let send = call("control", serde_json::json!({ "steps": ["type 3 'I am late'", "tap 4"] }));
    let (_stage, mut run) = at_the_desk(&[&open, &send, "It was sent to Sara. She has it now."], 6);
    show::painted_by(|| SIGHTS.lock().push(show::view().0));
    SIGHTS.lock().clear();
    run.ask("Open WhatsApp and send Sara Khan that I am late");
    let sights = std::mem::take(&mut *SIGHTS.lock());
    let from = sights.iter().position(|one| one.title.starts_with("Opening")).unwrap_or_default();
    let sights = &sights[from..];
    let at = |what: &dyn Fn(&show::Shown) -> bool| sights.iter().position(what).unwrap_or_else(|| panic!("{sights:#?}"));
    let typing = at(&|one| one.title.starts_with("Typing") && one.away);
    let asks = at(&|one| one.card.as_ref().is_some_and(|card| card.title == "Press “Send” in WhatsApp?" && card.text.contains("Typed: I am late") && card.beside == Some([144.0, 90.0, 288.0, 36.0])));
    let pressing = at(&|one| one.card.is_none() && one.title.contains("“Send”"));
    let done = at(&|one| one.mode == show::Mode::Done);
    assert!(typing < asks && asks < done && pressing < done, "{typing} {asks} {pressing} {done}");
    assert_eq!((sights[done].title.as_str(), sights[done].sub.as_str()), ("It was sent to Sara", "She has it now."));
    assert!(!sights.iter().any(|one| one.mode == show::Mode::Yours));
}

#[test]
fn a_screenshot_is_taken_shown_and_saved() {
    let shot = call("screenshot", serde_json::json!({}));
    let (stage, mut run) = at_the_desk(&[&shot, "Here is your screenshot."], 2);
    assert_eq!(run.ask("Take a screenshot"), "Here is your screenshot.");
    let did = stage.took();
    assert_eq!(did, ["pictured: the screen", "a picture was saved"]);
    let result = run.model.script.seen(1).results.last().unwrap().clone();
    assert!(result.contains("Pictures/Screenshots/Screenshot 2") && result.contains("the user sees it"), "{result}");
    let shown = &run.chat.messages.last().unwrap().blocks;
    let pictures = shown.iter().filter(|block| matches!(block, crate::genui::UiBlock::Gallery { items, .. } if items.len() == 1));
    assert_eq!(pictures.count(), 1, "{shown:?}");
}

#[test]
fn a_screenshot_is_handed_to_an_app_and_sending_it_still_needs_a_yes() {
    let shot = call("screenshot", serde_json::json!({ "send_to": "WhatsApp" }));
    let send = call("control", serde_json::json!({ "steps": ["tap 4"] }));
    let (stage, mut run) = at_the_desk(&[&shot, &send, "Sara has the screenshot."], 6);
    assert_eq!(run.ask("Take a screenshot and send it to Sara Khan on WhatsApp"), "Sara has the screenshot.");
    let did = stage.took();
    let at = |what: &str| did.iter().position(|one| one.starts_with(what)).unwrap_or_else(|| panic!("{what}: {did:?}"));
    assert!(at("pictured") < at("a picture was saved") && at("a picture was saved") < at("handed over: /Screenshot"), "{did:?}");
    assert!(at("handed over") < at("WhatsApp pressed: Send"), "{did:?}");
    assert!(run.asked.iter().any(|ask| ask.text.contains("“Send”") || ask.title.contains("Send")), "{:?}", run.asked);
}

#[test]
fn the_music_is_paused_and_a_silent_player_is_not_called_a_success() {
    let music = |value: &str| call("change_setting", serde_json::json!({ "setting": "music", "value": value }));
    let (stage, mut run) = at_the_desk(&[&music("pause"), "Paused.", &music("play"), "No player is open."], 2);
    assert_eq!(run.ask("Pause the music"), "Paused.");
    assert_eq!(run.ask("Play the music again"), "No player is open.");
    assert_eq!(stage.took(), ["music set to pause", "music set to play"]);
    let result = |turn: usize| run.model.script.seen(turn).results.last().unwrap().clone();
    assert!(result(1).contains("The music is paused"), "{}", result(1));
    assert!(result(3).contains("No music player answered"), "{}", result(3));
}

#[test]
fn a_model_that_says_it_cannot_take_a_screenshot_is_sent_back_to_the_tool() {
    let shot = call("screenshot", serde_json::json!({}));
    let (stage, mut run) = at_the_desk(&["I cannot take screenshots.", &shot, "Here it is."], 2);
    run.model.script.judge(&[true, false]);
    assert_eq!(run.ask("Take a screenshot of my screen"), "Here it is.");
    assert!(stage.took().contains(&"a picture was saved".to_string()));
}

#[test]
fn an_answer_from_memory_is_sent_back_when_the_request_needs_a_tool() {
    let open = call("use_app", serde_json::json!({ "app": "Chrome", "task": "open the site", "link": "facebook.com" }));
    let (_stage, mut run) = at_the_desk(&["Facebook is a social network.", &open, "Facebook is open."], 4);
    run.model.script.judge(&[false, false, false]);
    assert_eq!(run.ask("Open facebook.com in my Chrome"), "Facebook is open.");
}

#[test]
fn a_wrong_field_number_is_answered_with_the_right_ones() {
    let open = call("use_app", serde_json::json!({ "app": "WhatsApp", "task": "send Sara Khan: I am late" }));
    let wrong = call("control", serde_json::json!({ "steps": ["type 9 'I am late'"] }));
    let right = call("control", serde_json::json!({ "steps": ["type 3 'I am late'"] }));
    let (stage, mut run) = at_the_desk(&[&open, &wrong, &right, "It is typed."], 6);
    run.ask("Open WhatsApp and type to Sara Khan that I am late");
    let result = run.model.script.seen(2).results.last().unwrap().clone();
    assert!(result.contains("no item 9") && result.contains("3 “Message”"), "{result}");
    assert!(stage.took().contains(&"WhatsApp typed: I am late".to_string()));
}

fn notes_open() -> String {
    call("use_app", serde_json::json!({ "app": "Notes", "task": "put the note in WhatsApp" }))
}

fn dragged(step: &str) -> String {
    call("control", serde_json::json!({ "steps": [step] }))
}

#[test]
fn something_is_dragged_into_another_app_after_a_yes() {
    let lost = dragged("drag 1 to 'Archive' in WhatsApp");
    let right = dragged("drag 1 to 'Message' in WhatsApp");
    let (stage, mut run) = at_the_desk(&[&notes_open(), &lost, &right, "The note is in WhatsApp."], 6);
    run.ask("Open Notes and drag the note into my WhatsApp message");
    let result = |turn: usize| run.model.script.seen(turn).results.last().unwrap().clone();
    assert!(result(2).contains("Archive") && result(2).contains("WhatsApp"), "{}", result(2));
    assert!(result(3).contains("dropped in WhatsApp") && result(3).contains("WhatsApp shows this now"), "{}", result(3));
    let did = stage.took();
    assert_eq!(did.iter().filter(|one| one.contains("dragged")).count(), 1, "{did:?}");
    assert!(run.asked.iter().any(|ask| ask.text.contains("“New” from Notes to “Message” in WhatsApp")), "{:?}", run.asked);
}

#[test]
fn nothing_is_dragged_into_another_app_after_a_no() {
    let right = dragged("drag 1 to 'Message' in WhatsApp");
    let (stage, mut run) = at_the_desk(&[&notes_open(), &right, "I did not do it."], 1);
    run.answers.push(crate::agent::Answer::No);
    run.ask("Open Notes and drag the note into my WhatsApp message");
    assert!(!stage.took().iter().any(|one| one.contains("dragged")));
}

#[test]
fn nothing_is_ever_dragged_into_an_app_orryn_leaves_alone() {
    let refused = dragged("drag 1 to window in Terminal");
    let (stage, mut run) = at_the_desk(&[&notes_open(), &refused, "I cannot do that."], 6);
    run.ask("Open Notes and drag the note into the terminal");
    assert!(!stage.took().iter().any(|one| one.contains("dragged")));
}

#[test]
fn a_long_task_goes_on_for_as_long_as_it_gets_somewhere() {
    let rooms = 100;
    let steps: Vec<String> =
        (0..rooms).map(|n| call("save_memory", serde_json::json!({ "fact": format!("Room {n} is painted") }))).collect();
    let mut replies: Vec<&str> = steps.iter().map(String::as_str).collect();
    replies.push("All the rooms are written down.");
    let mut run = Run::with(&replies);
    let answer = run.ask("Write down every painted room, one by one").to_string();
    assert!(answer.contains("All the rooms"), "{answer}");
    assert_eq!(run.model.script.calls(), rooms + 1);
}

#[test]
fn a_model_that_goes_in_circles_is_still_stopped() {
    let ways = ["battery", "storage"].map(|about| call("device_info", serde_json::json!({ "about": about })));
    let replies: Vec<&str> = (0..60).map(|at| ways[at % 2].as_str()).collect();
    let mut run = Run::with(&replies);
    run.ask("How is my computer doing?");
    assert!(run.model.script.calls() < 20, "{}", run.model.script.calls());
}
