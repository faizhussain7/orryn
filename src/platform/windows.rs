use std::os::windows::process::CommandExt;
use std::process::Command;

use serde_json::{Value, json};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Security::Authorization::AppCapabilityAccess::{
    AppCapability, AppCapabilityAccessStatus,
};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, IInspectable, PCWSTR, Result as Outcome, w};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use super::desktop::Status;
use crate::notify::Design;

const NO_WINDOW: u32 = 0x0800_0000;

pub fn without_console(command: &mut Command) -> &mut Command {
    command.creation_flags(NO_WINDOW)
}

pub fn status(key: &str) -> Status {
    if key != "location" {
        return Status::Unasked;
    }
    let access = AppCapability::Create(&HSTRING::from("location")).and_then(|c| c.CheckAccess());
    match access {
        Ok(AppCapabilityAccessStatus::Allowed) => Status::Allowed,
        Ok(AppCapabilityAccessStatus::DeniedByUser | AppCapabilityAccessStatus::DeniedBySystem) => {
            Status::Refused
        }
        _ => Status::Unasked,
    }
}

pub fn ask(key: &str) -> bool {
    key == "location"
        && Geolocator::RequestAccessAsync()
            .and_then(|asked| asked.join())
            .is_ok_and(|answer| answer == GeolocationAccessStatus::Allowed)
}

pub fn location_enabled() -> bool {
    true
}

pub fn location() -> Result<Value, String> {
    (|| -> Outcome<Value> {
        let place = Geolocator::new()?
            .GetGeopositionAsync()?
            .join()?
            .Coordinate()?;
        let at = place.Point()?.Position()?;
        Ok(json!({
            "latitude": at.Latitude,
            "longitude": at.Longitude,
            "altitude": at.Altitude,
            "accuracy": place.Accuracy()?,
        }))
    })()
    .map_err(|e| e.message().to_string())
}

pub fn bluetooth() -> Result<String, String> {
    (|| -> Outcome<String> {
        let mut state = "Unavailable";
        for radio in Radio::GetRadiosAsync()?.join()? {
            if radio.Kind()? == RadioKind::Bluetooth {
                state = if radio.State()? == RadioState::On {
                    "On"
                } else {
                    "Off"
                };
            }
        }
        let mut out = format!("STATE|{state}");
        for filter in [
            BluetoothDevice::GetDeviceSelectorFromPairingState(true)?,
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?,
        ] {
            for device in DeviceInformation::FindAllAsyncAqsFilter(&filter)?.join()? {
                let name = device.Name()?.to_string().replace(['|', '\n'], " ");
                let line = format!("\nDEVICE|{name}|Paired");
                if !name.is_empty() && !out.contains(&line) {
                    out.push_str(&line);
                }
            }
        }
        Ok(out)
    })()
    .map_err(|e| e.message().to_string())
}

pub fn heat() -> u8 {
    0
}

pub fn battery() -> Option<Value> {
    let mut power: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut power) } == 0 || power.BatteryLifePercent > 100 {
        return None;
    }
    let state = if power.BatteryFlag & 8 != 0 {
        "Charging"
    } else if power.ACLineStatus == 1 {
        "Plugged in"
    } else {
        "On battery"
    };
    Some(json!({
        "level": power.BatteryLifePercent,
        "state": state,
        "saver": power.SystemStatusFlag == 1,
    }))
}

pub fn powershell(script: &str) -> Command {
    let mut command = Command::new("powershell.exe");
    without_console(&mut command)
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
        ));
    command
}

pub fn clipboard() -> Result<String, String> {
    powershell("Get-Clipboard -Raw")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .map_err(|e| e.to_string())
}

pub fn copy_picture(path: &str) -> Result<(), String> {
    let done = powershell(&format!(
        "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Windows.Forms,System.Drawing; [Windows.Forms.Clipboard]::SetImage([Drawing.Image]::FromFile('{}'))",
        path.replace('\'', "''")
    ))
    .status()
    .is_ok_and(|status| status.success());
    if done { Ok(()) } else { Err("The picture could not be copied".into()) }
}

fn speaker<T>(
    work: impl FnOnce(&windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume) -> Outcome<T>,
) -> Outcome<T> {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
        work(&device.Activate(CLSCTX_ALL, None)?)
    }
}

pub fn level() -> Option<String> {
    speaker(|sound| unsafe {
        if sound.GetMute()?.as_bool() {
            return Ok("mute".to_string());
        }
        Ok(format!("{:.0}", sound.GetMasterVolumeLevelScalar()? * 100.0))
    })
    .ok()
}

pub fn volume(action: &str, level: usize) -> bool {
    speaker(|sound| {
        unsafe {
            let none = std::ptr::null();
            let now = sound.GetMasterVolumeLevelScalar()?;
            match action {
                "mute" => return sound.SetMute(true, none),
                "unmute" => return sound.SetMute(false, none),
                _ => {}
            }
            let next = match action {
                "up" => now + 0.12,
                "down" => now - 0.12,
                _ => level as f32 / 100.0,
            };
            if action != "down" {
                sound.SetMute(false, none)?;
            }
            sound.SetMasterVolumeLevelScalar(next.clamp(0.0, 1.0), none)
        }
    })
    .is_ok()
}

pub fn media(action: &str) -> bool {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Players;
    let Ok(players) = Players::RequestAsync().and_then(|asked| asked.join()) else {
        return super::windows_screen::media_key(action);
    };
    let told = || -> windows::core::Result<bool> {
        let player = players.GetCurrentSession()?;
        let asked = match action {
            "play" => player.TryPlayAsync(),
            "pause" => player.TryPauseAsync(),
            "next" => player.TrySkipNextAsync(),
            "previous" => player.TrySkipPreviousAsync(),
            _ => return Ok(false),
        };
        asked?.join()
    };
    told().unwrap_or(false)
}

pub fn open_app(name: &str) -> bool {
    const FIND: &str = r#"$n=[WildcardPattern]::Escape($env:ORRYN_APP)
$a=Get-StartApps | Where-Object { $_.Name -like "*$n*" -and $_.Name -notlike "*uninstall*" } | Sort-Object { $_.Name.Length } | Select-Object -First 1
if (-not $a) { exit 1 }
Start-Process ("shell:AppsFolder\" + $a.AppID)"#;
    powershell(FIND)
        .env("ORRYN_APP", name)
        .status()
        .is_ok_and(|status| status.success())
}

fn escaped(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn source(path: &str) -> String {
    let path = crate::tools::pct_encode(&path.replace('\\', "/"))
        .replace("%2F", "/")
        .replace("%3A", ":");
    escaped(&format!("file:///{path}"))
}

const GROUP: &str = "orryn";

fn tag(id: &str) -> String {
    id.chars().take(60).collect()
}

pub fn remove_notice(id: &str) {
    if let Ok(history) = ToastNotificationManager::History() {
        let _ = history.RemoveGroupedTagWithId(
            &HSTRING::from(tag(id)),
            &HSTRING::from(GROUP),
            &HSTRING::from("com.mfhapps.orryn"),
        );
    }
}

pub fn notify(id: &str, design: &Design) -> bool {
    let mut shown = String::new();
    if !design.image.is_empty() {
        shown.push_str(&format!(
            "<image placement=\"hero\" src=\"{}\"/>",
            source(&design.image)
        ));
    }
    if !design.icon.is_empty() {
        shown.push_str(&format!(
            "<image placement=\"appLogoOverride\" src=\"{}\"/>",
            source(&design.icon)
        ));
    }
    for text in [&design.title, &design.subtitle, &design.whole_body()] {
        if !text.is_empty() {
            shown.push_str(&format!("<text>{}</text>", escaped(text)));
        }
    }
    if !design.working.is_empty() {
        shown.push_str(&format!(
            "<progress value=\"indeterminate\" status=\"{}\"/>",
            escaped(&design.working)
        ));
    }
    if let Some(percent) = design.percent {
        let percent = percent.min(100);
        shown.push_str(&format!(
            "<progress value=\"{:.2}\" valueStringOverride=\"{percent}%\" status=\"\"/>",
            f32::from(percent) / 100.0
        ));
    }
    let buttons: String = design
        .buttons
        .iter()
        .map(|button| {
            format!(
                "<action activationType=\"protocol\" content=\"{}\" arguments=\"{}\"/>",
                escaped(&button.label),
                escaped(&button.link)
            )
        })
        .collect();
    let layout = format!(
        "<toast{}><visual><binding template=\"ToastGeneric\">{shown}</binding></visual><actions>{buttons}</actions>{}</toast>",
        if design.urgent {
            " scenario=\"urgent\""
        } else {
            ""
        },
        if design.silent {
            "<audio silent=\"true\"/>"
        } else {
            ""
        }
    );
    (|| -> Outcome<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(layout))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.SetTag(&HSTRING::from(tag(id)))?;
        toast.SetGroup(&HSTRING::from(GROUP))?;
        toast.SetSuppressPopup(design.quiet)?;
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            |_, _| {
                super::to_front();
                Ok(())
            },
        ))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("com.mfhapps.orryn"))?
            .Show(&toast)
    })()
    .is_ok()
}

const LISTING: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{0E2BB372-1F46-4A8F-9864-5E058B2FD709}_is1"
);

fn listed(name: PCWSTR) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            LISTING,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS)
        .then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

pub fn list_version() {
    let version = env!("CARGO_PKG_VERSION");
    let here = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf()));
    let installed = listed(w!("InstallLocation")).is_some_and(|place| {
        here.is_some_and(|here| {
            here.to_string_lossy().eq_ignore_ascii_case(place.trim_end_matches('\\'))
        })
    });
    if !installed || listed(w!("DisplayVersion")).as_deref() == Some(version) {
        return;
    }
    let text = HSTRING::from(version);
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            LISTING,
            w!("DisplayVersion"),
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            (text.len() as u32 + 1) * 2,
        );
    }
}
