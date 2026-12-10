#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    let private = arguments.first().is_some_and(|first| first == "--private");
    if private {
        arguments.remove(0);
    }
    desktop::run(arguments.first().map_or("", String::as_str), private);
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
