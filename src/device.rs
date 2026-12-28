use std::path::Path;

use crate::paths;

#[derive(Debug, Clone)]
pub struct DeviceProfile {
    pub model: String,
    pub manufacturer: String,
    pub ram_bytes: u64,
    pub ram_tier_gb: u64,
    pub free_disk_bytes: u64,
    pub total_disk_bytes: u64,
    pub arch: String,
    pub max_model_bytes: u64,
    pub max_params_b: f32,
}

impl DeviceProfile {
    pub fn detect() -> Self {
        let model = title_case_device(&device_name());
        let ram_bytes = read_mem_total().unwrap_or(6 * GB);
        let ram_tier_gb = snap_ram_tier_gb(ram_bytes);
        let (free_disk_bytes, total_disk_bytes) = disk_space_best().unwrap_or((8 * GB, 64 * GB));
        let arch = std::env::consts::ARCH.to_string();

        let max_model_bytes = (limit_of(ram_bytes).saturating_sub(600 * MB) / 11 * 10)
            .min(free_disk_bytes.saturating_mul(7) / 10)
            .max(120 * MB);

        let max_params_b = match ram_tier_gb {
            32.. if !PHONE => 16.0,
            16.. if !PHONE => 9.0,
            12.. => 3.5,
            8.. if PHONE => 2.0,
            8.. => 4.0,
            6.. => 1.5,
            _ => 0.8,
        };

        Self {
            model,
            manufacturer: String::new(),
            ram_bytes,
            ram_tier_gb,
            free_disk_bytes,
            total_disk_bytes,
            arch,
            max_model_bytes,
            max_params_b,
        }
    }

    pub fn sample() -> Self {
        Self {
            model: "This Mac".into(),
            manufacturer: String::new(),
            ram_bytes: 16 * GB,
            ram_tier_gb: 16,
            free_disk_bytes: 128 * GB,
            total_disk_bytes: 512 * GB,
            arch: "aarch64".into(),
            max_model_bytes: 5 * GB,
            max_params_b: 9.0,
        }
    }

    pub fn memory_limit(&self) -> u64 {
        limit_of(self.ram_bytes)
    }

    pub fn memory_comfort(&self) -> u64 {
        self.ram_bytes / 100 * if PHONE { 38 } else { 55 }
    }

    pub fn summary(&self) -> String {
        format!(
            "{} · {} GB RAM · {} free · ≤{}",
            self.model,
            self.ram_tier_gb,
            human_bytes(self.free_disk_bytes),
            human_bytes(self.max_model_bytes),
        )
    }

    pub fn short_summary(&self) -> String {
        format!("{} · {} GB RAM", self.model, self.ram_tier_gb)
    }

    pub fn storage_free_ratio(&self) -> f32 {
        if self.total_disk_bytes == 0 {
            return 0.5;
        }
        (self.free_disk_bytes as f32 / self.total_disk_bytes as f32).clamp(0.05, 1.0)
    }
}

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;
const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

fn limit_of(ram_bytes: u64) -> u64 {
    ram_bytes / 100 * if PHONE { 50 } else { 75 }
}

#[cfg_attr(not(feature = "llm"), allow(dead_code))]
pub fn model_memory() -> u64 {
    read_mem_total().unwrap_or(6 * GB) / 100 * if PHONE { 38 } else { 75 }
}

fn snap_ram_tier_gb(bytes: u64) -> u64 {
    let gib = bytes as f64 / (GB as f64);
    for tier in [2u64, 3, 4, 6, 8, 12, 16, 24, 32] {
        let t = tier as f64;
        if gib <= t * 1.03 && gib >= t * 0.80 {
            return tier;
        }
    }
    gib.round().max(1.0) as u64
}

fn title_case_device(raw: &str) -> String {
    raw.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(c) if c.is_ascii_lowercase() => {
                    let rest: String = chars.collect();
                    format!("{}{}", c.to_ascii_uppercase(), rest)
                }
                _ => w.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(target_os = "macos")]
fn given_name() -> Option<String> {
    let told = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output().ok()?;
    String::from_utf8(told.stdout).ok()
}

#[cfg(target_os = "windows")]
fn given_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn given_name() -> Option<String> {
    Some(title_case_device(&device_name()))
}

pub fn own_name() -> String {
    given_name().map(|name| name.trim().to_string()).unwrap_or_default()
}

fn device_name() -> String {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        if let Some(info) = crate::platform::status::device_info() {
            let manufacturer = info.manufacturer.trim();
            let mut model = info.model.trim().to_string();
            if model.is_empty() {
                return "Android device".into();
            }
            let lower_mfr = manufacturer.to_lowercase();
            if !manufacturer.is_empty() {
                let prefix = format!("{lower_mfr} ");
                let lower_model = model.to_lowercase();
                if lower_model.starts_with(&prefix) {
                    model = model[manufacturer.len()..].trim().to_string();
                } else if lower_model == lower_mfr {
                    return manufacturer.to_string();
                }
                if !model.to_lowercase().contains(&lower_mfr) {
                    return format!("{manufacturer} {model}");
                }
            }
            return model;
        }
    }
    if cfg!(target_os = "macos") {
        "This Mac".into()
    } else if cfg!(target_os = "windows") {
        "This PC".into()
    } else {
        "This device".into()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read_mem_total() -> Option<u64> {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    Some(system.total_memory()).filter(|bytes| *bytes > 0)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn read_mem_total() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

#[cfg_attr(not(feature = "llm"), allow(dead_code))]
pub fn free_space(path: &Path) -> Option<u64> {
    disk_space(path).map(|(free, _)| free)
}

fn disk_space_best() -> Option<(u64, u64)> {
    disk_space(&paths::models_dir())
        .or_else(|| disk_space(Path::new("/data")))
        .or_else(|| disk_space(Path::new("/data/data")))
        .filter(|(free, _)| *free > 0)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn disk_space(path: &Path) -> Option<(u64, u64)> {
    Some((
        fs4::available_space(path).ok()?,
        fs4::total_space(path).ok()?,
    ))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn disk_space(path: &Path) -> Option<(u64, u64)> {
    #[cfg(target_os = "android")]
    {
        use std::ffi::CString;
        let c_path = CString::new(path.to_string_lossy().as_bytes()).ok()?;
        unsafe {
            let mut stat: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
                let fr = stat.f_frsize as u64;
                return Some((stat.f_bavail as u64 * fr, stat.f_blocks as u64 * fr));
            }
        }
    }
    let _ = path;
    None
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} {}", UNITS[i])
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}
