use std::os::windows::process::CommandExt;
use std::process::Command;

use serde_json::{Value, json};
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Security::Authorization::AppCapabilityAccess::{
    AppCapability, AppCapabilityAccessStatus,
};
use windows::core::{HSTRING, Result as Outcome};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use super::desktop::Status;

pub const NO_WINDOW: u32 = 0x0800_0000;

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
    command
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
        ))
        .creation_flags(NO_WINDOW);
    command
}

pub fn clipboard() -> Result<String, String> {
    powershell("Get-Clipboard -Raw")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .map_err(|e| e.to_string())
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
