pub mod access;
pub mod agent;
pub mod ahead;
pub mod assistant;
pub mod background;
pub mod backup;
pub mod bench;
pub mod bounds;
mod browse;
pub mod bundle;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod browser;
pub mod care;
pub mod chat;
pub mod checkup;
pub mod cloud;
pub mod compare;
pub mod controls;
pub mod crypto;
pub mod device;
mod documents;
pub mod files;
pub mod genui;
#[cfg(target_os = "android")]
pub mod helper;
pub mod house;
pub mod legacy;
pub mod library;
pub mod link;
pub mod llm;
mod loopback;
pub mod mcp;
pub mod meaning;
pub mod meter;
pub mod models;
pub mod net;
pub mod notes;
pub mod notify;
pub mod nudges;
pub mod page;
pub mod pagedata;
pub mod pagelib;
pub mod paths;
pub mod personal;
pub mod photo;
pub mod picture;
pub mod place;
pub mod platform;
pub mod projects;
pub mod qr;
pub mod reader;
pub mod reasoning;
pub mod routines;
mod sandbox;
pub mod screen;
pub mod skills;
pub mod state;
pub mod storage;
pub mod suggest;
pub mod support;
pub mod surface;
#[cfg(test)]
mod testutil;
pub mod thinking;
pub mod timers;
pub mod tools;
pub mod ui;
pub mod update;
pub mod voice;
pub mod web;

#[cfg(target_os = "android")]
fn start() {
    rune::App::new(ui::spec()).run();
}

#[cfg(target_os = "android")]
rune::android_main!(start);

#[cfg(test)]
mod regression;
