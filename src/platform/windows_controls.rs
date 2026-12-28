use std::time::Duration;

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SC_MONITORPOWER, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    WM_SYSCOMMAND,
};
use windows::core::{PCWSTR, Result as Outcome, w};

use super::controls::Set;
use super::windows::{battery, level, media, powershell, volume};

const LOOKS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const LIGHT: [PCWSTR; 2] = [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")];
const SCREEN_OFF: isize = 2;

fn dark() -> bool {
    let mut light = 1u32;
    let mut size = 4u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            LOOKS,
            LIGHT[0],
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read == ERROR_SUCCESS && light == 0
}

fn tell_all(message: u32, first: usize, second: isize) {
    let everyone: HWND = HWND_BROADCAST;
    unsafe {
        SendMessageTimeoutW(
            everyone,
            message,
            WPARAM(first),
            LPARAM(second),
            SMTO_ABORTIFHUNG,
            Duration::from_millis(400).as_millis() as u32,
            None,
        );
    }
}

fn set_dark(on: bool) -> bool {
    let light = u32::from(!on);
    let written = LIGHT.iter().all(|name| unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            LOOKS,
            *name,
            REG_DWORD.0,
            Some((&raw const light).cast()),
            4,
        ) == ERROR_SUCCESS
    });
    tell_all(WM_SETTINGCHANGE, 0, w!("ImmersiveColorSet").0 as isize);
    written
}

fn radio(kind: RadioKind) -> Outcome<Option<Radio>> {
    for radio in Radio::GetRadiosAsync()?.join()? {
        if radio.Kind()? == kind {
            return Ok(Some(radio));
        }
    }
    Ok(None)
}

fn radio_on(kind: RadioKind) -> Option<bool> {
    let state = radio(kind).ok()??.State().ok()?;
    Some(state == RadioState::On)
}

fn set_radio(kind: RadioKind, on: bool) -> bool {
    let change = || -> Outcome<bool> {
        Radio::RequestAccessAsync()?.join()?;
        let Some(radio) = radio(kind)? else {
            return Ok(false);
        };
        let state = if on { RadioState::On } else { RadioState::Off };
        Ok(radio.SetStateAsync(state)?.join()? == RadioAccessStatus::Allowed)
    };
    change().unwrap_or(false)
}

fn brightness() -> Option<u8> {
    let out = powershell(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness",
    )
    .output()
    .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

fn set_brightness(level: u8) -> bool {
    powershell(&format!(
        "$ErrorActionPreference='Stop'; Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Select-Object -First 1 | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]0;Brightness=[byte]{level}}} | Out-Null"
    ))
    .status()
    .is_ok_and(|status| status.success())
        && brightness().is_some_and(|now| now.abs_diff(level) <= 10)
}

fn word(on: bool, yes: &str, no: &str) -> String {
    if on { yes } else { no }.to_string()
}

pub fn state(name: &str) -> Option<String> {
    match name {
        "theme" => Some(word(dark(), "dark", "light")),
        "volume" => level(),
        "brightness" => brightness().map(|level| level.to_string()),
        "wifi" => radio_on(RadioKind::WiFi).map(|on| word(on, "on", "off")),
        "bluetooth" => radio_on(RadioKind::Bluetooth).map(|on| word(on, "on", "off")),
        "battery_saver" => battery()?["saver"].as_bool().map(|on| word(on, "on", "off")),
        _ => None,
    }
}

pub fn set(name: &str, value: &str) -> Result<Set, String> {
    let done = match name {
        "theme" => set_dark(value == "dark"),
        "volume" => match value.parse() {
            Ok(level) => volume("to", level),
            Err(_) => volume(value, 0),
        },
        "music" => media(value),
        "brightness" => value.parse().is_ok_and(set_brightness),
        "wifi" => set_radio(RadioKind::WiFi, value == "on"),
        "bluetooth" => set_radio(RadioKind::Bluetooth, value == "on"),
        "lock_screen" => unsafe { LockWorkStation() }.is_ok(),
        "screen_off" => {
            tell_all(WM_SYSCOMMAND, SC_MONITORPOWER as usize, SCREEN_OFF);
            true
        }
        "window" => super::windows_screen::arrange(value)?,
        _ => false,
    };
    Ok(if done { Set::Done } else { Set::Unable })
}

pub fn page(name: &str) -> bool {
    let id = match name {
        "appearance" => "colors",
        "display" => "display",
        "sound" => "sound",
        "wifi" => "network-wifi",
        "bluetooth" => "bluetooth",
        "network" => "network-status",
        "notifications" => "notifications",
        "battery" => "powersleep",
        "battery_saver" => "batterysaver",
        "keyboard" => "typing",
        "mouse" => "mousetouchpad",
        "language" => "regionlanguage",
        "date" => "dateandtime",
        "storage" => "storagesense",
        "accessibility" => "easeofaccess",
        "wallpaper" => "personalization-background",
        "update" => "windowsupdate",
        _ => return false,
    };
    std::process::Command::new("explorer.exe")
        .arg(format!("ms-settings:{id}"))
        .spawn()
        .is_ok()
}
