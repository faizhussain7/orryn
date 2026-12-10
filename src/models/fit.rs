use crate::device::{DeviceProfile, human_bytes};

const MB: u64 = 1024 * 1024;
const RUNTIME: u64 = 300 * MB;
const CONTEXT_PER_BILLION: f32 = 70.0 * MB as f32;
const BYTES_PER_BILLION: f32 = 6.0e8;
const SPARE_DISK: u64 = 512 * MB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Smooth,
    Slow,
    Tight,
    TooBig,
    NoSpace,
    Unknown,
}

impl Fit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Smooth => "Runs well",
            Self::Slow => "Slower",
            Self::Tight => "Tight fit",
            Self::TooBig => "Too large",
            Self::NoSpace => "No space",
            Self::Unknown => "Size unknown",
        }
    }

    pub fn runs(self) -> bool {
        matches!(self, Self::Smooth | Self::Slow | Self::Tight)
    }
}

fn billions(size: u64, params: Option<f32>) -> f32 {
    params.unwrap_or(size as f32 / BYTES_PER_BILLION)
}

pub fn memory_needed(size: u64, params: Option<f32>) -> u64 {
    let context = (billions(size, params) * CONTEXT_PER_BILLION) as u64;
    size + size / 10 + context + RUNTIME
}

pub fn fit(device: &DeviceProfile, size: Option<u64>, params: Option<f32>, quant: &str) -> Fit {
    let Some(size) = size.filter(|&b| b > 0 && b < u64::MAX) else {
        return Fit::Unknown;
    };
    if size > device.free_disk_bytes.saturating_sub(SPARE_DISK) {
        return Fit::NoSpace;
    }
    let need = memory_needed(size, params);
    if need > device.memory_limit() {
        return Fit::TooBig;
    }
    if need > device.memory_comfort() {
        return Fit::Tight;
    }
    let weight = if matches!(quant, "Q8_0" | "Q6_K") {
        1.6
    } else {
        1.0
    };
    if billions(size, params) * weight > device.max_params_b {
        return Fit::Slow;
    }
    Fit::Smooth
}

pub fn explain(
    device: &DeviceProfile,
    size: Option<u64>,
    params: Option<f32>,
    quant: &str,
) -> String {
    let verdict = fit(device, size, params, quant);
    let size = size.unwrap_or(0);
    let need = human_bytes(memory_needed(size, params));
    let ram = device.ram_tier_gb;
    match verdict {
        Fit::Smooth => format!("Needs about {need} of your {ram} GB memory."),
        Fit::Slow => format!("Needs about {need}. Replies will be slower on this device."),
        Fit::Tight => format!("Needs about {need} of {ram} GB. Close other apps first."),
        Fit::TooBig => format!(
            "Needs about {need}, but this device can spare about {}.",
            human_bytes(device.memory_limit())
        ),
        Fit::NoSpace => format!(
            "The file is {} and only {} is free.",
            human_bytes(size),
            human_bytes(device.free_disk_bytes)
        ),
        Fit::Unknown => "Hugging Face does not report this file's size.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantizations_of_one_model_get_different_answers() {
        let mut phone = DeviceProfile::sample();
        phone.ram_bytes = 12 * 1024 * MB;
        phone.ram_tier_gb = 12;
        phone.max_params_b = 3.5;
        let gb = 1024 * MB;
        let ask = |size, params, quant| fit(&phone, Some(size), Some(params), quant);
        assert_eq!(ask(2 * gb, 3.0, "Q4_K_M"), Fit::Smooth);
        assert_eq!(ask(3 * gb, 3.0, "Q8_0"), Fit::Slow);
        assert_eq!(ask(20 * gb, 30.0, "Q4_K_M"), Fit::TooBig);
        assert_eq!(fit(&phone, None, None, "GGUF"), Fit::Unknown);
    }
}
