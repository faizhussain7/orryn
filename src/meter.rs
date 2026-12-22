use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::agent::Wake;

pub const HISTORY: usize = 8;

const BUSY: Duration = Duration::from_millis(900);
const CALM: Duration = Duration::from_secs(4);
const LINGER: Duration = Duration::from_secs(9);

#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub cpu: VecDeque<u8>,
    pub gpu: VecDeque<u8>,
}

#[derive(Default)]
struct Inner {
    reading: Reading,
    until: Option<Instant>,
    busy: bool,
    running: bool,
    changed: bool,
}

#[derive(Clone, Default)]
pub struct Meter(Arc<Mutex<Inner>>);

fn push(history: &mut VecDeque<u8>, value: Option<f32>) -> bool {
    let Some(value) = value.filter(|v| v.is_finite()) else {
        return !std::mem::take(history).is_empty();
    };
    let value = value.round().clamp(0.0, 100.0) as u8;
    let same = history.len() == HISTORY && history.iter().all(|old| *old == value);
    if history.len() == HISTORY {
        history.pop_front();
    }
    history.push_back(value);
    !same
}

impl Meter {
    pub fn reading(&self) -> Reading {
        self.0.lock().reading.clone()
    }

    pub fn changed(&self) -> bool {
        std::mem::take(&mut self.0.lock().changed)
    }

    pub fn watch(&self, busy: bool, wake: Wake) {
        let start = {
            let mut inner = self.0.lock();
            inner.until = Some(Instant::now() + LINGER);
            inner.busy = busy;
            !std::mem::replace(&mut inner.running, true)
        };
        if !start {
            return;
        }
        let meter = self.clone();
        let spawned = std::thread::Builder::new()
            .name("orryn-meter".into())
            .spawn(move || meter.run(&wake));
        if spawned.is_err() {
            self.0.lock().running = false;
        }
    }

    fn run(&self, wake: &Wake) {
        let mut cpu = sample::Cpu::new();
        std::thread::sleep(Duration::from_millis(300));
        loop {
            let (used, gpu) = (cpu.read(), sample::gpu());
            let (changed, rest) = {
                let mut inner = self.0.lock();
                if inner.until.is_none_or(|until| Instant::now() >= until) {
                    inner.running = false;
                    return;
                }
                let changed =
                    push(&mut inner.reading.cpu, used) | push(&mut inner.reading.gpu, gpu);
                inner.changed |= changed;
                (changed, if inner.busy { BUSY } else { CALM })
            };
            if changed {
                wake();
            }
            let rested = Instant::now();
            while rested.elapsed() < rest {
                std::thread::sleep(Duration::from_millis(300));
                if rest == CALM && self.0.lock().busy {
                    break;
                }
            }
        }
    }
}

mod sample {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub struct Cpu(sysinfo::System);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    impl Cpu {
        pub fn new() -> Self {
            let mut system = sysinfo::System::new();
            system.refresh_cpu_usage();
            Self(system)
        }

        pub fn read(&mut self) -> Option<f32> {
            self.0.refresh_cpu_usage();
            Some(self.0.global_cpu_usage())
        }
    }

    #[cfg(target_os = "android")]
    pub struct Cpu {
        at: std::time::Instant,
        ticks: f32,
    }

    #[cfg(target_os = "android")]
    fn ticks() -> Option<f32> {
        let text = std::fs::read_to_string("/proc/self/stat").ok()?;
        let mut fields = text.rsplit_once(')')?.1.split_whitespace().skip(11);
        let user: f32 = fields.next()?.parse().ok()?;
        let system: f32 = fields.next()?.parse().ok()?;
        Some(user + system)
    }

    #[cfg(target_os = "android")]
    impl Cpu {
        pub fn new() -> Self {
            Self {
                at: std::time::Instant::now(),
                ticks: ticks().unwrap_or(0.0),
            }
        }

        pub fn read(&mut self) -> Option<f32> {
            let now = ticks()?;
            let took = self.at.elapsed().as_secs_f32().max(0.05);
            let rate = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f32;
            let cores = crate::llm::budget().unwrap_or_else(|| {
                unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) }.max(1) as usize
            }) as f32;
            let used = ((now - self.ticks) / rate / took / cores * 100.0).min(100.0);
            self.at = std::time::Instant::now();
            self.ticks = now;
            Some(used)
        }
    }

    #[cfg(target_os = "ios")]
    pub struct Cpu;

    #[cfg(target_os = "ios")]
    impl Cpu {
        pub fn new() -> Self {
            Self
        }

        pub fn read(&mut self) -> Option<f32> {
            None
        }
    }

    #[cfg(target_os = "android")]
    fn busy(path: &str) -> Option<f32> {
        let text = std::fs::read_to_string(path).ok()?;
        text.trim().trim_end_matches('%').trim().parse().ok()
    }

    #[cfg(target_os = "android")]
    pub fn gpu() -> Option<f32> {
        static PATH: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
        let path = (*PATH.get_or_init(|| {
            [
                "/sys/class/kgsl/kgsl-3d0/gpu_busy_percentage",
                "/sys/class/misc/mali0/device/utilization",
                "/sys/kernel/gpu/gpu_busy",
            ]
            .into_iter()
            .find(|path| busy(path).is_some())
        }))?;
        busy(path)
    }

    #[cfg(any(target_os = "ios", target_os = "linux"))]
    pub fn gpu() -> Option<f32> {
        None
    }

    #[cfg(target_os = "macos")]
    pub use super::mac::gpu;

    #[cfg(target_os = "windows")]
    pub use super::win::gpu;
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::null;

    type Ref = *const c_void;

    const UTF8: u32 = 0x0800_0100;
    const LONG_LONG: isize = 11;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> Ref;
        fn IOServiceGetMatchingServices(port: u32, matching: Ref, found: *mut u32) -> i32;
        fn IOIteratorNext(iterator: u32) -> u32;
        fn IOObjectRelease(object: u32) -> i32;
        fn IORegistryEntryCreateCFProperty(
            entry: u32,
            key: Ref,
            allocator: Ref,
            options: u32,
        ) -> Ref;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
        fn CFGetTypeID(value: Ref) -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFRelease(value: Ref);
    }

    struct Owned(Ref);

    impl Owned {
        fn new(value: Ref) -> Option<Self> {
            (!value.is_null()).then_some(Self(value))
        }

        fn text(text: &CStr) -> Option<Self> {
            Self::new(unsafe { CFStringCreateWithCString(null(), text.as_ptr(), UTF8) })
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn busy(entry: u32, statistics: &Owned, utilization: &Owned) -> Option<f32> {
        unsafe {
            let found = Owned::new(IORegistryEntryCreateCFProperty(
                entry,
                statistics.0,
                null(),
                0,
            ))?;
            if CFGetTypeID(found.0) != CFDictionaryGetTypeID() {
                return None;
            }
            let number = CFDictionaryGetValue(found.0, utilization.0);
            if number.is_null() || CFGetTypeID(number) != CFNumberGetTypeID() {
                return None;
            }
            let mut value = 0i64;
            let read = CFNumberGetValue(number, LONG_LONG, (&raw mut value).cast());
            (read != 0).then_some(value as f32)
        }
    }

    pub fn gpu() -> Option<f32> {
        let statistics = Owned::text(c"PerformanceStatistics")?;
        let utilization = Owned::text(c"Device Utilization %")?;
        let mut iterator = 0;
        unsafe {
            let matching = IOServiceMatching(c"IOAccelerator".as_ptr());
            if matching.is_null() || IOServiceGetMatchingServices(0, matching, &mut iterator) != 0 {
                return None;
            }
        }
        let mut most: Option<f32> = None;
        loop {
            let entry = unsafe { IOIteratorNext(iterator) };
            if entry == 0 {
                break;
            }
            if let Some(value) = busy(entry, &statistics, &utilization) {
                most = Some(most.map_or(value, |old| old.max(value)));
            }
            unsafe { IOObjectRelease(entry) };
        }
        unsafe { IOObjectRelease(iterator) };
        most
    }
}

#[cfg(target_os = "windows")]
#[path = "meter/windows.rs"]
mod win;
