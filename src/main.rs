#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some(orryn::browser::FLAG)
            && let Some(url) = args.next()
        {
            orryn::browser::run(&url);
        }
    }
    desktop::run();
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
