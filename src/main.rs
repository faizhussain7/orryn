#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    desktop::run();
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
