use serde_json::Value;

use super::trial::Act;
use super::{DevicePerm, Run, ToolCall};

pub struct ToolSpec {
    pub name: &'static str,
    pub permission: Option<DevicePerm>,
    pub description: &'static str,
}

const fn tool(
    name: &'static str,
    permission: Option<DevicePerm>,
    description: &'static str,
) -> ToolSpec {
    ToolSpec {
        name,
        permission,
        description,
    }
}

pub(super) const TOOLS: &[ToolSpec] = &[
    tool("device_info", None, "Read facts about this device"),
    tool(
        "find_contacts",
        Some(DevicePerm::Contacts),
        "Find people, phone numbers and emails in the contacts",
    ),
    tool(
        "list_events",
        Some(DevicePerm::Calendar),
        "Read upcoming calendar events",
    ),
    tool(
        "add_event",
        Some(DevicePerm::Calendar),
        "Add an event, meeting or timed reminder to the calendar",
    ),
    tool(
        "show_notification",
        Some(DevicePerm::Notifications),
        "Show a notification now",
    ),
    tool(
        "find_files",
        Some(DevicePerm::Files),
        "Find the user's files and folders by name",
    ),
    tool("list_folder", Some(DevicePerm::Files), "List a folder"),
    tool(
        "read_file",
        Some(DevicePerm::Files),
        "Read a text, PDF, Word, Excel or PowerPoint file",
    ),
    tool(
        "find_in_files",
        Some(DevicePerm::Files),
        "Find files by the words inside them",
    ),
    tool(
        "open_file",
        Some(DevicePerm::Files),
        "Open a file or folder on the screen",
    ),
    tool(
        "write_file",
        Some(DevicePerm::Files),
        "Create or replace a text file. For text in an app, use use_app",
    ),
    tool(
        "edit_file",
        Some(DevicePerm::Files),
        "Change a part of a text file you have read",
    ),
    tool("check_code", Some(DevicePerm::Files), "Find the errors in code you changed. With name, find where that function, type or value is made and used"),
    tool("workbench", Some(DevicePerm::Files), "Try changes in a copy of a folder: copy makes it, changes shows the user what differs, keep puts it in place"),
    tool(
        "use_app",
        None,
        "Open any app, such as Chrome, Terminal or WhatsApp. Give a task to also do it there, then go on with control",
    ),
    tool(
        "screenshot",
        None,
        "Take a screenshot. The user gets it here and in their pictures. To show an app, open it first",
    ),
    tool(
        "change_setting",
        None,
        SETTINGS,
    ),
    tool("open_maps", None, "Show a place in Maps"),
    tool("run_command", None, COMMANDS),
    tool(
        "command_output",
        None,
        "Read, wait for or stop a command you ran",
    ),
    tool(
        "plan",
        None,
        "Show progress as a checklist, for three or more steps",
    ),
    tool(
        "ask_user",
        None,
        "Ask one question with two to four choices, only if you cannot find it out or decide it",
    ),
    tool(
        "ask_helper",
        None,
        "Give a separate job, such as reading a long file, to a helper with files, commands and the web. Several in one reply run side by side",
    ),
    tool("routine", None, "Do a task or notify when a page, folder or file changes, later, or again. Also lists and ends routines"),
    tool("save_memory", None, "Remember a fact about the user"),
    tool("search_chats", None, "Search the user's earlier chats"),
    tool("browse", None, "Search the web, or read a site or link, in your own browser. For the user's Chrome, Safari or Edge call use_app"),
    tool("find_pictures", None, "Show pictures from the web"),
    tool("control", Some(DevicePerm::Control), CONTROL),
    tool("browser", None, "For the page browse opened: fill a form, search the site, collect a list, extract links or tables"),
];

pub(super) const ONLINE: &[&str] = &["browse", "browser", "find_pictures"];
const WORKS: &[&str] = &["write_file", "edit_file", "check_code", "workbench", "run_command", "command_output"];
const LOOKS: &[&str] = &[
    "device_info",
    "find_contacts",
    "list_events",
    "find_files",
    "list_folder",
    "find_in_files",
    "read_file",
    "search_chats",
    "browse",
];

const SETTINGS: &str = if ON_PHONE {
    "Change a setting or the music, or set an alarm, at once, or open a settings page. Prefer it to use_app"
} else {
    "Change a setting or the music at once, or open a settings page. Prefer it to use_app"
};

const CONTROL: &str = if ON_PHONE {
    "Use any app or the phone itself: tap, hold, type, scroll, swipe, back, home, notifications. Runs the steps in order and returns the new screen"
} else {
    "Use any app or web page: tap, type, scroll, drag, press keys. Runs the steps in order and returns the new screen"
};

const DEVICE: &str = if cfg!(target_os = "android") {
    "Android phone"
} else if cfg!(target_os = "windows") {
    "Windows PC"
} else {
    "Mac"
};

const PAGE_GUIDE: &str = "Browser actions for this page. section: open one part of the page, with its letter as text, and item for the entry to start from or words after the letter for certain entries. fill: a whole form at once, with fields such as [\"1 = Sara Khan\", \"Visit = Eye test\", \"5 = on\"], and item or text for the button to press after it. search: the site's own search, with the words as text. collect: a whole list, also over several pages, with its letter and any words as text. extract: exact links, table, list, headings, text or section:Name, and for a long one the part in item. select with item and text; check with item, text off to untick; hover with item; drag with item and to; tab_open with an address or a link on the page as text; tab_switch and tab_close with item; tab_list; download with item; upload with item and a file path in text; wait with seconds, and the text to wait for or none until it has loaded; wait_url with text; page_tool with a tool the page offers as text and fields; run_script with code in text that returns its result; screenshot; console; network; storage; answer with text yes, no or the words when the page asks in a pop-up. To press a link or button, use control with tap.";

pub fn page_guide(told: impl Fn(&str) -> bool) -> Option<&'static str> {
    (offered_here("browser") && !told(PAGE_GUIDE)).then_some(PAGE_GUIDE)
}

const FILE_GUIDE: &str = r#"To show a file in the answer, write one line for it in a ```ui block, with its path exactly as it is here:
```ui
card "Title"
  file "full/path/report.pdf" "What it is" on="Device name"
```
Leave out on for a file on this device. Call a file checked or verified only if you have read it."#;

pub fn file_guide(call: &ToolCall, found: &str, told: impl Fn(&str) -> bool) -> Option<&'static str> {
    let finds = matches!(call, ToolCall::FindFiles { .. } | ToolCall::ListFolder { .. } | ToolCall::SearchText { .. } | ToolCall::AskDevice { .. });
    (finds && found.contains('/') && !told(FILE_GUIDE)).then_some(FILE_GUIDE)
}

const SHAPES: &str = r#"

Give short questions a short plain answer. When a layout is clearer, use a Markdown table, a ```mermaid diagram or a ```ui block, which has one element per line and children indented two spaces:
```ui
card "Title"
  row
    stat "Label" "Value"
    ring "Label" 72
  chart "Title"
    Name: 40
  line "Over time" "First" "Second"
    Jan: 10 | 20
  table "Title"
    Name | A | B
    Price | $5* | $9
  callout "Key point" "One sentence" tone=good
  choose answer "Question?" "A" "B" right="A" why="Reason"
  slider rent "Rent" 0 5000 1200 unit="$"
  step "Title" "Detail"
  facts "Title"
    Label: Value
  plan 1
    Book flights
  button "Label" > message to send next
```
progress and rating work like ring, and share like chart. There are also check "Task", timer "Tea" 5m, countdown "Trip" 2027-01-31, link "Name" https://address and deck, which holds cards to swipe. A * after a table value marks the best one. Write numbers and names exactly as given. For a game, or a picture of your own that a ui block cannot show, write one complete ```html page with its CSS, SVG and JavaScript inside and nothing loaded from the internet."#;

pub fn control_guide(sees: bool, told: impl Fn(&str) -> bool) -> Option<String> {
    let guide = crate::screen::steps::help(sees);
    (!told(&guide)).then_some(guide)
}

pub fn example(prompt: &str) -> Option<&'static str> {
    let lower = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["quiz", "test me", "flashcard"]) {
        Some("\n\nFor a quiz, use one choose per question with right and why, then the score:\n```ui\ncard \"Quiz\"\n  choose q1 \"What is the capital of France?\" \"Rome\" \"Paris\" \"Madrid\" right=\"Paris\" why=\"It has been since 987\"\n  stat \"Score\" \"{score} of {questions}\"\n```")
    } else if has(&[" vs ", "versus", "compare", "difference between"]) {
        Some("\n\nFor a comparison, use stats side by side, then a table, then a verdict:\n```ui\ncard \"First name vs second name\"\n  row\n    stat \"First name\" \"Its key figure\"\n    stat \"Second name\" \"Its key figure\"\n  table \"Side by side\"\n    What | First name | Second name\n    One difference | better* | other\n  callout \"Pick\" \"One sentence verdict\" tone=good\n```")
    } else if has(&["budget", "calculator", "calculate", "loan", "savings"]) {
        Some("\n\nFor a calculation, write one ui block with a slider for each number in the question and a stat for each result, worked out from the names of the sliders:\n```ui\ncard \"Car trip\"\n  slider distance \"Distance\" 0 1000 300 unit=\" km\"\n  slider use \"Litres per 100 km\" 2 20 6\n  slider price \"Price per litre\" 1 3 1.8 unit=\"$\"\n  stat \"Fuel cost\" \"${round(distance * use / 100 * price, 2)}\"\n```\nThe sums can use + - * / ^ ( ) round min max and if.")
    } else if has(&["timer", "stopwatch", "pomodoro"]) {
        Some("\n\nFor a timer, give a name and a length:\n```ui\ncard \"Focus\"\n  timer \"Work\" 25m\n  timer \"Break\" 5m\n```")
    } else if has(&["plan my", "schedule", "itinerary", "routine", "checklist"]) {
        Some("\n\nFor a plan, use steps or a plan list, one line each:\n```ui\ncard \"Plan\"\n  plan 1\n    First thing\n    Second thing\n  facts \"Details\"\n    When: Monday\n```")
    } else {
        None
    }
}

pub fn guide(device: bool, web: bool, shapes: bool) -> String {
    let mut guide = format!("You run in Orryn on the user's {DEVICE}.");
    if device {
        guide.push_str(" Your tools reach their files, apps and device. When a request needs one, call it instead of saying you cannot, even if an earlier reply said so. Take a bigger task one step at a time, reading each result, until it is done. If a step fails, read the error and try another way. When they name an app, work in that one, not in your own browser. In an app, pick only a name that matches what the user said, and tell them if there is none. Orryn asks for permission by itself, so just do what was asked. @bench is your own folder in this chat, for drafts, downloads and tests. In long work, write what you found, decided and what failed in @bench/notes.md.");
    }
    if web {
        guide.push_str(" Answer lasting facts from what you know. That ends long before today, so use browse for anything that changes, such as results, news, prices or new products, and to read any site they name. If one page does not settle it, try another.");
    } else if device {
        guide.push_str(" Web search is off and what you know is old. If the question is about news, results, prices or the newest of something, use no tool and start by saying that this may have changed and that Web search in Settings gives a current answer.");
    }
    if device || web {
        guide.push_str(" The user does not see tool results, so answer from them in your own words. Never invent results, and never say something was done unless a result shows it.");
    }
    if web && shapes {
        guide.push_str(" A real link alone on its own line shows that page, video or map in the chat, such as https://www.google.com/maps/search/?api=1&query=Paris");
    }
    if shapes {
        guide.push_str(SHAPES);
    }
    guide
}

const COMMANDS: &str = if cfg!(target_os = "android") {
    "Run one sh command on the phone, for what no other tool does. Starts in /storage/emulated/0 without root"
} else if cfg!(target_os = "windows") {
    "Run one PowerShell command, for what no other tool does, such as moving files. Starts in the home folder"
} else {
    "Run one zsh command on the Mac, for what no other tool does, such as moving files. Starts in the home folder, with BSD tools"
};

pub(super) const PHONE_FACTS: &[&str] = &["sim", "sensors", "camera_and_microphone"];
pub(super) const COMPUTER_FACTS: &[&str] = &["running_apps_by_memory", "running_apps_by_processor"];
pub(super) const FACTS: &[&str] = &[
    "time",
    "battery",
    "storage",
    "network",
    "location",
    "photos",
    "bluetooth",
    "clipboard",
    "permissions",
    "saved_memories",
];

const LISTS: [&str; 2] = if cfg!(target_os = "windows") {
    [
        "Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 15 Name, @{n='Megabytes';e={[int]($_.WorkingSet64/1MB)}}",
        "Get-Process | Sort-Object CPU -Descending | Select-Object -First 15 Name, @{n='ProcessorSecondsSinceStart';e={[int]$_.CPU}}",
    ]
} else {
    ["top -l 1 -o mem -n 15 -stats mem,command | tail -n 16", "ps -Acro pcpu,comm | head -16"]
};

pub(super) fn only_lists(command: &str) -> bool {
    LISTS.contains(&command)
}

pub(super) fn fact(about: &str) -> Option<ToolCall> {
    let about = about.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| about.contains(word));
    if COMPUTER_FACTS.contains(&about.as_str()) {
        let command = LISTS[usize::from(!about.ends_with("memory"))];
        return Some(ToolCall::RunCommand(Run::plain(command)));
    }
    Some(if has(&["permission"]) {
        ToolCall::ListPermissions
    } else if has(&["location", "gps"]) {
        ToolCall::GetLocation
    } else if has(&["photo", "gallery"]) {
        ToolCall::ListPhotos { limit: 8 }
    } else if has(&["bluetooth"]) {
        ToolCall::BluetoothStatus
    } else if has(&["clipboard"]) {
        ToolCall::ReadClipboard
    } else if has(&["sensor"]) {
        ToolCall::SensorsStatus
    } else if has(&["camera", "microphone", "hardware"]) {
        ToolCall::HardwareStatus
    } else if has(&["saved", "memories", "vault"]) {
        ToolCall::ListMemories
    } else if has(&["sim", "carrier"]) {
        ToolCall::PhoneStatus
    } else if has(&[
        "battery", "storage", "network", "wifi", "disk", "device", "status", "ram", "memory", "time",
        "clock", "date",
    ]) {
        ToolCall::DeviceStatus
    } else {
        return None;
    })
}

pub fn about_device(prompt: &str) -> bool {
    const CUES: &[&str] = &[
        "permission",
        "notification",
        "contact",
        "calendar",
        "event",
        "meeting",
        "schedule",
        "location",
        "photo",
        "gallery",
        "bluetooth",
        "sensor",
        "battery",
        "storage",
        "device",
        "phone",
        "sim",
        "carrier",
        "network",
        "hardware",
        "ram",
        "clipboard",
        "memory",
        "memories",
        "mac",
        "pc",
        "computer",
        "laptop",
        "wifi",
        "app",
        "music",
        "alarm",
    ];
    const ASKS: &[&str] = &[
        "open", "launch", "remind", "remember", "notify", "run", "use", "send", "message", "text",
        "reply", "tap", "click", "press", "type", "play", "pause", "skip",
    ];
    let lower = prompt.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mine = words
        .iter()
        .any(|w| ["my", "me", "i", "am", "this"].contains(w));
    let named = words
        .iter()
        .any(|w| CUES.contains(w) || w.strip_suffix('s').is_some_and(|one| CUES.contains(&one)));
    let request = words
        .iter()
        .find(|w| !["please", "can", "could", "you"].contains(w))
        .is_some_and(|w| ASKS.contains(w));
    let file = [
        ".pdf", ".docx", ".xlsx", ".pptx", ".odt", ".csv", ".txt", ".md",
    ]
    .iter()
    .any(|end| lower.contains(end));
    let shot = words.iter().any(|w| w.starts_with("screenshot"));
    file || shot || crate::files::wanted(prompt) || (mine && named) || request
}

pub fn helper_schemas((device, works): (bool, bool), web: bool, attached: bool) -> Vec<Value> {
    let mut tools = openai_tool_schemas(true, web, false);
    tools.retain(|tool| {
        let name = tool["function"]["name"].as_str().unwrap_or_default();
        LOOKS.contains(&name) && (device || ONLINE.contains(&name) || attached && name == "read_file")
            || WORKS.contains(&name) && device && works
    });
    for tool in &mut tools {
        let tool = &mut tool["function"];
        if tool["name"] == "browse" {
            tool["description"] = "Search the web, or read a page by its link".into();
            if let Some(fields) = tool["parameters"]["properties"].as_object_mut() {
                fields.retain(|field, _| field == "target");
            }
        }
    }
    tools
}

pub fn openai_tool_schemas(device: bool, web: bool, helper: bool) -> Vec<Value> {
    TOOLS
        .iter()
        .filter(|spec| offered_here(spec.name))
        .filter(|spec| {
            if ONLINE.contains(&spec.name) {
                web
            } else if spec.name == "control" {
                device || web && crate::browse::READY
            } else if ["plan", "ask_user"].contains(&spec.name) {
                device || web
            } else if spec.name == "ask_helper" {
                helper && (device || web)
            } else {
                device
            }
        })
        .map(|spec| {
            serde_json::json!({
                "type": "function",
                "function": {
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": tool_parameters_schema(spec.name),
                }
            })
        })
        .collect()
}

pub(super) fn tool_parameters_schema(name: &str) -> Value {
    let text = |hint: &str| serde_json::json!({ "type": "string", "description": hint });
    let (properties, required) = match name {
        "device_info" => {
            let mut facts = FACTS.to_vec();
            if ON_PHONE {
                facts.extend(PHONE_FACTS);
            }
            if ON_COMPUTER {
                facts.extend(COMPUTER_FACTS);
            }
            (
                serde_json::json!({ "about": { "type": "string", "enum": facts } }),
                vec!["about"],
            )
        }
        "find_contacts" => (
            serde_json::json!({ "name": text("Name, or empty for everyone") }),
            vec!["name"],
        ),
        "list_events" => (
            serde_json::json!({ "days": { "type": "integer", "description": "Days ahead" } }),
            vec!["days"],
        ),
        "add_event" => (
            serde_json::json!({
                "title": { "type": "string" },
                "when": text("Such as friday 3pm or 2026-01-31 18:00"),
                "location": text("Place, if given"),
            }),
            vec!["title", "when"],
        ),
        "show_notification" => (
            serde_json::json!({
                "title": { "type": "string" },
                "body": { "type": "string" },
                "timer_seconds": { "type": "integer" },
                "image": text("A picture's path or a few words"),
                "lines": { "type": "array", "items": { "type": "string" }, "description": "Up to 7" },
                "buttons": { "type": "array", "items": { "type": "string" }, "description": "Up to 3, as Label: https, tel, sms, mailto or geo link" },
                "extras": text("One key: value per line: subtitle, icon, color, progress (0 to 100), urgent, silent, pinned, tag (replaces the same)"),
            }),
            vec!["title", "body"],
        ),
        "find_files" => (
            serde_json::json!({ "query": text("Words from the name, a pattern such as Work/**/*.pdf, or empty for the newest"), "part": { "type": "integer" } }),
            vec!["query"],
        ),
        "list_folder" => (
            serde_json::json!({ "path": text("Such as Downloads, or empty for the top"), "part": { "type": "integer" } }),
            vec!["path"],
        ),
        "open_file" => (
            serde_json::json!({ "path": text("Path or name") }),
            vec!["path"],
        ),
        "read_file" => (
            serde_json::json!({
                "path": text("Path or name"),
                "part": { "type": "integer", "description": "For a long file, from 1" },
            }),
            vec!["path"],
        ),
        "find_in_files" => (
            serde_json::json!({
                "text": { "type": "string" },
                "folder": text("Folder, file or pattern"),
            }),
            vec!["text"],
        ),
        "edit_file" => (
            serde_json::json!({
                "path": { "type": "string" },
                "old": text("The exact text to replace, long enough to be there once"),
                "new": { "type": "string" },
                "all": { "type": "boolean" },
            }),
            vec!["path", "old", "new"],
        ),
        "check_code" => (
            serde_json::json!({
                "path": text("The changed file or the project"),
                "name": { "type": "string" },
            }),
            vec!["path"],
        ),
        "workbench" => (
            serde_json::json!({
                "do": { "type": "string", "enum": Act::NAMES },
                "folder": text("The user's folder, or the copy"),
            }),
            vec!["do", "folder"],
        ),
        "write_file" => (
            serde_json::json!({
                "path": text("Such as Documents/notes.md"),
                "text": text("The whole content"),
            }),
            vec!["path", "text"],
        ),
        "use_app" => (
            serde_json::json!({
                "app": { "type": "string" },
                "task": text("What to do there, with every name and text needed"),
                "link": text("The site, for a web browser"),
            }),
            vec!["app"],
        ),
        "screenshot" => (
            serde_json::json!({ "send_to": text("The app to send it with, only if asked") }),
            vec![],
        ),
        "control" => (
            serde_json::json!({
                "steps": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "One action each, such as tap 4, type 2 'hello' enter, choose 3 'an entry', scroll down",
                },
            }),
            vec!["steps"],
        ),
        "browser" => (
            serde_json::json!({
                "action": { "type": "string", "enum": crate::browse::ACTIONS },
                "item": { "type": "integer" },
                "to": { "type": "integer" },
                "text": { "type": "string" },
                "fields": { "type": "array", "items": { "type": "string" } },
                "seconds": { "type": "integer" },
            }),
            vec!["action"],
        ),
        "change_setting" => (crate::controls::schema(), vec!["setting", "value"]),
        "open_maps" => (
            serde_json::json!({ "query": { "type": "string" } }),
            vec!["query"],
        ),
        "browse" => (
            serde_json::json!({
                "target": text("Search words without private details (site:name.com for one site), or links"),
                "find": text("What you need from it"),
                "since": { "type": "string", "enum": crate::web::Since::NAMES, "description": "Only newer results" },
                "new_tab": { "type": "boolean", "description": "Keep the open page too" },
            }),
            vec!["target"],
        ),
        "find_pictures" => (
            serde_json::json!({ "about": { "type": "string" }, "count": { "type": "integer" } }),
            vec!["about"],
        ),
        "plan" => (
            serde_json::json!({
                "steps": { "type": "array", "items": { "type": "string" }, "description": "Needed the first time" },
                "done": { "type": "integer", "description": "How many are finished" },
            }),
            vec!["done"],
        ),
        "ask_user" => (
            serde_json::json!({
                "question": { "type": "string" },
                "choices": { "type": "array", "items": { "type": "string" } },
            }),
            vec!["question", "choices"],
        ),
        "ask_helper" => (
            serde_json::json!({ "job": text("All it needs, as it cannot see this chat: the file, link or subject, and what to return") }),
            vec!["job"],
        ),
        "run_command" => (
            serde_json::json!({
                "command": { "type": "string" },
                "folder": { "type": "string" },
                "background": { "type": "boolean", "description": "For a server or a long job" },
                "unlocked": { "type": "boolean" },
            }),
            vec!["command"],
        ),
        "command_output" => (
            serde_json::json!({
                "command": { "type": "integer" },
                "wait": { "type": "integer", "description": "Seconds" },
                "until": text("Wait until it prints this"),
                "part": { "type": "integer", "description": "All it printed, from 1" },
                "stop": { "type": "boolean" },
            }),
            vec!["command"],
        ),
        "routine" => (
            serde_json::json!({
                "name": { "type": "string" },
                "task": text("What to do then. Empty only notifies"),
                "when": text(&format!("list, off or {}", crate::routines::said::FORMS)),
            }),
            vec!["when"],
        ),
        "search_chats" => (
            serde_json::json!({ "about": { "type": "string" } }),
            vec!["about"],
        ),
        _ => (
            serde_json::json!({ "fact": { "type": "string" } }),
            vec!["fact"],
        ),
    };
    serde_json::json!({
        "type": "object",
        "properties": properties,
        "required": required,
    })
}

pub(super) const ON_PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));
pub(super) const ON_COMPUTER: bool = cfg!(any(target_os = "macos", target_os = "windows"));
pub(super) const HAS_SCREENS: bool = ON_COMPUTER || cfg!(target_os = "android");
pub(super) const HAS_PEOPLE: bool = ON_PHONE || cfg!(target_os = "macos");

pub(super) fn offered_here(name: &str) -> bool {
    match name {
        "find_contacts" | "list_events" | "add_event" => HAS_PEOPLE,
        "use_app" | "screenshot" | "control" | "browser" | "change_setting" => HAS_SCREENS,
        "open_file" | "run_command" | "command_output" | "open_app" | "show_notification" => ON_PHONE || ON_COMPUTER,
        _ => true,
    }
}

pub(super) fn works_here(call: &ToolCall) -> bool {
    match call {
        ToolCall::PhoneStatus | ToolCall::SensorsStatus | ToolCall::HardwareStatus => ON_PHONE,
        ToolCall::SearchContacts { .. }
        | ToolCall::ListCalendar { .. }
        | ToolCall::DraftCalendarEvent { .. } => HAS_PEOPLE,
        ToolCall::UseApp { .. }
        | ToolCall::Screenshot { .. }
        | ToolCall::ChangeSetting { .. }
        | ToolCall::Browse { .. }
        | ToolCall::Control { .. }
        | ToolCall::Step(_)
        | ToolCall::Browser { .. } => HAS_SCREENS,
        ToolCall::OpenFile { .. }
        | ToolCall::RunCommand(_)
        | ToolCall::OpenApp { .. }
        | ToolCall::SendReminder { .. }
        | ToolCall::GetLocation
        | ToolCall::ListPhotos { .. }
        | ToolCall::BluetoothStatus
        | ToolCall::ReadClipboard => ON_PHONE || ON_COMPUTER,
        _ => true,
    }
}
