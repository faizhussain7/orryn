#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "macos")]
    if let Some(code) = orryn::platform::vault::command(&args) {
        std::process::exit(code);
    }
    if let Some(code) = orryn::skills::command::run(args) {
        std::process::exit(code);
    }
    desktop::run();
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
