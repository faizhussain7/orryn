use std::path::Path;
use std::process::{Command, Stdio};

use chrono::{DateTime, Local, Timelike};

use super::times::Times;
use super::{LOOK, QUIETLY};
use crate::platform::without_console;

const NAME: &str = "Orryn routines";
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn stamp(at: DateTime<Local>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn triggers(times: &Times, now: DateTime<Local>) -> String {
    let today = |at: u16| now.with_hour(u32::from(at / 60)).and_then(|now| now.with_minute(u32::from(at % 60))).and_then(|now| now.with_second(0)).unwrap_or(now);
    let daily = times.daily.iter().map(|(at, days)| {
        let on: String = DAYS.iter().enumerate().filter(|(day, _)| days & (1 << day) != 0).map(|(_, name)| format!("<{name}/>")).collect();
        format!(
            "<CalendarTrigger><StartBoundary>{}</StartBoundary><ScheduleByWeek><WeeksInterval>1</WeeksInterval><DaysOfWeek>{on}</DaysOfWeek></ScheduleByWeek></CalendarTrigger>",
            stamp(today(*at))
        )
    });
    let once = times.once.iter().map(|at| format!("<TimeTrigger><StartBoundary>{}</StartBoundary></TimeTrigger>", stamp(*at)));
    let every = times.every.map(|minutes| {
        let from = now + chrono::Duration::minutes(i64::from(minutes));
        format!("<TimeTrigger><StartBoundary>{}</StartBoundary><Repetition><Interval>PT{minutes}M</Interval></Repetition></TimeTrigger>", stamp(from))
    });
    daily.chain(once).chain(every).collect()
}

fn task(program: &Path, times: &Times, now: DateTime<Local>) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\"><RegistrationInfo><Description>Starts the routines you set in Orryn while Orryn is closed.</Description></RegistrationInfo><Triggers>{}</Triggers><Principals><Principal id=\"Author\"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><StartWhenAvailable>true</StartWhenAvailable><Enabled>true</Enabled></Settings><Actions Context=\"Author\"><Exec><Command>{}</Command><Arguments>{LOOK}</Arguments></Exec></Actions></Task>",
        triggers(times, now),
        plain(&program.to_string_lossy()),
    )
}

fn schtasks(args: &[&str]) -> Result<(), String> {
    let mut command = Command::new("schtasks.exe");
    let out = without_console(command.args(args).stdin(Stdio::null())).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn make(name: &str, text: &str) -> Result<(), String> {
    let path = crate::paths::data_dir().join("routines.xml");
    let bytes: Vec<u8> = [0xFEFF].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let made = schtasks(&["/Create", "/TN", name, "/XML", &path.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(&path);
    made
}

fn remembered(times: &Times, program: &Path) -> String {
    let once: Vec<i64> = times.once.iter().map(DateTime::timestamp).collect();
    format!("{:?} {once:?} {:?} {}", times.daily, times.every, program.display())
}

pub fn set(times: &Times) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let note = crate::paths::data_dir().join("routines.set");
    let known = std::fs::read_to_string(&note).ok();
    if times.none() {
        if known.is_some() {
            schtasks(&["/Delete", "/TN", NAME, "/F"])?;
            let _ = std::fs::remove_file(note);
        }
        return Ok(());
    }
    let wanted = remembered(times, &program);
    if known.as_ref() == Some(&wanted) && schtasks(&["/Query", "/TN", NAME]).is_ok() {
        return Ok(());
    }
    make(NAME, &task(&program, times, Local::now()))?;
    std::fs::write(note, wanted).map_err(|e| e.to_string())
}

pub fn open_quietly() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(program).arg(QUIETLY).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn windows_takes_the_task_orryn_writes() {
        const TRIED: &str = "Orryn routines test";
        let once = Local.with_ymd_and_hms(2099, 1, 5, 9, 30, 0).unwrap();
        let times = Times { daily: vec![(450, 0b111_1111), (1080, 0b100_0001)], once: vec![once], every: Some(15), next: None };
        let text = task(Path::new("C:\\A & B\\orryn.exe"), &times, Local::now());
        make(TRIED, &text).unwrap();
        schtasks(&["/Query", "/TN", TRIED]).unwrap();
        schtasks(&["/Delete", "/TN", TRIED, "/F"]).unwrap();
    }
}
