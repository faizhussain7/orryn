use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, Once};

use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::{LlamaBackendDevice, LlamaBackendDeviceType, list_llama_ggml_backend_devices};

const MB: u64 = 1024 * 1024;
const RESERVE: u64 = 1024 * MB;
const SCRATCH: u64 = 512 * MB;
const WORTH: u32 = 3;
const MARK: &str = "graphics.busy";

static ALLOWED: AtomicBool = AtomicBool::new(true);
static CHANGES: AtomicU32 = AtomicU32::new(0);
static LISTED: AtomicBool = AtomicBool::new(false);
static PREPARE: Once = Once::new();
static CARD: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Usual,
    Processor,
    Card { device: usize, layers: u32, of: u32, free: u64 },
}

pub struct Busy(Option<PathBuf>);

impl Busy {
    fn new(mark: PathBuf) -> Self {
        Self(std::fs::write(&mark, b"").is_ok().then_some(mark))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(mark) = self.0.take() {
            let _ = std::fs::remove_file(mark);
        }
    }
}

fn mark() -> PathBuf {
    crate::paths::data_dir().join(MARK)
}

pub fn stopped_working() -> bool {
    cfg!(target_os = "windows") && std::fs::remove_file(mark()).is_ok()
}

pub fn settled() {
    if cfg!(target_os = "windows") {
        let _ = std::fs::remove_file(mark());
    }
}

pub fn allow(on: bool) {
    if ALLOWED.swap(on, Ordering::Relaxed) != on {
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn changes() -> u32 {
    CHANGES.load(Ordering::Relaxed)
}

pub fn needs_restart() -> bool {
    PREPARE.is_completed() && !LISTED.load(Ordering::Relaxed) && driver()
}

pub fn card() -> Option<String> {
    CARD.lock().ok()?.clone()
}

pub fn prepare() {
    PREPARE.call_once(|| {
        let on = ALLOWED.load(Ordering::Relaxed) && driver();
        LISTED.store(on, Ordering::Relaxed);
        if on {
            let _busy = Busy::new(mark());
            let _ = list_llama_ggml_backend_devices();
        } else {
            leave_out();
        }
    });
}

#[cfg(target_os = "windows")]
fn driver() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let name: Vec<u16> = "vulkan-1.dll\0".encode_utf16().collect();
    !unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_null()
}

#[cfg(not(target_os = "windows"))]
fn driver() -> bool {
    false
}

#[cfg(target_os = "windows")]
fn leave_out() {
    unsafe extern "C" {
        fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> std::ffi::c_int;
    }
    unsafe { _putenv_s(c"GGML_DISABLE_VULKAN".as_ptr(), c"1".as_ptr()) };
}

#[cfg(not(target_os = "windows"))]
fn leave_out() {}

fn best(devices: Vec<LlamaBackendDevice>) -> Option<LlamaBackendDevice> {
    devices
        .into_iter()
        .filter(|device| device.device_type == LlamaBackendDeviceType::Gpu)
        .max_by_key(|device| device.memory_free)
}

fn layers_that_fit(size: u64, layers: u32, free: u64) -> u32 {
    let room = free.saturating_sub(RESERVE.max(free / 5));
    let each = (size / u64::from(layers.max(1))).max(1);
    match u32::try_from(room / each).unwrap_or(u32::MAX) {
        fits if fits >= layers => layers + 1,
        fits if fits * WORTH >= layers => fits,
        _ => 0,
    }
}

impl Place {
    pub fn choose(path: &Path) -> Self {
        if !cfg!(target_os = "windows") {
            return Self::Usual;
        }
        let found = (ALLOWED.load(Ordering::Relaxed) && LISTED.load(Ordering::Relaxed))
            .then(|| best(list_llama_ggml_backend_devices()))
            .flatten();
        if let Ok(mut card) = CARD.lock() {
            *card = found.as_ref().map(|device| device.description.clone());
        }
        let size = std::fs::metadata(path).map_or(0, |file| file.len());
        let (Some(device), Some(of)) = (found, crate::models::gguf::layers(path)) else {
            return Self::Processor;
        };
        let free = device.memory_free as u64;
        match layers_that_fit(size, of, free) {
            0 => Self::Processor,
            layers => Self::Card { device: device.index, layers, of, free },
        }
    }

    pub fn params(self) -> LlamaModelParams {
        let usual = LlamaModelParams::default;
        match self {
            Self::Usual => usual(),
            Self::Processor => usual().with_devices(&[]).unwrap_or_default().with_n_gpu_layers(0),
            Self::Card { device, layers, .. } => {
                usual().with_devices(&[device]).map_or_else(|_| Self::Processor.params(), |params| params.with_n_gpu_layers(layers))
            }
        }
    }

    pub fn helper() -> Self {
        if cfg!(target_os = "windows") { Self::Processor } else { Self::Usual }
    }

    pub fn on_card(self) -> bool {
        matches!(self, Self::Card { .. })
    }

    pub fn busy(self) -> Busy {
        if self.on_card() { Busy::new(mark()) } else { Busy(None) }
    }

    pub fn chat_room(self, weights: u64) -> Option<u64> {
        let Self::Card { layers, of, free, .. } = self else { return None };
        let held = u64::from(layers.min(of)).max(1);
        let all = u64::from(of.max(1));
        let spare = free.saturating_sub(SCRATCH + weights / all * held);
        Some(spare / held * all)
    }

    pub fn takes(self, size: u64) -> bool {
        match self {
            Self::Usual => cfg!(target_os = "macos"),
            Self::Processor => false,
            Self::Card { device, .. } => list_llama_ggml_backend_devices()
                .into_iter()
                .find(|listed| listed.index == device)
                .is_some_and(|listed| listed.memory_free as u64 > size + size / 2 + SCRATCH),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * MB;

    #[test]
    fn a_model_goes_on_the_card_as_far_as_it_fits() {
        assert_eq!(layers_that_fit(4 * GB, 32, 12 * GB), 33);
        assert_eq!(layers_that_fit(8 * GB, 32, 6 * GB), 19);
        assert_eq!(layers_that_fit(20 * GB, 40, 6 * GB), 0);
        assert_eq!(layers_that_fit(4 * GB, 32, 0), 0);
    }

    #[test]
    fn the_chat_only_grows_into_memory_the_card_has() {
        let whole = Place::Card { device: 1, layers: 33, of: 32, free: 12 * GB };
        assert_eq!(whole.chat_room(4 * GB), Some(12 * GB - 4 * GB - SCRATCH));
        let half = Place::Card { device: 1, layers: 16, of: 32, free: 6 * GB };
        assert_eq!(half.chat_room(8 * GB), Some(2 * (6 * GB - 4 * GB - SCRATCH)));
        assert_eq!(Place::Processor.chat_room(GB), None);
        assert_eq!(Place::Usual.chat_room(GB), None);
    }

    #[test]
    fn a_dedicated_card_is_chosen_over_a_built_in_one() {
        let device = |index, device_type, free: u64| LlamaBackendDevice {
            index,
            name: String::new(),
            description: String::new(),
            backend: "Vulkan".into(),
            memory_total: free as usize,
            memory_free: free as usize,
            device_type,
        };
        let all = vec![
            device(0, LlamaBackendDeviceType::Cpu, 64 * GB),
            device(1, LlamaBackendDeviceType::IntegratedGpu, 16 * GB),
            device(2, LlamaBackendDeviceType::Gpu, 4 * GB),
            device(3, LlamaBackendDeviceType::Gpu, 8 * GB),
        ];
        assert_eq!(best(all.clone()).map(|device| device.index), Some(3));
        assert!(best(all[..2].to_vec()).is_none());
    }

    #[test]
    fn a_crash_leaves_its_mark_and_a_finished_job_does_not() {
        let mark = std::env::temp_dir().join(format!("orryn-graphics-{}", std::process::id()));
        drop(Busy::new(mark.clone()));
        assert!(!mark.exists());
        std::mem::forget(Busy::new(mark.clone()));
        assert!(mark.exists());
        std::fs::remove_file(mark).unwrap();
    }
}
