use serde_json::Value;

use super::{DevicePerm, ToolCall};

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
    tool("device_info", None, "Read live facts about the user's device"),
    tool(
        "find_contacts",
        Some(DevicePerm::Contacts),
        "Find people, phone numbers and emails in the user's contacts",
    ),
    tool(
        "list_events",
        Some(DevicePerm::Calendar),
        "Read the user's upcoming calendar events",
    ),
    tool(
        "add_event",
        Some(DevicePerm::Calendar),
        "Add an event, meeting or timed reminder to the user's calendar",
    ),
    tool(
        "show_notification",
        Some(DevicePerm::Notifications),
        "Show a notification now, with the options that suit it",
    ),
    tool(
        "find_files",
        Some(DevicePerm::Files),
        "Find the user's files and folders by name",
    ),
    tool("list_folder", Some(DevicePerm::Files), "List what is in a folder"),
    tool(
        "read_file",
        Some(DevicePerm::Files),
        "Read a text, PDF, Word, Excel or PowerPoint file",
    ),
    tool(
        "open_file",
        Some(DevicePerm::Files),
        "Open a file or folder on the screen for the user",
    ),
    tool(
        "write_file",
        Some(DevicePerm::Files),
        "Create or replace a text file. To put text in an app, use use_app",
    ),
    tool(
        "use_app",
        None,
        "Open an app. Give a task to also do it there, such as messaging someone by name or playing a song, then go on with tap, type_text and press_key",
    ),
    tool("open_maps", None, "Show a place in Maps"),
    tool("run_command", None, COMMANDS),
    tool(
        "plan",
        None,
        "Show a live checklist, only for tasks with three or more steps",
    ),
    tool("save_memory", None, "Remember a fact about the user"),
    tool("search_chats", None, "Search the user's earlier chats"),
    tool(
        "browse",
        None,
        "Open a site or link, or search the web with a few words, in Orryn's browser. Set pictures to show pictures in the chat instead",
    ),
    tool(
        "tap",
        Some(DevicePerm::Control),
        "Tap a numbered item on the open screen or page. Returns the new screen",
    ),
    tool(
        "type_text",
        Some(DevicePerm::Control),
        "Put text in a numbered field. It is only sent or searched when enter is set",
    ),
    tool(
        "press_key",
        Some(DevicePerm::Control),
        "Scroll to see more, go back or press Enter",
    ),
    tool("browser", None, "More for a page that browse opened, such as extract to get its exact links or tables"),
];

pub(super) const ONLINE: &[&str] = &["browse", "browser"];

const STEPS: &[&str] = &["tap", "type_text", "press_key"];

const DEVICE: &str = if cfg!(target_os = "android") {
    "Android phone"
} else if cfg!(target_os = "windows") {
    "Windows PC"
} else {
    "Mac"
};

const PAGE_GUIDE: &str = "Browser actions for this page: extract with text links, table, list, headings, text or section:Name; wait with text; wait_idle; wait_url with text; select with item and text; check with item, text off to untick; hover with item; drag with item and to; tab_open with text; tab_switch and tab_close with item; tab_list; download with item; upload with item and a file path in text; run_script with code in text that returns its result; screenshot; console; network; storage. To read further down, use press_key with scroll_down.";

pub fn page_guide(told: impl Fn(&str) -> bool) -> Option<&'static str> {
    (offered_here("browser") && !told(PAGE_GUIDE)).then_some(PAGE_GUIDE)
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
progress and rating work like ring, and share like chart. There are also check "Task", timer "Tea" 5m, countdown "Trip" 2027-01-31, link "Name" https://address and deck, which holds cards to swipe. A * after a table value marks the best one. Write numbers and names exactly as given. For something interactive or a picture of your own, write one complete ```html page with its CSS, SVG and JavaScript inside and nothing loaded from the internet."#;

pub fn example(prompt: &str) -> Option<&'static str> {
    let lower = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["quiz", "test me", "flashcard"]) {
        Some("\n\nFor a quiz, use one choose per question with right and why, then the score:\n```ui\ncard \"Quiz\"\n  choose q1 \"What is the capital of France?\" \"Rome\" \"Paris\" \"Madrid\" right=\"Paris\" why=\"It has been since 987\"\n  stat \"Score\" \"{score} of {questions}\"\n```")
    } else if has(&[" vs ", "versus", "compare", "difference between"]) {
        Some("\n\nFor a comparison, use stats side by side, then a table, then a verdict:\n```ui\ncard \"A vs B\"\n  row\n    stat \"A\" \"Value\"\n    stat \"B\" \"Value\"\n  table \"Specs\"\n    Spec | A | B\n    Name | x* | y\n  callout \"Pick\" \"One sentence verdict\" tone=good\n```")
    } else if has(&["budget", "calculator", "calculate", "loan", "savings"]) {
        Some("\n\nFor a calculation, use sliders and show the result with stat and progress:\n```ui\ncard \"Budget\"\n  slider income \"Income\" 1000 10000 4000 unit=\"$\"\n  slider rent \"Rent\" 300 5000 1200 unit=\"$\"\n  stat \"Left\" \"${income - rent}\"\n  progress \"Rent share\" {rent / income * 100}\n```")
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
        guide.push_str(" Your tools reach their files, apps and device. When a request needs one, call it instead of saying you cannot, even if an earlier reply said so. For a bigger task, take one step, read the result, then take the next until it is done. If a step fails, read the error and try another way. In an app, pick only a name that matches what the user said, and tell them if there is none. Orryn asks for permission by itself, so just do what was asked.");
    }
    if web {
        guide.push_str(" Answer from what you know when you can, and use browse when the answer may have changed, needs the web or is on a site the user names. If one page does not settle it, try another. If a page shows a CAPTCHA or a block, ask the user to complete it in the browser window and never try to get past it.");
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
    "Run one sh command on the phone, for anything the other tools cannot do. Starts in /storage/emulated/0 without root"
} else if cfg!(target_os = "windows") {
    "Run one PowerShell command, for anything the other tools cannot do, such as moving files or changing settings. Starts in the home folder"
} else {
    "Run one zsh command on the Mac, for anything the other tools cannot do, such as moving files, changing settings or osascript. Starts in the home folder and has the BSD versions of ps, sed, date and stat"
};

pub(super) const PHONE_FACTS: &[&str] = &["sim", "sensors", "camera_and_microphone"];
pub(super) const COMPUTER_FACTS: &[&str] = &["running_apps_by_memory", "running_apps_by_processor"];
pub(super) const FACTS: &[&str] = &[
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

pub(super) fn fact(about: &str) -> Option<ToolCall> {
    let about = about.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| about.contains(word));
    if COMPUTER_FACTS.contains(&about.as_str()) {
        let memory = about.ends_with("memory");
        let command = match (cfg!(target_os = "windows"), memory) {
            (true, true) => {
                "Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 15 Name, WorkingSet64"
            }
            (true, false) => {
                "Get-Process | Sort-Object CPU -Descending | Select-Object -First 15 Name, CPU"
            }
            (false, true) => "ps -Acmo pmem,rss,comm | head -16",
            (false, false) => "ps -Acro pcpu,comm | head -16",
        };
        return Some(ToolCall::RunCommand {
            command: command.into(),
        });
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
        "battery", "storage", "network", "wifi", "disk", "device", "status", "ram", "memory",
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
    ];
    const ASKS: &[&str] = &[
        "open", "launch", "remind", "remember", "notify", "run", "use", "send", "message", "text",
        "reply", "tap", "click", "press", "type", "play",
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
    file || crate::files::wanted(prompt) || (mine && named) || request
}

pub fn openai_tool_schemas(device: bool, web: bool) -> Vec<Value> {
    TOOLS
        .iter()
        .filter(|spec| offered_here(spec.name))
        .filter(|spec| {
            if ONLINE.contains(&spec.name) {
                web
            } else if STEPS.contains(&spec.name) {
                device || web && crate::browse::READY
            } else if spec.name == "plan" {
                device || web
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
            serde_json::json!({ "days": { "type": "integer", "description": "Days ahead, 1 to 30" } }),
            vec!["days"],
        ),
        "add_event" => (
            serde_json::json!({
                "title": text("Event title"),
                "when": text("Such as tomorrow 10:00, friday 3pm or 2026-01-31 18:00"),
                "location": text("Place, if given"),
            }),
            vec!["title", "when"],
        ),
        "show_notification" => (
            serde_json::json!({
                "title": { "type": "string" },
                "body": { "type": "string" },
                "timer_seconds": { "type": "integer", "description": "Countdown length" },
                "image": text("A few words for a large picture, or a picture's path"),
                "lines": { "type": "array", "items": { "type": "string" }, "description": "Up to 7 list lines" },
                "buttons": {
                    "type": "array",
                    "description": "Up to 3, each opens an https, tel, sms, mailto or geo link",
                    "items": {
                        "type": "object",
                        "properties": { "label": { "type": "string" }, "link": { "type": "string" } },
                        "required": ["label", "link"],
                    },
                },
                "extras": text("More options, one key: value per line: subtitle, icon (a few words), color (#E5A446), progress (0 to 100), urgent, silent, pinned, tag (reuse one to change that notification)"),
            }),
            vec!["title", "body"],
        ),
        "find_files" => (
            serde_json::json!({ "query": text("Words from the name, or empty for the newest") }),
            vec!["query"],
        ),
        "list_folder" => (
            serde_json::json!({ "path": text("Such as Downloads, or empty for the top") }),
            vec!["path"],
        ),
        "read_file" | "open_file" => (
            serde_json::json!({ "path": text("Path or name") }),
            vec!["path"],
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
                "app": text("App name"),
                "task": text("What to do there, with every name and text needed. Leave out to only open it"),
            }),
            vec!["app"],
        ),
        "tap" => (
            serde_json::json!({ "item": { "type": "integer", "description": "Number from the screen" } }),
            vec!["item"],
        ),
        "type_text" => (
            serde_json::json!({
                "item": { "type": "integer", "description": "Number of the field" },
                "text": text("What to type"),
                "enter": { "type": "boolean", "description": "Press Enter afterwards" },
            }),
            vec!["item", "text"],
        ),
        "press_key" => (
            serde_json::json!({ "key": { "type": "string", "enum": crate::screen::KEYS } }),
            vec!["key"],
        ),
        "browser" => (
            serde_json::json!({
                "action": { "type": "string", "enum": crate::browse::ACTIONS },
                "item": { "type": "integer" },
                "to": { "type": "integer" },
                "text": { "type": "string" },
                "selector": { "type": "string" },
                "seconds": { "type": "integer" },
            }),
            vec!["action"],
        ),
        "open_maps" => (
            serde_json::json!({ "query": text("Place or address") }),
            vec!["query"],
        ),
        "browse" => (
            serde_json::json!({
                "target": text("Search words without private details, or a site or link"),
                "find": text("What you need from it, in a few words"),
                "pictures": { "type": "integer", "description": "How many to show, 1 to 12" },
                "new_tab": { "type": "boolean", "description": "Keep the open page too" },
            }),
            vec!["target"],
        ),
        "plan" => (
            serde_json::json!({
                "steps": { "type": "array", "items": { "type": "string" }, "description": "Short steps, needed the first time" },
                "done": { "type": "integer", "description": "How many are finished" },
            }),
            vec!["done"],
        ),
        "run_command" => (
            serde_json::json!({ "command": text("The command") }),
            vec!["command"],
        ),
        "search_chats" => (
            serde_json::json!({ "about": { "type": "string" } }),
            vec!["about"],
        ),
        _ => (
            serde_json::json!({ "fact": text("The fact") }),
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
        "use_app" | "tap" | "type_text" | "press_key" | "browser" => HAS_SCREENS,
        "open_file" | "run_command" | "open_app" | "show_notification" => ON_PHONE || ON_COMPUTER,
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
        | ToolCall::Browse { .. }
        | ToolCall::Tap { .. }
        | ToolCall::TypeText { .. }
        | ToolCall::PressKey { .. }
        | ToolCall::Browser { .. } => HAS_SCREENS,
        ToolCall::OpenFile { .. }
        | ToolCall::RunCommand { .. }
        | ToolCall::OpenApp { .. }
        | ToolCall::SendReminder { .. }
        | ToolCall::GetLocation
        | ToolCall::ListPhotos { .. }
        | ToolCall::BluetoothStatus
        | ToolCall::ReadClipboard => ON_PHONE || ON_COMPUTER,
        _ => true,
    }
}
