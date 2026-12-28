use crate::platform::controls as system;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Setting {
    Theme,
    Volume,
    Brightness,
    Wifi,
    Bluetooth,
    BatterySaver,
    LockScreen,
    ScreenOff,
    Flashlight,
    Ringer,
    DoNotDisturb,
    Alarm,
    Window,
    Music,
    Notes,
    Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Switch(&'static str, &'static str),
    Level,
    Choice(&'static [&'static str]),
    Clock,
    Act,
}

pub const PAGES: &[&str] = &[
    "appearance",
    "display",
    "sound",
    "wifi",
    "bluetooth",
    "network",
    "notifications",
    "battery",
    "keyboard",
    "mouse",
    "language",
    "date",
    "storage",
    "accessibility",
    "wallpaper",
    "update",
];

const EVERYWHERE: &[Setting] = &[
    Setting::Theme,
    Setting::Volume,
    Setting::Brightness,
    Setting::Wifi,
    Setting::Bluetooth,
    Setting::BatterySaver,
    Setting::LockScreen,
    Setting::Music,
    Setting::Notes,
];

const ONLY_HERE: &[Setting] = if cfg!(target_os = "android") {
    &[Setting::Flashlight, Setting::Ringer, Setting::DoNotDisturb, Setting::Alarm, Setting::Page]
} else {
    &[Setting::ScreenOff, Setting::Window, Setting::Page]
};

pub const APP: &str = if cfg!(target_os = "macos") { "System Settings" } else { "Settings" };

const STEP: i32 = 15;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done { was: Option<String>, now: String },
    ByHand,
    Allow(&'static str),
    Failed(String),
}

impl Setting {
    pub fn here() -> impl Iterator<Item = Self> {
        EVERYWHERE.iter().chain(ONLY_HERE).copied()
    }

    pub fn named(name: &str) -> Option<Self> {
        let name = name.trim().to_lowercase().replace([' ', '-'], "_");
        Self::here().find(|setting| setting.name() == name || setting.others().contains(&name.as_str()))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Volume => "volume",
            Self::Brightness => "brightness",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::BatterySaver => "battery_saver",
            Self::LockScreen => "lock_screen",
            Self::ScreenOff => "screen_off",
            Self::Flashlight => "flashlight",
            Self::Ringer => "ringer",
            Self::DoNotDisturb => "do_not_disturb",
            Self::Alarm => "alarm",
            Self::Window => "window",
            Self::Music => "music",
            Self::Notes => "meeting_notes",
            Self::Page => "page",
        }
    }

    fn others(self) -> &'static [&'static str] {
        match self {
            Self::Theme => &["dark_mode", "light_mode", "appearance"],
            Self::Volume => &["sound"],
            Self::Wifi => &["wi_fi"],
            Self::BatterySaver => {
                &["low_power", "low_power_mode", "power_saver", "power_saving", "energy_saver"]
            }
            Self::LockScreen => &["lock"],
            Self::Flashlight => &["torch"],
            Self::DoNotDisturb => &["dnd", "focus"],
            Self::Music => &["media", "player", "song"],
            Self::Notes => &["notes", "take_notes", "meeting", "record_meeting"],
            Self::Page => &["settings_page"],
            _ => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => "Theme",
            Self::Volume => "Volume",
            Self::Brightness => "Brightness",
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
            Self::BatterySaver if cfg!(target_os = "macos") => "Low Power Mode",
            Self::BatterySaver if cfg!(target_os = "windows") => "Energy saver",
            Self::BatterySaver => "Battery Saver",
            Self::LockScreen => "Lock screen",
            Self::ScreenOff => "Screen",
            Self::Flashlight => "Flashlight",
            Self::Ringer => "Ringer",
            Self::DoNotDisturb => "Do not disturb",
            Self::Alarm => "Alarm",
            Self::Window => "Window",
            Self::Music => "Music",
            Self::Notes => "Meeting notes",
            Self::Page => "Settings page",
        }
    }

    fn kind(self) -> Kind {
        match self {
            Self::Theme => Kind::Switch("dark", "light"),
            Self::Notes => Kind::Switch("start", "stop"),
            Self::Wifi
            | Self::Bluetooth
            | Self::BatterySaver
            | Self::Flashlight
            | Self::DoNotDisturb => Kind::Switch("on", "off"),
            Self::Volume | Self::Brightness => Kind::Level,
            Self::Ringer => Kind::Choice(&["normal", "vibrate", "silent"]),
            Self::Page => Kind::Choice(PAGES),
            Self::Window => Kind::Choice(&["left", "right", "full", "center", "minimize"]),
            Self::Music => Kind::Choice(&["play", "pause", "next", "previous"]),
            Self::Alarm => Kind::Clock,
            Self::LockScreen | Self::ScreenOff => Kind::Act,
        }
    }

    pub fn interrupts(self) -> bool {
        matches!(self, Self::Wifi | Self::Bluetooth)
    }

    fn page(self) -> &'static str {
        match self {
            Self::Theme => "appearance",
            Self::Brightness => "display",
            Self::Volume | Self::Ringer => "sound",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::BatterySaver => "battery_saver",
            Self::DoNotDisturb => "notifications",
            _ => "",
        }
    }

    pub fn value(self, said: &str) -> Option<String> {
        let said = said.trim().to_lowercase();
        let known = match self.kind() {
            Kind::Switch(on, off) => match said.as_str() {
                "toggle" | "switch" | "flip" => "toggle",
                "on" | "true" | "yes" | "enable" | "enabled" => on,
                "off" | "false" | "no" | "disable" | "disabled" => off,
                other if other == on => on,
                other if other == off => off,
                _ => return None,
            },
            Kind::Level => match said.as_str() {
                "up" | "down" => return Some(said),
                "mute" | "unmute" if self == Self::Volume => return Some(said),
                "off" if self == Self::Volume => "mute",
                "on" if self == Self::Volume => "unmute",
                "max" | "full" => "100",
                "min" => "0",
                other => {
                    let level: f32 = other.trim_end_matches('%').trim().parse().ok()?;
                    return (0.0..=100.0).contains(&level).then(|| format!("{level:.0}"));
                }
            },
            Kind::Choice(all) => {
                let said = match said.as_str() {
                    "wi-fi" => "wifi",
                    "stop" => "pause",
                    "resume" | "on" => "play",
                    "skip" => "next",
                    "back" => "previous",
                    other => other,
                };
                return all.iter().find(|one| **one == said).map(|one| one.to_string());
            }
            Kind::Clock => return clock(&said),
            Kind::Act => "",
        };
        Some(known.to_string())
    }

    pub fn takes(self) -> String {
        match self.kind() {
            Kind::Switch(on, off) => format!("{on}, {off} or toggle"),
            Kind::Level => "0 to 100, up or down".into(),
            Kind::Choice(all) => format!("one of {}", all.join(", ")),
            Kind::Clock => "only a time, such as 07:30. It rings the next time it is that time. For a later day use add_event".into(),
            Kind::Act => "left empty".into(),
        }
    }

    pub fn doing(self, value: &str) -> String {
        match (self, value) {
            (Self::LockScreen, _) => "Locking the screen…".into(),
            (Self::ScreenOff, _) => "Turning the screen off…".into(),
            (Self::Page, page) => format!("Opening the {page} settings…"),
            (Self::Window, _) => "Moving the window…".into(),
            (Self::Music, _) => "Telling the music player…".into(),
            (Self::Notes, "stop") => "Stopping the notes…".into(),
            (Self::Notes, _) => "Starting the notes…".into(),
            (Self::Alarm, time) => format!("Setting an alarm for {time}…"),
            (_, "toggle") => format!("Switching {}…", self.label()),
            _ => format!("Setting {} to {value}…", self.label()),
        }
    }

    fn change(self, value: &str) -> Outcome {
        if self == Self::Page {
            return if system::page(value) {
                Outcome::Done { was: None, now: value.into() }
            } else {
                Outcome::Failed(format!("There is no {value} settings page here."))
            };
        }
        if self == Self::Notes {
            return match crate::notes::order(value) {
                Ok(now) => Outcome::Done { was: None, now },
                Err(why) => Outcome::Failed(why),
            };
        }
        let was = system::state(self.name());
        let target = match self.target(value, was.as_deref()) {
            Some(target) => target,
            None => return self.by_hand(),
        };
        if matches!(self.kind(), Kind::Switch(..)) && was.as_deref() == Some(target.as_str()) {
            return Outcome::Done { was, now: target };
        }
        match system::set(self.name(), &target) {
            Ok(system::Set::Done) => {
                let now = match self.kind() {
                    Kind::Level => system::state(self.name()).unwrap_or(target),
                    _ => target,
                };
                Outcome::Done { was, now }
            }
            Ok(system::Set::Allow) => Outcome::Allow(self.label()),
            Ok(system::Set::Unable) => self.by_hand(),
            Err(why) => Outcome::Failed(why),
        }
    }

    fn target(self, value: &str, was: Option<&str>) -> Option<String> {
        match (self.kind(), value) {
            (Kind::Switch(on, off), "toggle") => Some(if was? == on { off } else { on }.into()),
            (Kind::Level, "up" | "down") if self != Self::Volume => {
                let now: i32 = was?.parse().ok()?;
                let step = if value == "up" { STEP } else { -STEP };
                Some((now + step).clamp(0, 100).to_string())
            }
            _ => Some(value.to_string()),
        }
    }

    fn by_hand(self) -> Outcome {
        match self {
            Self::Music => Outcome::Failed("No music player answered. Open one with use_app and start the music there.".into()),
            Self::Alarm => Outcome::Failed("No clock app took the alarm. Open the clock app with use_app and set it there.".into()),
            _ if system::page(self.page()) => Outcome::ByHand,
            _ => Outcome::Failed(format!("{} cannot be changed on this device.", self.label())),
        }
    }

    fn done(self, now: &str) -> Option<(String, String)> {
        let (title, told) = match (self, now) {
            (Self::Alarm, time) => (
                format!("Alarm set for {time}"),
                format!("The alarm is set in the clock app. It rings the next time it is {time}."),
            ),
            (Self::Music, "play") => ("Music playing".into(), "The music is playing.".into()),
            (Self::Music, "pause") => ("Music paused".into(), "The music is paused.".into()),
            (Self::Music, "next") => ("Next song".into(), "The player went to the next song.".into()),
            (Self::Music, _) => ("Previous song".into(), "The player went back a song.".into()),
            (Self::Notes, "stop") => (
                "Notes stopped".into(),
                format!("The notes stopped. The written notes open as a chat in the project {}.", crate::notes::PLACE),
            ),
            (Self::Notes, _) => (
                "Taking notes".into(),
                "The notes have started. Orryn writes down what the microphone hears until the user says to stop or taps Stop.".into(),
            ),
            _ if self.kind() == Kind::Act => (self.label().into(), "Done.".into()),
            _ => return None,
        };
        Some((title, told))
    }

    pub fn run(self, value: &str) -> crate::tools::ToolOutput {
        let label = self.label();
        let changed = self.change(value);
        let plain = match &changed {
            Outcome::Done { now, .. } => self.done(now),
            _ => None,
        };
        let (title, ok, told, shown) = match changed {
            Outcome::Done { now, .. } if self == Self::Page => (
                "Settings page opened".to_string(),
                true,
                format!("The {now} settings page is open. To change something on it, call use_app with app \"{APP}\" and the task."),
                format!("The {now} settings are open."),
            ),
            Outcome::Done { was, now } => {
                if let Some((title, told)) = plain {
                    return output(title, true, told.clone(), told);
                }
                let before = was
                    .filter(|was| *was != now)
                    .map_or(String::new(), |was| format!(" It was {was} before; set it to {was} to go back."));
                (
                    format!("{label}: {now}"),
                    true,
                    format!("{label} is now {now}.{before}"),
                    format!("{label} is now {now}."),
                )
            }
            Outcome::ByHand => (
                format!("{label} settings opened"),
                true,
                format!("Not changed yet. This device only lets {label} be changed on its settings page, which is open now. Call use_app with app \"{APP}\" and the task, then press the switch there."),
                format!("{label} can be changed on the settings page that is open now."),
            ),
            Outcome::Allow(label) => {
                let text = format!("Not changed. The user first has to allow Orryn to change {label} on the settings page that opened, once. Then ask again.");
                (format!("{label} needs your OK"), false, text.clone(), text)
            }
            Outcome::Failed(why) => (format!("{label} not changed"), false, why.clone(), why),
        };
        output(title, ok, told, shown)
    }
}

fn output(title: String, ok: bool, told: String, shown: String) -> crate::tools::ToolOutput {
    crate::tools::ToolOutput {
        summary_label: title,
        detail: shown.clone(),
        ok,
        llm_context: told,
        fallback_reply: shown,
        ui_blocks: Vec::new(),
    }
}

fn clock(said: &str) -> Option<String> {
    let said = said.replace("a.m.", "am").replace("p.m.", "pm").replace(' ', "").replace('.', ":");
    let (time, half) = said.split_at(said.find(char::is_alphabetic).unwrap_or(said.len()));
    let time = if time.contains(':') { time.to_string() } else { format!("{time}:00") };
    let read = if half.is_empty() {
        chrono::NaiveTime::parse_from_str(&time, "%H:%M")
    } else {
        chrono::NaiveTime::parse_from_str(&format!("{time}{half}"), "%I:%M%p")
    };
    read.ok().map(|time| time.format("%H:%M").to_string())
}

pub fn schema() -> serde_json::Value {
    let names: Vec<&str> = Setting::here().map(Setting::name).collect();
    let own = if cfg!(target_os = "android") {
        "alarm: only a time such as 07:30; ringer: normal, vibrate, silent"
    } else {
        "window: left, right, full, center, minimize"
    };
    serde_json::json!({
        "setting": { "type": "string", "enum": names },
        "value": {
            "type": "string",
            "description": format!(
                "theme: light, dark; volume, brightness: 0 to 100, up, down; music: play, pause, next, previous; meeting_notes: start, stop; {own}; page: such as display; others: on, off, toggle"
            ),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::Setting;

    #[test]
    fn values_are_read_the_way_models_write_them() {
        for (setting, said, meant) in [
            (Setting::Theme, "Light", Some("light")),
            (Setting::Theme, "on", Some("dark")),
            (Setting::Theme, "toggle", Some("toggle")),
            (Setting::Theme, "blue", None),
            (Setting::Volume, "40%", Some("40")),
            (Setting::Volume, "off", Some("mute")),
            (Setting::Volume, "140", None),
            (Setting::Brightness, "max", Some("100")),
            (Setting::Brightness, "mute", None),
            (Setting::Wifi, "TRUE", Some("on")),
            (Setting::BatterySaver, "enabled", Some("on")),
            (Setting::Page, "Wi-Fi", Some("wifi")),
            (Setting::Page, "passwords", None),
            (Setting::LockScreen, "", Some("")),
            (Setting::Music, "Resume", Some("play")),
            (Setting::Music, "back", Some("previous")),
            (Setting::Music, "louder", None),
            (Setting::Notes, "On", Some("start")),
            (Setting::Notes, "Stop", Some("stop")),
            (Setting::Notes, "tomorrow", None),
            (Setting::Alarm, "7", Some("07:00")),
            (Setting::Alarm, "7:30 PM", Some("19:30")),
            (Setting::Alarm, "6.45", Some("06:45")),
            (Setting::Alarm, "12 a.m.", Some("00:00")),
            (Setting::Alarm, "25:00", None),
            (Setting::Alarm, "Monday 7am", None),
        ] {
            assert_eq!(setting.value(said).as_deref(), meant, "{setting:?} {said}");
        }
    }

    #[test]
    fn a_switch_flips_and_a_level_moves_from_where_it_is() {
        assert_eq!(Setting::Theme.target("toggle", Some("dark")).as_deref(), Some("light"));
        assert_eq!(Setting::Theme.target("toggle", Some("light")).as_deref(), Some("dark"));
        assert_eq!(Setting::Theme.target("toggle", None), None);
        assert_eq!(Setting::Brightness.target("up", Some("95")).as_deref(), Some("100"));
        assert_eq!(Setting::Brightness.target("down", Some("50")).as_deref(), Some("35"));
        assert_eq!(Setting::Volume.target("up", None).as_deref(), Some("up"));
    }

    #[test]
    fn every_setting_offered_here_is_found_by_its_name() {
        for setting in Setting::here() {
            assert_eq!(Setting::named(setting.name()), Some(setting));
        }
        assert_eq!(Setting::named("Dark mode"), Some(Setting::Theme));
        assert_eq!(Setting::named("Low Power Mode"), Some(Setting::BatterySaver));
        assert_eq!(Setting::named("password"), None);
    }
}
