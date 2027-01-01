use serde_json::{Value, json};

use crate::state::AppSettings;
use super::registry::{TOOLS, offered_here};
use super::{Check, Run, ToolCall, check_action, extract_llm_tool_calls, openai_tool_schemas};

fn sample(schema: &Value) -> Value {
    let mut args = serde_json::Map::new();
    let properties = schema["properties"].as_object().cloned().unwrap_or_default();
    for (name, spec) in properties {
        let value = match spec["type"].as_str() {
            Some("integer") => json!(1),
            Some("boolean") => json!(false),
            Some("array") => json!(["one", "two"]),
            _ => match spec["enum"].as_array().and_then(|list| list.first()) {
                Some(first) => first.clone(),
                None => json!("example"),
            },
        };
        args.insert(name, value);
    }
    Value::Object(args)
}

fn formats(name: &str, args: &Value) -> Vec<(&'static str, String)> {
    let call = json!({ "name": name, "arguments": args }).to_string();
    vec![
        ("tagged", format!("<tool_call>\n{call}\n</tool_call>")),
        ("fenced", format!("I will look.\n```json\n{call}\n```")),
        ("bare", call),
    ]
}

fn everything() -> Vec<Value> {
    openai_tool_schemas(true, true, true)
}

#[test]
fn every_tool_is_declared_once_with_a_usable_schema() {
    let mut seen = std::collections::HashSet::new();
    for spec in TOOLS {
        assert!(seen.insert(spec.name), "{} is declared twice", spec.name);
        assert!(!spec.description.trim().is_empty(), "{} has no description", spec.name);
        let schema = super::registry::tool_parameters_schema(spec.name);
        assert_eq!(schema["type"], "object", "{}", spec.name);
        let properties = schema["properties"].as_object().unwrap_or_else(|| panic!("{} has no properties", spec.name));
        for need in schema["required"].as_array().into_iter().flatten() {
            let need = need.as_str().unwrap();
            assert!(properties.contains_key(need), "{} requires {need}, which is not a property", spec.name);
        }
    }
}

#[test]
fn only_the_tools_that_work_here_are_offered() {
    for tool in everything() {
        let name = tool["function"]["name"].as_str().unwrap();
        assert!(TOOLS.iter().any(|spec| spec.name == name), "{name} is not declared");
        assert!(offered_here(name), "{name} is offered but does not work here");
    }
    assert!(openai_tool_schemas(false, false, true).is_empty());
    let web: Vec<String> = openai_tool_schemas(false, true, true)
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str().map(String::from))
        .collect();
    assert!(web.iter().any(|name| name == "browse"), "{web:?}");
    assert!(!web.iter().any(|name| name == "run_command" || name == "find_contacts"), "{web:?}");
}

#[test]
fn every_offered_tool_is_understood_in_every_written_format() {
    for tool in everything() {
        let name = tool["function"]["name"].as_str().unwrap().to_string();
        let args = sample(&tool["function"]["parameters"]);
        for (format, text) in formats(&name, &args) {
            let calls = extract_llm_tool_calls(&text);
            assert_eq!(calls.len(), 1, "{name} in {format} gave {} calls: {text}", calls.len());
            assert_eq!(calls[0].0.name, name, "{name} in {format}");
            if let Err(error) = &calls[0].1 {
                assert!(!error.to_lowercase().contains("unknown tool"), "{name} in {format}: {error}");
            }
        }
    }
}

#[test]
fn damaged_calls_for_every_tool_are_still_read() {
    for tool in everything() {
        let name = tool["function"]["name"].as_str().unwrap().to_string();
        let args = sample(&tool["function"]["parameters"]);
        let call = json!({ "name": name, "arguments": args }).to_string();
        let broken = [
            ("missing close brace", format!("<tool_call>{}</tool_call>", &call[..call.len() - 1])),
            ("trailing text", format!("<tool_call>{call}</tool_call>\nDone.")),
            ("spaces inside tags", format!("<tool_call>\n\n  {call}  \n\n</tool_call>")),
        ];
        for (what, text) in broken {
            let calls = extract_llm_tool_calls(&text);
            assert!(
                calls.first().is_some_and(|(record, _)| record.name == name),
                "{name} with {what} was not read: {text}"
            );
        }
    }
}

#[test]
fn every_browser_action_becomes_a_browser_call() {
    for action in crate::browse::ACTIONS {
        let text = format!(
            "<tool_call>{{\"name\":\"browser\",\"arguments\":{{\"action\":\"{action}\",\"item\":1,\"text\":\"x\"}}}}</tool_call>"
        );
        let calls = extract_llm_tool_calls(&text);
        assert_eq!(calls.len(), 1, "{action}");
        match &calls[0].1 {
            Ok(ToolCall::Browser { action: got, .. }) => assert_eq!(got, action),
            Ok(ToolCall::Browse { new_tab: true, .. }) => assert_eq!(*action, "tab_open"),
            other => panic!("{action} became {other:?}"),
        }
    }
}

fn steps(text: &str) -> String {
    match extract_llm_tool_calls(text).into_iter().next() {
        Some((_, Ok(ToolCall::Control { steps, .. }))) => {
            steps.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
        }
        other => panic!("{text} became {other:?}"),
    }
}

#[test]
fn every_way_of_asking_for_a_step_becomes_control() {
    let call = |name: &str, args: Value| format!("<tool_call>{}</tool_call>", json!({ "name": name, "arguments": args }));
    for (text, wanted) in [
        (call("control", json!({ "steps": ["open Notes", "tap 2"] })), "open Notes, tap 2"),
        (call("control", json!({ "steps": "open Notes; tap 2" })), "open Notes, tap 2"),
        (call("control", json!(["tap 2"])), "tap 2"),
        (call("tap", json!({ "item": 4 })), "tap 4"),
        (call("click", json!({ "x": 500, "y": 300 })), "tap at 500 300"),
        (call("type_text", json!({ "item": 3, "text": "it's me", "enter": true })), "type 3 'it's me' enter"),
        (call("press_key", json!({ "key": "enter" })), "key enter"),
        (call("scroll", json!({ "direction": "up" })), "scroll up"),
        (call("go_back", json!({})), "back"),
        ("<tool_call>control(steps=[\"tap 2\", \"type 3 'hi'\"])</tool_call>".into(), "tap 2, type 3 'hi'"),
        ("<|tool_call>call:control{steps:[<|\"|>tap 2<|\"|>]}<tool_call|>".into(), "tap 2"),
        ("<tool_call>{\"name\":\"control\",\"arguments\":{\"steps\":[\"tap 2\",\"tap 3\",\"ta".into(), "tap 2, tap 3"),
    ] {
        assert_eq!(steps(&text), wanted, "{text}");
    }
}

#[test]
fn steps_run_early_only_when_nothing_comes_before_them() {
    let start = "<tool_call>{\"name\":\"control\",\"arguments\":{\"steps\":[\"tap 1\", ";
    for text in [
        start.to_string(),
        "<tool_call>control(steps=[\"tap 1\", ".into(),
        "<|tool_call>call:control{steps:[<|\"|>tap 1<|\"|>, ".into(),
    ] {
        assert_eq!(super::steps_so_far(&text), Some((vec!["tap 1".to_string()], false)), "{text}");
    }
    for text in [
        format!("<tool_call>{{\"name\":\"use_app\",\"arguments\":{{\"app\":\"Notes\"}}}}</tool_call>{start}"),
        "<tool_call>[use_app(app=\"Notes\"), control(steps=[\"tap 1\", ".into(),
        "I control the steps [\"tap 1\", ".into(),
        "<tool_call>{\"name\":\"browse\",\"arguments\":{\"target\":\"control steps\"}}".into(),
    ] {
        assert_eq!(super::steps_so_far(&text), None, "{text}");
    }
}

#[test]
fn a_tool_that_does_not_exist_is_never_made_up() {
    let text = "<tool_call>{\"name\":\"format_the_disk\",\"arguments\":{}}</tool_call>";
    let calls = extract_llm_tool_calls(text);
    assert!(calls.iter().all(|(_, call)| call.is_err()), "{calls:?}");
}

#[test]
fn pages_can_reach_only_the_reading_tools() {
    for name in ["device_status", "calendar", "location", "memories"] {
        assert!(super::page_tool(name, &json!({})).is_some(), "{name}");
    }
    assert!(super::page_tool("contacts", &json!({ "query": "a" })).is_some());
    assert!(super::page_tool("contacts", &json!({})).is_none());
    for name in ["run_command", "browser", "write_file", "send_reminder", "open_app", "save_memory", "tap", ""] {
        assert!(super::page_tool(name, &json!({ "query": "a", "days": 3 })).is_none(), "{name}");
    }
    match super::page_tool("calendar", &json!({ "days": 99999 })) {
        Some(ToolCall::ListCalendar { days }) => assert!((1..=super::FARTHEST_DAY).contains(&days)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn commands_and_file_writes_ask_unless_the_user_allowed_them() {
    use crate::access::Access;
    let wipe = ToolCall::RunCommand(Run::plain("rm -rf /"));
    for access in [Access::Ask, Access::Edits, Access::Run, Access::Full] {
        assert!(matches!(check_action(&wipe, access, false, &AppSettings::default()), Check::Ask(_) | Check::Refuse(_)), "{access:?}");
    }
    let harmless = ToolCall::RunCommand(Run::plain("echo hello"));
    assert!(matches!(check_action(&harmless, Access::Ask, false, &AppSettings::default()), Check::Ask(_)));
    assert!(matches!(check_action(&harmless, Access::Run, false, &AppSettings::default()), Check::Go));
    let settings = AppSettings::default();
    let beyond = ToolCall::RunCommand(Run { unlocked: true, ..Run::plain("echo hello") });
    let Check::Ask(asked) = check_action(&beyond, Access::Run, false, &settings) else {
        panic!("a command that leaves its folder has to ask");
    };
    assert!(asked.title.contains("outside") && asked.always.is_none());
    assert!(matches!(check_action(&beyond, Access::Full, false, &settings), Check::Go));
    let open = AppSettings { lock_commands: false, ..AppSettings::default() };
    assert!(matches!(check_action(&beyond, Access::Run, false, &open), Check::Go));
    let hidden = ToolCall::RunCommand(Run::plain("echo \u{202e}hello"));
    assert!(matches!(check_action(&hidden, Access::Full, false, &AppSettings::default()), Check::Refuse(_)));
}

#[test]
fn the_opening_prompt_stays_small() {
    let guide = super::guide(true, true, true);
    let each: Vec<(String, usize)> = everything()
        .iter()
        .map(|tool| (tool["function"]["name"].to_string(), tool["function"].to_string().len()))
        .collect();
    let tools: usize = each.iter().map(|(_, letters)| letters).sum();
    assert!(guide.len() + tools < 12_400, "guide {} and tools {tools} letters: {each:?}", guide.len());
}

#[test]
fn every_browser_action_is_explained_once_when_a_page_opens() {
    let guide = super::page_guide(|_| false).unwrap();
    for action in crate::browse::ACTIONS {
        assert!(guide.contains(action), "{action} is not explained");
    }
    assert!(super::page_guide(|text| guide.contains(text)).is_none());
}

#[test]
fn the_guide_never_says_the_opposite_of_the_tools() {
    let guide = super::guide(true, true, true);
    assert!(!guide.contains("cannot download"));
    for old in ["web_search", "read_page", "open_app"] {
        assert!(!guide.contains(old), "{old}");
    }
}

#[test]
fn a_setting_is_changed_by_its_own_tool() {
    use crate::controls::Setting;
    for (written, setting, value) in [
        (r#"{"setting":"theme","value":"light"}"#, Setting::Theme, "light"),
        (r#"{"setting":"dark mode","value":true}"#, Setting::Theme, "dark"),
        (r#"{"setting":"volume","value":30}"#, Setting::Volume, "30"),
        (r#"{"setting":"wifi","value":"off"}"#, Setting::Wifi, "off"),
        (r#"{"setting":"page","value":"display"}"#, Setting::Page, "display"),
        (r#"{"setting":"music","value":"pause"}"#, Setting::Music, "pause"),
        (r#"{"setting":"media","value":"skip"}"#, Setting::Music, "next"),
        (r#"{"setting":"take notes","value":"start"}"#, Setting::Notes, "start"),
        (r#"{"setting":"meeting_notes","value":"off"}"#, Setting::Notes, "stop"),
    ] {
        let text = format!("<tool_call>{{\"name\":\"change_setting\",\"arguments\":{written}}}</tool_call>");
        match &super::extract_llm_tool_calls(&text)[0].1 {
            Ok(super::ToolCall::ChangeSetting { setting: found, value: to }) => {
                assert_eq!((*found, to.as_str()), (setting, value), "{written}");
            }
            other => panic!("{written}: {other:?}"),
        }
    }
    let wrong = "<tool_call>{\"name\":\"change_setting\",\"arguments\":{\"setting\":\"password\",\"value\":\"1\"}}</tool_call>";
    assert!(super::extract_llm_tool_calls(wrong)[0].1.is_err());
    let blue = "```json\n{\"name\":\"change_setting\",\"arguments\":{\"setting\":\"theme\",\"value\":\"blue\"}}\n```";
    let error = super::extract_llm_tool_calls(blue)[0].1.clone().unwrap_err();
    assert!(error.contains("dark, light or toggle"), "{error}");
}

#[test]
fn notification_buttons_are_read_from_lines_and_objects() {
    for written in [r#"["Call Ana: tel:123"]"#, r#"[{"label":"Call Ana","link":"tel:123"}]"#] {
        let text = format!(
            "<tool_call>{{\"name\":\"show_notification\",\"arguments\":{{\"title\":\"Ana\",\"body\":\"Late\",\"buttons\":{written}}}}}</tool_call>"
        );
        match &super::extract_llm_tool_calls(&text)[0].1 {
            Ok(super::ToolCall::SendReminder { design }) => {
                assert_eq!(design.buttons[0].label, "Call Ana", "{written}");
                assert_eq!(design.buttons[0].link, "tel:123", "{written}");
            }
            other => panic!("{written}: {other:?}"),
        }
    }
}

#[test]
fn old_knowledge_is_never_given_as_news() {
    assert!(super::guide(true, true, true).contains("use browse for anything that changes"));
    assert!(super::guide(true, false, true).contains("Web search is off and what you know is old"));
}

#[test]
fn the_clock_and_the_list_of_running_apps_need_no_permission() {
    use crate::access::Access;
    let about = |fact: &str| {
        let text = format!("<tool_call>{{\"name\":\"device_info\",\"arguments\":{{\"about\":\"{fact}\"}}}}</tool_call>");
        extract_llm_tool_calls(&text).remove(0).1.unwrap()
    };
    assert!(matches!(about("time"), ToolCall::DeviceStatus));
    for fact in super::registry::COMPUTER_FACTS {
        let call = about(fact);
        assert!(matches!(check_action(&call, Access::Ask, false, &AppSettings::default()), Check::Go), "{call:?}");
    }
}

#[test]
fn every_saved_memory_is_listed() {
    let state: crate::state::SharedState = std::sync::Arc::new(parking_lot::RwLock::new(crate::state::OrrynState::ephemeral()));
    state.write().memories = (1..=25)
        .map(|at| crate::state::MemoryItem { id: at.to_string(), text: format!("Fact {at}."), created_at: 0 })
        .collect();
    let out = super::run_list_memories(&state);
    assert!((1..=25).all(|at| out.llm_context.contains(&format!("Fact {at}."))), "{}", out.llm_context);
}
