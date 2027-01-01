use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::bench;
use crate::tools::ToolCall;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Power {
    Files,
    Changes,
    Web,
    Apps,
    Personal,
    Services,
    Devices,
    Commands,
}

pub type Limits = BTreeSet<Power>;

const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

impl Power {
    pub const ALL: [Self; 8] =
        [Self::Files, Self::Changes, Self::Web, Self::Apps, Self::Personal, Self::Services, Self::Devices, Self::Commands];

    pub fn title(self) -> &'static str {
        match self {
            Self::Files => "Read my files",
            Self::Changes => "Save and change files",
            Self::Web => "Use the web",
            Self::Apps => "Use apps and settings",
            Self::Personal => "See personal things",
            Self::Services => "Use my services",
            Self::Devices => "Use my other devices",
            Self::Commands if PHONE => "Set routines",
            Self::Commands => "Run commands",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Files => "Find and open files and folders on this device",
            Self::Changes => "Make new files and change the ones that are there",
            Self::Web => "Search, read pages and use Orryn's browser",
            Self::Apps => "Open and use apps on the screen. An app can show files and sites too",
            Self::Personal => "Contacts, calendar, photos, place, clipboard, saved documents, memories and chats",
            Self::Services => "The services you connected",
            Self::Devices => "Ask Orryn on your other devices to do a part",
            Self::Commands if PHONE => "Plan work that Orryn does later by itself",
            Self::Commands => "Run and check things in the terminal, and set routines for later",
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::Files => "read your files",
            Self::Changes => "save or change files",
            Self::Web => "use the web",
            Self::Apps => "use apps and settings",
            Self::Personal => "see personal things",
            Self::Services => "use your services",
            Self::Devices => "use your other devices",
            Self::Commands if PHONE => "set routines",
            Self::Commands => "run commands",
        }
    }

    pub fn off(self, limits: &Limits) -> bool {
        limits.contains(&self) || self == Self::Commands && !limits.is_empty()
    }
}

pub fn needs(call: &ToolCall, on_web: bool) -> &'static [Power] {
    use crate::screen::steps::Step;
    let kept = |path: &str| bench::inner(path).is_some();
    match call {
        ToolCall::Control { steps, .. } if on_web && steps.iter().any(|step| matches!(step, Step::Open(_))) => &[Power::Web, Power::Apps],
        _ if on_web => &[Power::Web],
        ToolCall::WebSearch(_)
        | ToolCall::ReadPage { .. }
        | ToolCall::Browse { .. }
        | ToolCall::Browser { .. }
        | ToolCall::FindPictures { .. } => &[Power::Web],
        ToolCall::ReadFile { path, .. }
        | ToolCall::ListFolder { path, .. }
        | ToolCall::OpenFile { path }
        | ToolCall::SearchText { place: path, .. }
        | ToolCall::FindName { place: path, .. }
            if kept(path) && !bench::private(path) =>
        {
            &[]
        }
        ToolCall::WriteFile { path, .. } | ToolCall::EditFile { path, .. } if kept(path) => &[],
        ToolCall::ReadFile { .. }
        | ToolCall::ListFolder { .. }
        | ToolCall::OpenFile { .. }
        | ToolCall::SearchText { .. }
        | ToolCall::FindName { .. }
        | ToolCall::FindFiles { .. } => &[Power::Files],
        ToolCall::WriteFile { .. } => &[Power::Changes],
        ToolCall::EditFile { .. } | ToolCall::Trial(_) => &[Power::Files, Power::Changes],
        ToolCall::Routine(wish) if wish.lists() => &[],
        ToolCall::RunCommand(_) | ToolCall::CommandOutput(_) | ToolCall::CheckCode { .. } | ToolCall::Routine(_) => &[Power::Commands],
        ToolCall::UseApp { .. }
        | ToolCall::OpenApp { .. }
        | ToolCall::OpenMaps { .. }
        | ToolCall::Control { .. }
        | ToolCall::Step(_)
        | ToolCall::Screenshot { .. }
        | ToolCall::ChangeSetting { .. } => &[Power::Apps],
        ToolCall::SearchContacts { .. }
        | ToolCall::ListCalendar { .. }
        | ToolCall::DraftCalendarEvent { .. }
        | ToolCall::GetLocation
        | ToolCall::ListPhotos { .. }
        | ToolCall::BluetoothStatus
        | ToolCall::PhoneStatus
        | ToolCall::ReadClipboard
        | ToolCall::SaveMemory { .. }
        | ToolCall::ListMemories
        | ToolCall::SavedDocument { .. }
        | ToolCall::SavedPhoto { .. }
        | ToolCall::SearchChats { .. } => &[Power::Personal],
        ToolCall::Service(_) => &[Power::Services],
        ToolCall::AskDevice { .. } => &[Power::Devices],
        ToolCall::DeviceStatus
        | ToolCall::SensorsStatus
        | ToolCall::HardwareStatus
        | ToolCall::SendReminder { .. }
        | ToolCall::Plan { .. }
        | ToolCall::AskUser { .. }
        | ToolCall::AskHelper { .. }
        | ToolCall::NotConnected(_)
        | ToolCall::ListPermissions
        | ToolCall::RequestPermission { .. }
        | ToolCall::ListTools
        | ToolCall::FindTools { .. }
        | ToolCall::Skill { .. }
        | ToolCall::Code { .. } => &[],
    }
}

pub fn told(limits: &Limits) -> String {
    let off: Vec<&str> = Power::ALL.into_iter().filter(|power| power.off(limits)).map(Power::words).collect();
    match &off[..] {
        [] => "It may use everything Orryn may use".into(),
        [one] => format!("It may not {one}"),
        [first @ .., last] => format!("It may not {} or {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::steps::Step;
    use crate::tools::Run;

    #[test]
    fn a_command_is_off_as_soon_as_anything_else_is() {
        assert!(!Power::Commands.off(&Limits::new()));
        for power in Power::ALL {
            let limits = Limits::from([power]);
            assert!(power.off(&limits) && Power::Commands.off(&limits), "{power:?}");
        }
        assert!(!Power::Files.off(&Limits::from([Power::Web])));
    }

    #[test]
    fn what_a_call_needs_follows_what_it_can_reach() {
        let read = |path: &str| ToolCall::ReadFile { path: path.into(), part: 0 };
        let write = |path: &str| ToolCall::WriteFile { path: path.into(), text: String::new() };
        let open = ToolCall::Control { steps: vec![Step::Open("Notes".into())], problem: String::new() };
        assert_eq!(needs(&read("Documents/a.txt"), false), [Power::Files]);
        assert_eq!(needs(&write("Documents/a.txt"), false), [Power::Changes]);
        assert_eq!(needs(&write("@bench/a.txt"), false), []);
        assert_eq!(needs(&open, false), [Power::Apps]);
        assert_eq!(needs(&open, true), [Power::Web, Power::Apps]);
        assert_eq!(needs(&ToolCall::RunCommand(Run::default()), false), [Power::Commands]);
        assert_eq!(needs(&ToolCall::DeviceStatus, false), []);
    }

    #[test]
    fn limits_are_told_in_one_plain_line() {
        assert_eq!(told(&Limits::new()), "It may use everything Orryn may use");
        assert_eq!(told(&Limits::from([Power::Commands])), "It may not run commands");
        assert_eq!(told(&Limits::from([Power::Web, Power::Files])), "It may not read your files, use the web or run commands");
    }
}
