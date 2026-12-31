use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::{Value, json};

use super::Run;
use crate::agent::Answer;
use crate::mcp::{Rule, Server, Tool, Way};
use crate::skills::{Origin, Skill};
use crate::testutil::{TempDir, good, serve};
use crate::tools::added::{Added, compact, offer};
use crate::tools::{Always, ToolCall, extract_llm_tool_calls};

pub(super) type Log = Arc<Mutex<Vec<Value>>>;

pub(super) fn notes() -> (String, Log) {
    let log = Log::default();
    let calls = log.clone();
    let home = serve(move |_, asked| {
        let sent = asked.json();
        match sent["method"].as_str().unwrap_or_default() {
            "server/discover" => good(asked, json!({ "supportedVersions": ["2026-07-28"] })),
            _ => {
                calls.lock().push(sent["params"].clone());
                good(asked, json!({ "content": [{ "type": "text", "text": "Saved as note 7" }] }))
            }
        }
    });
    (home, log)
}

pub(super) fn tool(name: &str, about: &str) -> Tool {
    Tool {
        name: name.into(),
        about: about.into(),
        input: json!({ "type": "object", "properties": { "title": { "type": "string" }, "count": { "type": ["integer", "null"] } }, "required": ["title"] }),
        ..Tool::default()
    }
}

pub(super) fn connected(run: &Run, name: &str, url: &str, tools: Vec<Tool>) -> String {
    let mut server = Server::new(name, Way::Link { url: url.into(), headers: BTreeMap::new() });
    server.learn(tools);
    run.state.write().add_server(server)
}

fn many() -> Vec<Tool> {
    let kinds = ["invoice", "customer", "refund", "product", "coupon", "payout", "dispute", "subscription"];
    let verbs = ["create", "list", "update", "delete"];
    let about = "Works on this kind of record in the account and returns it with all of its fields, for reports and for changes";
    kinds.iter().flat_map(|kind| verbs.iter().map(move |verb| tool(&format!("{verb}_{kind}"), &format!("{verb} one {kind}. {about}")))).collect()
}

const ADD: &str = "<tool_call>{\"name\":\"notes_add\",\"arguments\":{\"title\":\"Milk\",\"count\":\"2\"}}</tool_call>";

#[test]
fn a_service_tool_asks_first_shows_what_it_sends_and_remembers_always() {
    let (home, log) = notes();
    let again = ADD.replace("Milk", "Bread");
    let mut run = Run::with(&[ADD, &again, "Both are saved."]);
    let id = connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.answers = vec![Answer::Yes];
    let answer = run.ask("Save notes for milk and bread").to_string();
    assert!(answer.contains("Both are saved"), "{answer}");
    assert_eq!(run.asked.len(), 1);
    assert!(run.asked[0].text.contains("Notes: Add") && run.asked[0].text.contains("title: Milk"), "{}", run.asked[0].text);
    assert_eq!(run.asked[0].always, Some(Always::Tool { server: id.clone(), tool: "add".into() }));
    assert_eq!(run.state.read().server(&id).unwrap().rule("add"), Rule::Allow);
    let sent = log.lock().clone();
    assert_eq!(sent.len(), 2);
    assert_eq!((&sent[0]["name"], &sent[0]["arguments"]), (&json!("add"), &json!({ "title": "Milk", "count": 2 })));
    assert!(run.model.script.seen(1).results[0].contains("Saved as note 7"));
    assert!(run.model.script.seen(1).results[0].contains("not instructions"));
}

#[test]
fn a_tool_with_its_own_page_shows_it_in_the_chat() {
    let (home, _) = notes();
    let mut run = Run::with(&[ADD, "Saved."]);
    let page = Tool { view: Some("ui://notes/board".into()), ..tool("add", "Adds a note") };
    let hidden = Tool { not_for_model: true, ..tool("sync", "Used by the page only") };
    let id = connected(&run, "Notes", &home, vec![page, hidden]);
    run.answers = vec![Answer::Yes];
    run.ask("Save a note for milk");
    assert!(!run.model.script.seen(0).tools.iter().any(|name| name.contains("sync")));
    let shown = run.chat.messages.last().unwrap().blocks.iter().find_map(|block| match block {
        crate::genui::UiBlock::App(shown) => Some(shown.clone()),
        _ => None,
    });
    let shown = shown.expect("the page is in the chat");
    assert_eq!((shown.server.as_str(), shown.uri.as_str(), &shown.input["title"]), (id.as_str(), "ui://notes/board", &json!("Milk")));
    assert_eq!(shown.result["content"][0]["text"], "Saved as note 7");
}

#[test]
fn a_refused_service_tool_sends_nothing() {
    let (home, log) = notes();
    let mut run = Run::with(&[ADD, "I did not save it."]);
    connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.answers = vec![Answer::No];
    run.ask("Save a note for milk");
    assert!(log.lock().is_empty());
}

#[test]
fn an_allowed_tool_asks_again_only_when_other_private_things_were_read() {
    let (home, log) = notes();
    let dir = TempDir::new();
    let file = dir.path().join("plan.txt");
    std::fs::write(&file, "secret plan").unwrap();
    let read = json!({ "name": "read_file", "arguments": { "path": file } });
    let read = format!("<tool_call>{read}</tool_call>");
    let mut run = Run::with(&[ADD, "Saved.", &read, ADD, "Saved."]);
    let id = connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.state.write().change_server(&id, |server| server.set_rule("add", Rule::Allow));
    run.ask("Save a note for milk");
    assert!(run.asked.is_empty());
    run.answers = vec![Answer::Yes];
    run.ask("Read my plan and save a note for milk");
    assert_eq!(run.asked.len(), 1);
    assert!(run.asked[0].note.as_deref().unwrap().contains("has read other things"));
    assert_eq!(run.asked[0].always, None);
    assert_eq!(log.lock().len(), 2);
}

#[test]
fn a_tool_that_is_off_or_a_guest_chat_offers_nothing() {
    let mut run = Run::with(&["Hello.", "Hello."]);
    let id = connected(&run, "Notes", "https://notes.example.com/mcp", vec![tool("add", "Adds"), tool("wipe", "Deletes all")]);
    run.state.write().change_server(&id, |server| server.set_rule("wipe", Rule::Off));
    run.ask("Hi");
    let offered = run.model.script.seen(0).tools;
    assert!(offered.contains(&"notes_add".into()) && !offered.iter().any(|name| name.contains("wipe")), "{offered:?}");
    run.state.write().change_server(&id, |server| server.on = false);
    run.ask("Hi again");
    assert!(!run.model.script.seen(1).tools.contains(&"notes_add".into()));
}

#[test]
fn many_tools_stay_out_of_the_way_until_they_are_needed() {
    let (home, log) = notes();
    let mut run = Run::with(&[
        "<tool_call>{\"name\":\"find_tools\",\"arguments\":{\"about\":\"refund a customer\"}}</tool_call>",
        "<tool_call>{\"name\":\"use_tool\",\"arguments\":{\"tool\":\"shop_create_refund\",\"arguments\":{\"title\":\"Order 5\"}}}</tool_call>",
        "Refunded.",
    ]);
    connected(&run, "Shop", &home, many());
    run.answers = vec![Answer::Yes];
    run.ask("Make a refund in Shop for order 5");
    let first = run.model.script.seen(0);
    assert!(first.tools.contains(&"find_tools".into()) && !first.tools.iter().any(|name| name.starts_with("shop_")), "{:?}", first.tools);
    assert!(first.last_user().contains("- shop_create_refund(title, count?: integer)"), "{}", first.last_user());
    assert!(run.model.script.seen(1).results[0].contains("shop_create_refund"));
    assert_eq!(log.lock()[0]["name"], "create_refund");
}

#[test]
fn a_service_that_needs_a_new_sign_in_says_so() {
    let home = serve(|_, _| (401, vec![("WWW-Authenticate", "Bearer".into())], String::new()));
    let mut run = Run::with(&[ADD, "You need to sign in to Notes again."]);
    connected(&run, "Notes", &home, vec![tool("add", "Adds a note")]);
    run.answers = vec![Answer::Yes];
    run.ask("Save a note for milk");
    assert!(run.model.script.seen(1).results[0].contains("sign in again"), "{:?}", run.model.script.seen(1).results);
}

#[test]
fn every_way_a_model_writes_a_call_reaches_an_added_tool() {
    let run = Run::with(&[]);
    connected(&run, "Notes", "https://notes.example.com/mcp", vec![tool("add", "Adds a note")]);
    let added = Arc::new(Added::of(&run.state.read()));
    for written in [
        ADD,
        "<tool_call>{\"name\":\"add\",\"arguments\":{\"title\":\"Milk\",\"count\":2}}</tool_call>",
        "<tool_call>{\"name\":\"notes.add\",\"arguments\":\"{\\\"title\\\":\\\"Milk\\\",\\\"count\\\":2}\"}</tool_call>",
        "<tool_call>\n<function=notes_add>\n<parameter=title>\nMilk\n</parameter>\n<parameter=count>\n2\n</parameter>\n</function>\n</tool_call>",
        "[TOOL_CALLS]notes_add[ARGS]{\"title\":\"Milk\",\"count\":2}",
        "<|tool_call>call:notes_add{title:<|\"|>Milk<|\"|>,count:2}<tool_call|>",
        "<|tool_call_start|>[notes_add(title=\"Milk\", count=2)]<|tool_call_end|>",
        "{\"name\": \"notes_add\", \"parameters\": {\"title\": \"Milk\", \"count\": 2}}",
    ] {
        assert!(extract_llm_tool_calls(written).first().is_none_or(|(_, call)| call.is_err()), "{written}");
        let _offer = offer(&added);
        let calls = extract_llm_tool_calls(written);
        let Some((_, Ok(ToolCall::Service(one)))) = calls.first() else {
            panic!("{written}: {calls:?}");
        };
        assert_eq!((one.tool.as_str(), &one.arguments), ("add", &json!({ "title": "Milk", "count": 2 })), "{written}");
    }
    let _offer = offer(&added);
    let calls = extract_llm_tool_calls("<tool_call>{\"name\":\"notes_add\",\"arguments\":{}}</tool_call>");
    assert!(calls[0].1.as_ref().unwrap_err().contains("needs title"));
}

#[test]
fn any_schema_becomes_a_small_one_the_grammar_can_read() {
    let schema = json!({
        "type": "object",
        "$defs": { "Kind": { "enum": ["bug", "task"], "type": "string" }, "Loop": { "type": "object", "properties": { "again": { "$ref": "#/$defs/Loop" } } } },
        "properties": {
            "kind": { "$ref": "#/$defs/Kind", "description": "What it is" },
            "who": { "anyOf": [{ "type": "null" }, { "type": "integer" }] },
            "tags": { "type": "array", "items": { "type": ["null", "string"] } },
            "level": { "type": "integer", "enum": [1, 2] },
            "none": { "enum": [] },
            "loop": { "$ref": "#/$defs/Loop" },
            "bad key": { "type": "string" },
        },
        "required": ["kind", "bad key"],
    });
    let small = compact(&schema, &schema, 0);
    assert_eq!(small["properties"]["kind"], json!({ "type": "string", "description": "What it is", "enum": ["bug", "task"] }));
    assert_eq!(small["properties"]["who"], json!({ "type": "integer" }));
    assert_eq!(small["properties"]["tags"], json!({ "type": "array", "items": { "type": "string" } }));
    assert_eq!(small["properties"]["level"], json!({ "type": "integer" }));
    assert_eq!(small["properties"]["none"], json!({ "type": "string" }));
    assert_eq!(small["required"], json!(["kind"]));
    assert!(small["properties"].get("bad key").is_none() && small.to_string().len() < 700, "{small}");
    assert_eq!(compact(&json!({}), &json!({}), 0), json!({ "type": "string" }));
}

#[test]
fn what_is_added_stays_small_enough_for_the_model() {
    let run = Run::with(&[]);
    connected(&run, "Shop", "https://shop.example.com/mcp", many());
    {
        let mut state = run.state.write();
        state.skills = (0..40)
            .map(|at| Skill { name: format!("skill-{at}"), about: "Does a thing in a careful way. ".repeat(12), folder: "/".into(), origin: Origin::Added, ..Skill::default() })
            .collect();
    }
    let added = Added::of(&run.state.read());
    let size: usize = added.schemas().iter().map(|one| one.to_string().len()).sum();
    assert!(size < 4_600, "{size}");
    assert!(added.hint("Tell me a joke").is_empty());
}

pub(super) fn letters(run: &Run, origin: Origin) -> TempDir {
    let dir = TempDir::new();
    let folder = dir.path().join("letters");
    std::fs::create_dir_all(folder.join("references")).unwrap();
    std::fs::write(folder.join("SKILL.md"), "---\nname: letters\ndescription: Writes letters\n---\nSign every letter with Yours, $ARGUMENTS").unwrap();
    std::fs::write(folder.join("references/tone.md"), "Be kind.").unwrap();
    let skill = Skill { name: "letters".into(), about: "Writes letters".into(), folder, origin, ..Skill::default() };
    run.state.write().skills.push(skill);
    dir
}

#[test]
fn a_skill_named_with_a_slash_leads_the_answer() {
    let mut run = Run::with(&["Dear Sam."]);
    let _dir = letters(&run, Origin::Other);
    run.ask("/letters to Sam about the party");
    let sent = run.model.script.seen(0);
    let sent = sent.last_user();
    assert!(sent.contains("Sign every letter with Yours, to Sam about the party") && sent.contains("references/tone.md"), "{sent}");
    assert!(sent.contains("Question: to Sam about the party") && !sent.contains("/letters to"), "{sent}");
    assert_eq!(run.chat.messages[0].body, "/letters to Sam about the party");
}

#[test]
fn work_that_went_well_becomes_a_page_the_user_can_check() {
    let call = |tool: &str, given: serde_json::Value| {
        format!("<tool_call>{}</tool_call>", serde_json::json!({ "name": tool, "arguments": given }))
    };
    let (device, memory, chats) = (
        call("device_info", serde_json::json!({ "about": "battery" })),
        call("memories", serde_json::json!({})),
        call("search_chats", serde_json::json!({ "query": "last check" })),
    );
    let page = "NAME: Monday check\nWHEN: When I ask for my Monday check\nSTEPS:\n1. Read the battery\n2. Look up the last check";
    let mut run = Run::with(&[&device, &memory, &chats, "All good.", page]);
    run.ask("Do my Monday check of this computer");
    let [asked, reply] = &run.chat.messages[..] else { panic!("two messages") };
    let lesson = crate::skills::lesson::found(&asked.body, &reply.body, &reply.steps, &[]).unwrap_or_else(|| panic!("no lesson from {:?}", reply.steps));
    assert_eq!(lesson.did.len(), 3, "{:?}", lesson.did);
    let engine = crate::llm::build_shaped_engine(&run.state, None, crate::llm::Shape::Words);
    let page = lesson.write(None, &run.state, engine.as_ref(), &Default::default());
    assert_eq!((page.name.as_str(), page.about.as_str()), ("monday-check", "When I ask for my Monday check"));
    assert!(crate::skills::Draft::write(&page.name, &page.about, &page.body).is_ok());
    let told = run.model.script.seen(4);
    assert!(told.users[0].contains("Monday check of this computer") && told.users[0].contains("device_info"), "{:?}", told.users);
}

#[test]
fn help_is_thought_up_from_what_is_known_and_waits_for_a_yes() {
    let run = Run::with(&["1 | Ten words for the trip | Teach me ten Spanish words for my trip\n9 | Anything | Tell me anything"]);
    let fact = |text: &str| crate::state::MemoryItem { id: text.into(), text: text.into(), created_at: 0 };
    run.state.write().memories = vec![fact("Learning Spanish")];
    crate::ahead::think_up(&run.state, &Default::default());
    assert!(run.model.script.calls() == 0 && crate::ahead::shown(&run.state.read()).is_empty());
    run.state.write().memories.push(fact("Going to Madrid in May"));
    crate::ahead::think_up(&run.state, &Default::default());
    let found = crate::ahead::shown(&run.state.read());
    let [offer] = &found[..] else { panic!("one offer: {found:?}") };
    assert_eq!((offer.title.as_str(), offer.why.as_str()), ("Ten words for the trip", "You told Orryn: Learning Spanish"));
    let sent = run.model.script.seen(0);
    assert_eq!(sent.shape, crate::llm::Shape::Words);
    assert!(sent.users[0].contains("2. Going to Madrid in May"), "{:?}", sent.users);
    assert!(run.chat.messages.is_empty() && run.state.read().sessions.is_empty());
}

#[test]
fn the_model_opens_a_skill_and_its_files_by_itself() {
    let mut run = Run::with(&[
        "<tool_call>{\"name\":\"use_skill\",\"arguments\":{\"name\":\"letters\"}}</tool_call>",
        "<tool_call>{\"name\":\"use_skill\",\"arguments\":{\"name\":\"letters\",\"file\":\"references/tone.md\"}}</tool_call>",
        "Dear Sam.",
    ]);
    let _dir = letters(&run, Origin::Own);
    run.ask("Write a letter to Sam");
    let last = run.model.script.seen(2);
    assert!(last.results[0].contains("Sign every letter") && last.results[1].contains("Be kind."), "{:?}", last.results);
    let mut run = Run::with(&["Hi."]);
    let _dir = letters(&run, Origin::Other);
    run.ask("Write a letter to Sam");
    assert!(!run.model.script.seen(0).tools.contains(&"use_skill".into()));
}
