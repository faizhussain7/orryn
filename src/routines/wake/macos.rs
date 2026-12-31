use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use chrono::{Datelike, Timelike};

use super::times::Times;
use super::{LOOK, QUIETLY};
use crate::routines::EVERY_DAY;

const LABEL: &str = "com.mfhapps.orryn.routines";

fn bundle(program: &Path) -> Option<PathBuf> {
    let inside = program.ancestors().find(|place| place.extension().is_some_and(|ending| ending == "app"))?;
    let moved = program.components().any(|part| part.as_os_str() == "AppTranslocation");
    (!moved).then(|| inside.to_path_buf())
}

fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn moments(times: &Times) -> String {
    let one = |keys: &[(&str, u32)]| {
        let keys: String = keys.iter().map(|(key, value)| format!("<key>{key}</key><integer>{value}</integer>")).collect();
        format!("\t\t<dict>{keys}</dict>\n")
    };
    let daily = times.daily.iter().flat_map(|(at, days)| {
        let clock = [("Hour", u32::from(at / 60)), ("Minute", u32::from(at % 60))];
        if *days == EVERY_DAY {
            return vec![one(&clock)];
        }
        let on = (0..7).filter(|day| days & (1 << day) != 0);
        on.map(|day| one(&[("Weekday", day + 1), clock[0], clock[1]])).collect()
    });
    let once = times.once.iter().map(|at| one(&[("Month", at.month()), ("Day", at.day()), ("Hour", at.hour()), ("Minute", at.minute())]));
    daily.chain(once).collect()
}

fn agent(program: &Path, times: &Times) -> String {
    let moments = moments(times);
    let moments = if moments.is_empty() { moments } else { format!("\t<key>StartCalendarInterval</key>\n\t<array>\n{moments}\t</array>\n") };
    let every = times.every.map_or_else(String::new, |minutes| format!("\t<key>StartInterval</key>\n\t<integer>{}</integer>\n", minutes * 60));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{LABEL}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t\t<string>{LOOK}</string>\n\t</array>\n\t<key>ProcessType</key>\n\t<string>Background</string>\n\t<key>AbandonProcessGroup</key>\n\t<true/>\n{moments}{every}</dict>\n</plist>\n",
        plain(&program.to_string_lossy()),
    )
}

fn launchctl(args: &[&str]) -> Result<(), String> {
    let out = Command::new("/bin/launchctl").args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

pub fn set(times: &Times) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    if bundle(&program).is_none() {
        return Ok(());
    }
    let agents = dirs::home_dir().ok_or("There is no home folder")?.join("Library/LaunchAgents");
    let path = agents.join(format!("{LABEL}.plist"));
    let user = unsafe { libc::getuid() };
    let (domain, service) = (format!("gui/{user}"), format!("gui/{user}/{LABEL}"));
    let known = std::fs::read_to_string(&path).ok();
    if times.none() {
        if known.is_some() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            let _ = launchctl(&["bootout", &service]);
        }
        return Ok(());
    }
    let wanted = agent(&program, times);
    if known.as_ref() == Some(&wanted) {
        return Ok(());
    }
    std::fs::create_dir_all(&agents).map_err(|e| e.to_string())?;
    crate::storage::write_atomic(&path, wanted.as_bytes()).map_err(|e| e.to_string())?;
    let _ = launchctl(&["bootout", &service]);
    launchctl(&["bootstrap", &domain, &path.to_string_lossy()])
}

pub fn open_quietly() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = match bundle(&program) {
        Some(bundle) => {
            let mut open = Command::new("/usr/bin/open");
            open.args(["-g", "-j"]).arg(bundle).args(["--args", QUIETLY]);
            open
        }
        None => {
            let mut own = Command::new(program);
            own.arg(QUIETLY);
            own
        }
    };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use chrono::{Local, TimeZone};

    use super::*;

    #[test]
    fn macos_reads_the_times_orryn_writes() {
        let once = Local.with_ymd_and_hms(2027, 1, 5, 9, 30, 0).unwrap();
        let times = Times { daily: vec![(450, EVERY_DAY), (1080, 0b100_0001)], once: vec![once], every: Some(15), next: None };
        let program = Path::new("/Applications/A & B/Orryn.app/Contents/MacOS/orryn");
        assert_eq!(bundle(program), Some("/Applications/A & B/Orryn.app".into()));
        assert_eq!(bundle(Path::new("/Users/sara/orryn/target/debug/orryn")), None);
        let place = crate::testutil::TempDir::new();
        let path = place.path().join("agent.plist");
        std::fs::write(&path, agent(program, &times)).unwrap();
        let read = |key: &str| {
            let out = Command::new("/usr/bin/plutil").args(["-extract", key, "raw", "-o", "-"]).arg(&path).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        assert_eq!(read("ProgramArguments.0"), program.to_string_lossy());
        assert_eq!((read("ProgramArguments.1"), read("StartInterval")), (LOOK.into(), "900".into()));
        assert_eq!(read("StartCalendarInterval"), "4");
        assert_eq!((read("StartCalendarInterval.0.Hour"), read("StartCalendarInterval.0.Minute")), ("7".into(), "30".into()));
        assert_eq!((read("StartCalendarInterval.1.Weekday"), read("StartCalendarInterval.2.Weekday")), ("1".into(), "7".into()));
        assert_eq!((read("StartCalendarInterval.3.Day"), read("StartCalendarInterval.3.Month")), ("5".into(), "1".into()));
    }
}
