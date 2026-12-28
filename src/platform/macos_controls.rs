use std::ffi::{CStr, c_char, c_int, c_void};
use std::process::{Command, Stdio};

use objc2_foundation::{NSBundle, NSString};

use super::controls::Set;

const LAZY: c_int = 1;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

const LOOK: &CStr = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
const DISPLAY: &CStr = c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const BLUETOOTH: &CStr = c"/System/Library/Frameworks/IOBluetooth.framework/IOBluetooth";
const LOGIN: &CStr = c"/System/Library/PrivateFrameworks/login.framework/login";

macro_rules! system {
    ($library:expr, $name:expr, $kind:ty) => {{
        let found = unsafe {
            let library = dlopen($library.as_ptr(), LAZY);
            if library.is_null() { std::ptr::null_mut() } else { dlsym(library, $name.as_ptr()) }
        };
        (!found.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, $kind>(found) })
    }};
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).stderr(Stdio::null()).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn dark() -> Option<bool> {
    system!(LOOK, c"SLSGetAppearanceThemeLegacy", extern "C" fn() -> bool).map(|dark| dark())
}

fn set_dark(on: bool) -> bool {
    if let Some(set) = system!(LOOK, c"SLSSetAppearanceThemeLegacy", extern "C" fn(bool)) {
        set(on);
        if dark() == Some(on) {
            return true;
        }
    }
    let line = format!(
        "tell application \"System Events\" to tell appearance preferences to set dark mode to {on}"
    );
    output("/usr/bin/osascript", &["-e", &line]).is_some()
}

fn brightness() -> Option<u8> {
    let read = system!(DISPLAY, c"DisplayServicesGetBrightness", extern "C" fn(u32, *mut f32) -> c_int)?;
    let mut level = 0f32;
    (read(unsafe { CGMainDisplayID() }, &mut level) == 0).then(|| (level * 100.0).round() as u8)
}

fn set_brightness(level: u8) -> bool {
    system!(DISPLAY, c"DisplayServicesSetBrightness", extern "C" fn(u32, f32) -> c_int)
        .is_some_and(|set| set(unsafe { CGMainDisplayID() }, f32::from(level) / 100.0) == 0)
}

fn volume() -> Option<String> {
    let said = output(
        "/usr/bin/osascript",
        &["-e", "set v to get volume settings", "-e", "(output volume of v as text) & \" \" & (output muted of v)"],
    )?;
    let (level, muted) = said.split_once(' ')?;
    level.parse::<u8>().ok()?;
    Some(if muted == "true" { "mute".into() } else { level.into() })
}

fn wifi_port() -> Option<String> {
    let ports = output("/usr/sbin/networksetup", &["-listallhardwareports"])?;
    let mut lines = ports.lines();
    lines.find(|line| matches!(*line, "Hardware Port: Wi-Fi" | "Hardware Port: AirPort"))?;
    lines.next()?.strip_prefix("Device: ").map(str::to_string)
}

fn wifi(port: &str) -> Option<bool> {
    output("/usr/sbin/networksetup", &["-getairportpower", port]).map(|said| said.ends_with("On"))
}

fn may_use_bluetooth() -> bool {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("NSBluetoothAlwaysUsageDescription"))
        .is_some()
}

fn bluetooth() -> Option<bool> {
    may_use_bluetooth()
        .then(|| system!(BLUETOOTH, c"IOBluetoothPreferenceGetControllerPowerState", extern "C" fn() -> c_int))
        .flatten()
        .map(|power| power() != 0)
}

fn set_bluetooth(on: bool) -> bool {
    let change = may_use_bluetooth()
        .then(|| system!(BLUETOOTH, c"IOBluetoothPreferenceSetControllerPowerState", extern "C" fn(c_int)))
        .flatten();
    let Some(change) = change else { return false };
    change(on.into());
    (0..20).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        bluetooth() == Some(on)
    })
}

fn word(on: bool, yes: &str, no: &str) -> String {
    if on { yes } else { no }.to_string()
}

pub fn state(name: &str) -> Option<String> {
    match name {
        "theme" => dark().map(|on| word(on, "dark", "light")),
        "volume" => volume(),
        "brightness" => brightness().map(|level| level.to_string()),
        "wifi" => wifi(&wifi_port()?).map(|on| word(on, "on", "off")),
        "bluetooth" => bluetooth().map(|on| word(on, "on", "off")),
        "battery_saver" => Some(word(super::macos::saving_power(), "on", "off")),
        _ => None,
    }
}

pub fn set(name: &str, value: &str) -> Result<Set, String> {
    let done = match name {
        "theme" => set_dark(value == "dark"),
        "volume" => match value.parse() {
            Ok(level) => super::macos::volume("to", level),
            Err(_) => super::macos::volume(value, 0),
        },
        "music" => super::macos::media(value),
        "brightness" => value.parse().is_ok_and(set_brightness),
        "wifi" => wifi_port().is_some_and(|port| {
            output("/usr/sbin/networksetup", &["-setairportpower", &port, value]).is_some()
                && wifi(&port) == Some(value == "on")
        }),
        "bluetooth" => set_bluetooth(value == "on"),
        "lock_screen" => system!(LOGIN, c"SACLockScreenImmediate", extern "C" fn() -> c_int)
            .is_some_and(|lock| lock() == 0),
        "screen_off" => output("/usr/bin/pmset", &["displaysleepnow"]).is_some(),
        "window" => super::macos_screen::arrange(value)?,
        _ => false,
    };
    Ok(if done { Set::Done } else { Set::Unable })
}

pub fn page(name: &str) -> bool {
    let id = match name {
        "appearance" => "com.apple.Appearance-Settings.extension",
        "display" => "com.apple.Displays-Settings.extension",
        "sound" => "com.apple.Sound-Settings.extension",
        "wifi" => "com.apple.wifi-settings-extension",
        "bluetooth" => "com.apple.BluetoothSettings",
        "network" => "com.apple.Network-Settings.extension",
        "notifications" => "com.apple.Notifications-Settings.extension",
        "battery" | "battery_saver" => "com.apple.Battery-Settings.extension",
        "keyboard" => "com.apple.Keyboard-Settings.extension",
        "mouse" => "com.apple.Mouse-Settings.extension",
        "language" => "com.apple.Localization-Settings.extension",
        "date" => "com.apple.Date-Time-Settings.extension",
        "storage" => "com.apple.settings.Storage",
        "accessibility" => "com.apple.Accessibility-Settings.extension",
        "wallpaper" => "com.apple.Wallpaper-Settings.extension",
        "update" => "com.apple.Software-Update-Settings.extension",
        _ => return false,
    };
    output("/usr/bin/open", &[&format!("x-apple.systempreferences:{id}")]).is_some()
}
