#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(target_os = "macos", windows))]
mod desktop;
#[cfg(any(target_os = "macos", windows))]
mod native;
#[cfg(any(target_os = "macos", windows))]
mod store;

#[cfg(any(target_os = "macos", windows))]
fn main() {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    let private = arguments.first().is_some_and(|first| first == "--private");
    if private {
        arguments.remove(0);
    }
    desktop::run(arguments.first().map_or("", String::as_str), private);
}

#[cfg(not(any(target_os = "macos", windows)))]
fn main() {
    if let Some(url) = std::env::args().skip(1).find(|url| url.starts_with("http")) {
        let _ = open::that_detached(url);
    }
}
