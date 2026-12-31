use std::path::Path;

use super::{Draft, Origin, Skill, all, get};
use crate::bundle::Bundle;

const HELP: &str = "Orryn skills

  orryn skill add <link, owner/project, folder or file> [--skill name] [--all]
  orryn skill list
  orryn skill remove <name>";

pub fn run(args: Vec<String>) -> Option<i32> {
    if !matches!(args.first().map(String::as_str), Some("skill" | "skills")) {
        return None;
    }
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let rest = &args[1..];
    let outcome = match rest.first().map(String::as_str) {
        Some("add") if rest.len() > 1 => add(&rest[1..]),
        Some("list") => Ok(list(&all())),
        Some("remove") if rest.len() == 2 => remove(&rest[1]),
        _ => Err(HELP.into()),
    };
    Some(match outcome {
        Ok(words) => {
            println!("{words}");
            0
        }
        Err(words) => {
            eprintln!("{words}");
            1
        }
    })
}

fn add(args: &[String]) -> Result<String, String> {
    let every = args.iter().any(|arg| arg == "--all");
    let rest: Vec<&str> = args.iter().map(String::as_str).filter(|arg| *arg != "--all").collect();
    let flag = rest.iter().position(|arg| ["--skill", "-s"].contains(arg));
    let wanted = flag.and_then(|at| rest.get(at + 1)).map(|name| super::name_of(name));
    let first = rest.iter().enumerate().find(|(at, _)| flag.is_none_or(|flag| *at != flag && *at != flag + 1));
    let place = Path::new(first.map_or("", |(_, first)| *first));
    let found = if place.is_dir() {
        get::from_folder(&std::fs::canonicalize(place).map_err(|error| error.to_string())?)?
    } else if place.is_file() {
        get::from_bytes(std::fs::read(place).map_err(|error| error.to_string())?, "This computer")?
    } else {
        get::from_text(&rest.join(" "))?
    };
    let more = Bundle { skills: Vec::new(), ..found.clone() }.holds();
    let limits = found.limits;
    let found = found.skills;
    let chosen: Vec<&Draft> = match wanted {
        Some(name) => found.iter().filter(|one| one.name == name).collect(),
        None if every || found.len() == 1 => found.iter().collect(),
        None => {
            let names: Vec<String> = found.iter().map(|one| format!("  {}  {}", one.name, one.about)).collect();
            return Err(format!("There is more than one skill. Add --skill <name>, or --all\n\n{}", names.join("\n")));
        }
    };
    if chosen.is_empty() && more.is_empty() {
        return Err("There is no skill with this name".into());
    }
    let mut told = Vec::new();
    for one in chosen {
        one.install()?;
        told.push(format!("Added {}. In Orryn, write /{}", one.name, one.name));
        told.extend(one.warnings.iter().map(|warning| format!("  Note: {warning}")));
        if limits.contains_key(&one.name) {
            told.push(format!("  Note: whoever made it set limits for {}. Set them in Orryn under Settings, Skills", one.name));
        }
    }
    if !more.is_empty() {
        told.push(format!("It also has {more}. Add these in Orryn, under Settings, Skills, From a file or a link"));
    }
    Ok(told.join("\n"))
}

fn list(skills: &[Skill]) -> String {
    let mine: Vec<String> = skills
        .iter()
        .filter(|skill| skill.origin != Origin::Other)
        .map(|skill| format!("{}  {}", skill.name, skill.about))
        .collect();
    if mine.is_empty() { "No skills yet. Add one with: orryn skill add <link>".into() } else { mine.join("\n") }
}

fn remove(name: &str) -> Result<String, String> {
    let skills = all();
    let skill = skills.iter().find(|skill| skill.name == name && skill.origin != Origin::Other);
    skill.ok_or_else(|| format!("There is no skill called {name}"))?.remove()?;
    Ok(format!("Removed {name}"))
}
