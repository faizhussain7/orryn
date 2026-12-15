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
        "Show a notification on the device right now",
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
        "Create a text file or replace its text. The user approves it first",
    ),
    tool("open_app", None, "Open an installed app by its name"),
    tool("open_maps", None, "Show a place or address in Maps"),
    tool("run_command", None, COMMANDS),
    tool("save_memory", None, "Remember a fact about the user"),
];

pub const GUIDE: &str = if cfg!(target_os = "android") {
    "You run in Orryn on the user's Android phone, and your tools reach their files, apps and device. When a request needs them, call a tool instead of saying you cannot. For bigger tasks, take one step, look at the result, then take the next."
} else if cfg!(target_os = "windows") {
    "You run in Orryn on the user's Windows PC, and your tools reach their files, apps and device. When a request needs them, call a tool instead of saying you cannot. For bigger tasks, take one step, look at the result, then take the next."
} else {
    "You run in Orryn on the user's Mac, and your tools reach their files, apps and device. When a request needs them, call a tool instead of saying you cannot. For bigger tasks, take one step, look at the result, then take the next."
};

const COMMANDS: &str = if cfg!(target_os = "android") {
    "Use the phone's terminal for anything the other tools cannot do. Takes one sh command, starts in /storage/emulated/0, has no root, and returns the output. The user approves commands that change things"
} else if cfg!(target_os = "windows") {
    "Use the Windows terminal for anything the other tools cannot do, such as moving files, changing settings or running programs. Takes one PowerShell command, starts in the home folder and returns the output. The user approves commands that change things"
} else {
    "Use the Mac's terminal for anything the other tools cannot do, such as moving files, changing settings, running programs or controlling apps with osascript. Takes one zsh command, starts in the home folder and returns the output. The user approves commands that change things"
};

pub(super) const PHONE_FACTS: &[&str] = &["sim", "sensors", "camera_and_microphone"];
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
    } else if has(&["memor", "vault"]) {
        ToolCall::ListMemories
    } else if has(&["sim", "carrier"]) {
        ToolCall::PhoneStatus
    } else if has(&[
        "battery", "storage", "network", "wifi", "disk", "device", "status", "ram",
    ]) {
        ToolCall::DeviceStatus
    } else {
        return None;
    })
}

pub fn about_device(prompt: &str) -> bool {
    const CUES: &[&str] = &[
        "permission",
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
    const ASKS: &[&str] = &["open", "launch", "remind", "remember", "notify", "run"];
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

pub fn openai_tool_schemas() -> Vec<Value> {
    TOOLS
        .iter()
        .filter(|spec| offered_here(spec.name))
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

fn tool_parameters_schema(name: &str) -> Value {
    let text = |hint: &str| serde_json::json!({ "type": "string", "description": hint });
    let (properties, required) = match name {
        "device_info" => {
            let mut facts = FACTS.to_vec();
            if ON_PHONE {
                facts.extend(PHONE_FACTS);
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
            serde_json::json!({ "title": text("Title"), "body": text("Text") }),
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
        "open_app" => (
            serde_json::json!({ "name": text("App name") }),
            vec!["name"],
        ),
        "open_maps" => (
            serde_json::json!({ "query": text("Place or address") }),
            vec!["query"],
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
pub(super) const HAS_PEOPLE: bool = ON_PHONE || cfg!(target_os = "macos");

pub(super) fn offered_here(name: &str) -> bool {
    match name {
        "find_contacts" | "list_events" | "add_event" => HAS_PEOPLE,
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
