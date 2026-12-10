use std::process::Command;

const NAME: &str = if cfg!(target_os = "windows") {
    "orryn-browser.exe"
} else {
    "orryn-browser"
};

pub fn spawn(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return false;
    }
    let Some(program) = std::env::current_exe()
        .ok()
        .and_then(|app| app.parent().map(|folder| folder.join(NAME)))
        .filter(|program| program.is_file())
    else {
        return false;
    };
    Command::new(program).arg(url).spawn().is_ok()
}
