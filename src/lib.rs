pub mod agent;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod browser;
pub mod chat;
pub mod crypto;
pub mod device;
pub mod genui;
pub mod library;
pub mod llm;
pub mod models;
pub mod net;
pub mod notify;
pub mod paths;
pub mod platform;
pub mod reader;
pub mod state;
pub mod storage;
pub mod suggest;
pub mod surface;
#[cfg(test)]
mod testutil;
pub mod tools;
pub mod ui;
pub mod web;

#[cfg(target_os = "android")]
fn start() {
    rune::App::new(ui::spec()).run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);
