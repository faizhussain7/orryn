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
    Window,
    Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Switch(&'static str, &'static str),
    Level,
    Choice(&'static [&'static str]),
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
];

const ONLY_HERE: &[Setting] = if cfg!(target_os = "android") {
    &[Setting::Flashlight, Setting::Ringer, Setting::DoNotDisturb, Setting::Page]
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
            Self::Window => "window",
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
            Self::Window => "Window",
            Self::Page => "Settings page",
        }
    }

    fn kind(self) -> Kind {
        match self {
            Self::Theme => Kind::Switch("dark", "light"),
            Self::Wifi
            | Self::Bluetooth
            | Self::BatterySaver
            | Self::Flashlight
            | Self::DoNotDisturb => Kind::Switch("on", "off"),
            Self::Volume | Self::Brightness => Kind::Level,
            Self::Ringer => Kind::Choice(&["normal", "vibrate", "silent"]),
            Self::Page => Kind::Choice(PAGES),
            Self::Window => Kind::Choice(&["left", "right", "full", "center", "minimize"]),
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
                let said = said.replace("wi-fi", "wifi");
                return all.iter().find(|one| **one == said).map(|one| one.to_string());
            }
            Kind::Act => "",
        };
        Some(known.to_string())
    }

    pub fn takes(self) -> String {
        match self.kind() {
            Kind::Switch(on, off) => format!("{on}, {off} or toggle"),
            Kind::Level => "0 to 100, up or down".into(),
            Kind::Choice(all) => format!("one of {}", all.join(", ")),
            Kind::Act => "left empty".into(),
        }
    }

    pub fn doing(self, value: &str) -> String {
        match (self, value) {
            (Self::LockScreen, _) => "Locking the screen…".into(),
            (Self::ScreenOff, _) => "Turning the screen off…".into(),
            (Self::Page, page) => format!("Opening the {page} settings…"),
            (Self::Window, _) => "Moving the window…".into(),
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
        if system::page(self.page()) {
            Outcome::ByHand
        } else {
            Outcome::Failed(format!("{} cannot be changed on this device.", self.label()))
        }
    }

    pub fn run(self, value: &str) -> crate::tools::ToolOutput {
        let label = self.label();
        let (title, ok, told, shown) = match self.change(value) {
            Outcome::Done { now, .. } if self == Self::Page => (
                "Settings page opened".to_string(),
                true,
                format!("The {now} settings page is open. To change something on it, call use_app with app \"{APP}\" and the task."),
                format!("The {now} settings are open."),
            ),
            Outcome::Done { .. } if self.kind() == Kind::Act => {
                (label.to_string(), true, "Done.".into(), "Done.".into())
            }
            Outcome::Done { was, now } => {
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
        crate::tools::ToolOutput {
            summary_label: title,
            detail: shown.clone(),
            ok,
            llm_context: told,
            fallback_reply: shown,
            ui_blocks: Vec::new(),
        }
    }
}

pub fn schema() -> serde_json::Value {
    let names: Vec<&str> = Setting::here().map(Setting::name).collect();
    let own = if cfg!(target_os = "android") {
        "ringer: normal, vibrate, silent"
    } else {
        "window in front: left, right, full, center, minimize"
    };
    serde_json::json!({
        "setting": { "type": "string", "enum": names },
        "value": {
            "type": "string",
            "description": format!(
                "theme: light, dark; volume, brightness: 0 to 100, up, down; {own}; page: such as display; others: on, off; or toggle"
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
