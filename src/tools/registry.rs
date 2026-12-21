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
    tool(
        "device_info",
        None,
        "Read live facts about the user's device. Use it whenever the user asks about one of these",
    ),
    tool(
        "find_contacts",
        Some(DevicePerm::Contacts),
        "Find people, phone numbers and emails in the user's contacts",
    ),
    tool(
        "list_events",
        Some(DevicePerm::Calendar),
        "Read the user's upcoming calendar events and schedule",
    ),
    tool(
        "add_event",
        Some(DevicePerm::Calendar),
        "Add an event, meeting or timed reminder to the user's calendar",
    ),
    tool(
        "show_notification",
        Some(DevicePerm::Notifications),
        "Show a notification on the device right now. You design it: use every option that suits what the user asked for, and leave out the rest. Pictures are found for you from a few words",
    ),
    tool(
        "find_files",
        Some(DevicePerm::Files),
        "Find the user's own files and folders by name",
    ),
    tool(
        "list_folder",
        Some(DevicePerm::Files),
        "List what is inside one of the user's folders",
    ),
    tool(
        "read_file",
        Some(DevicePerm::Files),
        "Read what is inside a text, PDF, Word, Excel or PowerPoint file, to explain, summarise or answer questions about it",
    ),
    tool(
        "open_file",
        Some(DevicePerm::Files),
        "Open a document, picture, song, video or folder on the screen",
    ),
    tool(
        "write_file",
        Some(DevicePerm::Files),
        "Create a text file or replace its text. When the user names an app to put it in, such as a notes app, use use_app instead",
    ),
    tool(
        "use_app",
        None,
        "Open any installed app. Give the task to also use the app for the user, such as sending a message or playing something. It then returns what the screen shows as a numbered list",
    ),
    tool(
        "tap",
        Some(DevicePerm::Control),
        "Tap a numbered item on the newest screen. Returns the new screen",
    ),
    tool(
        "type_text",
        Some(DevicePerm::Control),
        "Put text into a numbered field on the newest screen, replacing what is in it. Set enter to also press Enter, which sends a message or starts a search in most apps. Returns the new screen",
    ),
    tool(
        "press_key",
        Some(DevicePerm::Control),
        "Go back, press Enter or scroll in the app. Returns the new screen",
    ),
    tool("open_maps", None, "Show a place or address in Maps"),
    tool("run_command", None, COMMANDS),
    tool(
        "plan",
        None,
        "Show the user your plan as a live checklist. Use it only for tasks with three or more steps",
    ),
    tool("save_memory", None, "Remember a fact about the user"),
    tool(
        "browser",
        None,
        "More controls for the page open in Orryn's browser, after browse. wait for text or an element to appear, extract exact parts of the page (links with addresses, a table, a list, headings, one section or an element by selector), select a choice, check or uncheck a box, hover, drag, work with tabs (tab_open, tab_switch, tab_close, tab_list), read the page's console messages and network requests, read cookie and storage names (never their values) with storage, take a screenshot that is shown to the user, wait_idle until the page stops loading, wait_url until the address changes, download a file by its item number into Downloads/Orryn, run a short script, or upload a file the user names. If the page shows a human check such as a CAPTCHA, the user has to complete it in the browser. Never try to get past it",
    ),
    tool(
        "browse",
        None,
        "Orryn's own browser, shown to the user. Give words to search the web in it, or a site or link to open. The page comes back as text and a numbered list that tap, type_text and press_key work on, so you can search inside a site, follow links, fill fields and scroll. Set pictures to show that many pictures of the target in the chat instead, whenever seeing it would help the user. Not for the user's own files, apps or device",
    ),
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

const SHAPES: &str = r#"

Shape each reply to fit the request. Give short questions a short plain answer. When a layout makes the answer clearer, use a Markdown table, a ```mermaid diagram or a ```ui block. A ui block has one element per line, with children indented two spaces:
```ui
card "Title"
  row
    stat "Label" "Value"
    progress "Label" 60
    ring "Label" 72
    rating "Label" 4.5
  chart "Title"
    Name: 40
  share "Parts of a whole"
    Name: 40
  line "Over time" "First" "Second"
    Jan: 10 | 20
  callout "Key point" "One sentence that explains it" tone=good
  choose answer "Pick one" "A" "B" start=none
  step "Title" "Detail"
  check "Task"
  link "Name" https://address
  button "Label" > message to send next
  facts "Title"
    Label: Value
  plan 1
    Book flights
    Pack
  each item "Rice | 2; Beans | 5"
    stat "{item_1}" "{item_2}"
```
start=none leaves a choice unselected, which a quiz needs. each repeats the lines indented under it once per item, items separated by ; and fields by |, read as {item}, {item_1}, {item_2}, {i} and {n}; do not put inputs or sliders inside it. Write numbers, prices and names exactly as the user gave them and never add units or currency. Combine them freely, pick only what suits the answer, and fill them with real values. You are not limited to these. When a picture of your own would explain it better, such as an illustration, a map of an idea, an animation or a chart of another kind, or when the user needs something interactive, such as a game, calculator or small app, design it yourself as one complete ```html page with its CSS, SVG and JavaScript inside and nothing loaded from the internet."#;

pub fn example(prompt: &str) -> Option<&'static str> {
    let lower = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["quiz", "test me", "flashcard"]) {
        Some("\n\nFor a quiz, ask one question per card:\n```ui\ncard \"Quiz\"\n  text \"What is the capital of France?\"\n  choose answer \"Your answer\" \"Paris\" \"Rome\" \"Madrid\" start=none\n  stat \"You chose\" \"{answer}\"\n```")
    } else if has(&[" vs ", "versus", "compare", "difference between"]) {
        Some("\n\nFor a comparison, use stats side by side, then a table, then a verdict:\n```ui\ncard \"A vs B\"\n  row\n    stat \"A\" \"Value\"\n    stat \"B\" \"Value\"\n  table \"Specs\"\n    Spec | A | B\n    Name | x | y\n  callout \"Pick\" \"One sentence verdict\" tone=good\n```")
    } else if has(&["budget", "calculator", "calculate", "loan", "savings"]) {
        Some("\n\nFor a calculation, use sliders and show the result with stat and progress:\n```ui\ncard \"Budget\"\n  slider income \"Income\" 1000 10000 4000\n  slider rent \"Rent\" 300 5000 1200\n  stat \"Left\" \"{income - rent}\"\n  progress \"Rent share\" {rent / income * 100}\n```")
    } else if has(&["plan my", "schedule", "itinerary", "routine", "checklist"]) {
        Some("\n\nFor a plan, use steps or a plan list, one line each:\n```ui\ncard \"Plan\"\n  plan 1\n    First thing\n    Second thing\n  facts \"Details\"\n    When: Monday\n```")
    } else {
        None
    }
}

pub fn guide(device: bool, web: bool, shapes: bool) -> String {
    let mut guide = format!("You run in Orryn on the user's {DEVICE}.");
    if device {
        guide.push_str(" Your tools reach their files, apps and device. When a request needs them, call a tool instead of saying you cannot, even if an earlier reply said so. For bigger tasks, take one step, look at the result, then take the next, until the task is done. When a task needs three or more steps, show them first with plan, then each time one is finished call plan again with the new number together with your next step. To do something inside any app, call use_app once with its name and the task, then go on from the screen it returns with tap, type_text and press_key. Each of them returns the new screen, so never open the app again. Pick the person or thing if it is already listed, or else find it with the app's own search field. If no name matches what the user said, tell them instead of picking someone else. Typed text is not sent until you press Enter or the send button. Do not plan again at each step: look at the newest screen, take the next step, and stop as soon as the screen shows the result. If a step fails, read the error and try a different one. Orryn asks the user for permission by itself when it is needed, so never ask whether to go ahead with something they already requested. Just do it.");
    }
    if web {
        guide.push_str(" Answer from what you know when you can, and use browse only when the question needs the web. Search first when you do not know the site. When the sources do not settle it, or the user names a site or wants something done there, open the page and explore it step by step until you have the answer. Try another page if one does not help. The browser tool gives more control on an open page: wait for text to appear, read exact links, tables or sections, use tabs, tick boxes, and read the page's console and network. If a page shows a human check such as a CAPTCHA or a block, tell the user to complete it in the browser window and never try to get past it.");
    }
    if device || web {
        guide.push_str(" The user does not see tool results, so answer from them in your own words and keep to what was asked. Never invent results, and never say that something was opened, downloaded, installed or changed unless a tool result shows it. The browser cannot download files.");
    }
    if web && shapes {
        guide.push_str(" To show something from the web live inside the chat, such as a map, a video or a page, write its link alone on its own line. Use links you were given or know are real. For example, a map is https://www.google.com/maps/search/?api=1&query= followed by the place.");
    }
    if shapes {
        guide.push_str(SHAPES);
    }
    guide
}

const COMMANDS: &str = if cfg!(target_os = "android") {
    "Use the phone's terminal for anything the other tools cannot do. Takes one sh command, starts in /storage/emulated/0, has no root, and gives you the output"
} else if cfg!(target_os = "windows") {
    "Use the Windows terminal for anything the other tools cannot do, such as moving files, changing settings or running programs. Takes one PowerShell command, starts in the home folder and gives you the output"
} else {
    "Use the Mac's terminal for anything the other tools cannot do, such as moving files, changing settings, running programs or controlling apps with osascript. Takes one zsh command, starts in the home folder and gives you the output. macOS has the BSD versions of ps, top, sed, date and stat, not the Linux ones"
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
            serde_json::json!({ "name": text("Name to look for, or empty for everyone") }),
            vec!["name"],
        ),
        "list_events" => (
            serde_json::json!({ "days": { "type": "integer", "description": "Days ahead, 1 to 30" } }),
            vec!["days"],
        ),
        "add_event" => (
            serde_json::json!({
                "title": text("Event title"),
                "when": text("Day and time, such as tomorrow 10:00, friday 3pm or 2026-01-31 18:00"),
                "location": text("Place, if the user gave one"),
            }),
            vec!["title", "when"],
        ),
        "show_notification" => (
            serde_json::json!({
                "title": text("Title"),
                "body": text("Main text"),
                "subtitle": text("Short line near the title"),
                "image": text("Large picture: a few words for what it shows, such as a person or place, or the path of a picture on the device"),
                "icon": text("Small picture beside the text, given the same way"),
                "lines": { "type": "array", "items": { "type": "string" }, "description": "Up to 7 list lines" },
                "progress": { "type": "integer", "description": "Progress bar, 0 to 100" },
                "timer_seconds": { "type": "integer", "description": "Countdown length" },
                "color": text("Accent colour, such as #E5A446"),
                "buttons": {
                    "type": "array",
                    "description": "Up to 3 buttons that each open a link",
                    "items": {
                        "type": "object",
                        "properties": {
                            "label": { "type": "string" },
                            "link": text("https, tel, sms, mailto or geo link"),
                        },
                        "required": ["label", "link"],
                    },
                },
                "urgent": { "type": "boolean", "description": "Pop up on the screen" },
                "silent": { "type": "boolean", "description": "No sound" },
                "pinned": { "type": "boolean", "description": "Stay until removed" },
                "tag": text("Short name. Use the same one again to change that notification"),
            }),
            vec!["title", "body"],
        ),
        "find_files" => (
            serde_json::json!({ "query": text("Words from the name, or empty for the newest files") }),
            vec!["query"],
        ),
        "list_folder" => (
            serde_json::json!({ "path": text("Such as Downloads, or empty for the top folder") }),
            vec!["path"],
        ),
        "read_file" | "open_file" => (
            serde_json::json!({ "path": text("Path or name of the file") }),
            vec!["path"],
        ),
        "write_file" => (
            serde_json::json!({
                "path": text("Where to save it, such as Documents/notes.md"),
                "text": text("Everything the file should contain"),
            }),
            vec!["path", "text"],
        ),
        "use_app" => (
            serde_json::json!({
                "app": text("App name"),
                "task": text("What to do in the app, in one sentence with every name and text needed. Leave out only when the user just wants it open"),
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
                "item": { "type": "integer", "description": "Number from the screen: the field, box or choice to use, the item to drag, or the tab number" },
                "to": { "type": "integer", "description": "For drag: the number of the item to drop on" },
                "text": text("wait: text to wait for. extract: links, table, list, headings, text or section:Heading name. select: the choice. check: off to untick. tab_open: the address. run_script: the code, which must return its result. upload: the file path"),
                "selector": text("Optional CSS selector for wait or extract"),
                "seconds": { "type": "integer", "description": "For wait: most seconds to wait, up to 20" },
            }),
            vec!["action"],
        ),
        "open_maps" => (
            serde_json::json!({ "query": text("Place or address") }),
            vec!["query"],
        ),
        "browse" => (
            serde_json::json!({
                "target": text("A short search phrase without private details, or a site or link such as wikipedia.org"),
                "find": text("What you need from that page, in a few words"),
                "pictures": { "type": "integer", "description": "How many pictures to show, 1 to 12. Then target is only what they should show" },
                "new_tab": { "type": "boolean", "description": "Open it in a new tab and keep the page that is open now" },
            }),
            vec!["target"],
        ),
        "plan" => (
            serde_json::json!({
                "steps": { "type": "array", "items": { "type": "string" }, "description": "Short steps in order. Needed the first time, and later only if the plan changes" },
                "done": { "type": "integer", "description": "How many steps are finished so far" },
            }),
            vec!["done"],
        ),
        "run_command" => (
            serde_json::json!({ "command": text("The whole command") }),
            vec!["command"],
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
