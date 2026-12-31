#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::Path;
use std::path::PathBuf;

mod faults;
mod plan;
mod quick;

pub use faults::{Fault, faults};
pub use plan::Plan;

#[cfg(target_os = "macos")]
fn stands_in(path: &Path) -> bool {
    let tools = ["/Library/Developer/CommandLineTools", "/Applications/Xcode.app"];
    path.starts_with("/usr/bin") && !path.ends_with("bash") && !path.ends_with("ruby") && !tools.iter().any(|tools| Path::new(tools).exists())
}

#[cfg(target_os = "windows")]
fn stands_in(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("WindowsApps")) && std::fs::metadata(path).is_ok_and(|meta| meta.len() == 0)
}

#[cfg(target_os = "linux")]
fn stands_in(_: &Path) -> bool {
    false
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn program(name: &str) -> Option<PathBuf> {
    crate::mcp::find_program(name).filter(|path| !stands_in(path))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn program(_: &str) -> Option<PathBuf> {
    None
}

pub fn plan(asked: &str) -> Result<Plan, String> {
    if cfg!(target_os = "android") {
        return Err("A phone has nothing that checks code. If the user has a computer with this code connected, ask_device can check it there. With name, check_code also works here".into());
    }
    let path = crate::files::code_place(asked)?;
    let home = crate::files::home().and_then(|home| home.canonicalize().ok()).ok_or("Files on this device could not be opened")?;
    plan::plan(&path, &home)
}

pub fn after_change(asked: &str) -> Option<String> {
    let path = crate::files::picture(asked).ok()?;
    let found = quick::quick(&path);
    let first = found.first()?;
    Some(format!("\nThe file now has an error on line {}: {}. Correct it.", first.line, first.message.trim_end_matches('.')))
}
