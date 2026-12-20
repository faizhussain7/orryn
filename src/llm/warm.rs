use std::path::Path;

#[cfg(target_os = "android")]
mod android {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::path::Path;

    const CHUNK: usize = 4 << 20;
    const SPARE: f64 = 0.7;

    fn advise(file: &File) {
        unsafe {
            libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_WILLNEED);
        }
    }

    fn available() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text
            .lines()
            .find(|line| line.starts_with("MemAvailable:"))?;
        let kilobytes: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kilobytes * 1024)
    }

    pub fn hint(path: &Path) {
        if let Ok(file) = File::open(path) {
            advise(&file);
        }
    }

    pub fn read_through(path: &Path) {
        let Ok(mut file) = File::open(path) else {
            return;
        };
        advise(&file);
        let size = file.metadata().map_or(0, |meta| meta.len());
        if available().is_some_and(|free| size as f64 > free as f64 * SPARE) {
            return;
        }
        let mut buffer = vec![0u8; CHUNK];
        while matches!(file.read(&mut buffer), Ok(read) if read > 0) {}
    }
}

#[cfg(target_os = "android")]
pub fn hint(path: &Path) {
    android::hint(path);
}

#[cfg(target_os = "android")]
pub fn read_through(path: &Path) {
    android::read_through(path);
}

#[cfg(not(target_os = "android"))]
pub fn hint(_: &Path) {}

#[cfg(not(target_os = "android"))]
pub fn read_through(_: &Path) {}
