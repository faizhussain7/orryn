use std::collections::BTreeMap;

use serde_json::json;

use super::*;
use crate::mcp::Way;
use crate::routines::WEEKDAYS;
use crate::skills::get;
use crate::skills::limits::Power;
use crate::testutil::TempDir;

const LETTERS: &str = "---\nname: letters\ndescription: Writes letters\n---\nBe short.";

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn opened(files: &[(&str, &str)]) -> Result<Bundle, String> {
    get::from_bytes(packed(files), "example.com")
}

fn link(name: &str, url: &str, headers: &[(&str, &str)]) -> Server {
    let headers = headers.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
    Server::new(name, Way::Link { url: url.into(), headers })
}

fn program(name: &str, command: &str, args: &[&str], env: &[(&str, &str)]) -> Server {
    let env = env.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
    Server::new(name, Way::Local { command: command.into(), args: args.iter().map(|arg| arg.to_string()).collect(), env })
}

#[test]
fn a_plugin_brings_its_skills_commands_and_services() {
    let services = json!({ "mcpServers": {
        "notes": { "type": "http", "url": "https://${NOTES_HOST:-notes.example.com}/mcp", "headers": { "Authorization": "Bearer ${TOKEN}", "X-Team": "${TEAM}" } },
        "files": { "command": "npx", "args": ["-y", "files-mcp"], "env": { "API_KEY": "${API_KEY}", "MODE": "safe" } },
        "inner": { "command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/server.js"] },
        "keyed": { "type": "http", "url": "https://keyed.example.com/${KEYED_KEY}/mcp" },
    } });
    let bundle = opened(&[
        ("kit-1/.claude-plugin/plugin.json", r#"{ "name": "kit", "description": "For\u200b the team", "author": { "name": "Sara Khan" }, "mcpServers": "./more.json" }"#),
        ("kit-1/.mcp.json", &services.to_string()),
        ("kit-1/more.json", r#"{ "tasks": { "url": "https://tasks.example.com/mcp" } }"#),
        ("kit-1/skills/letters/SKILL.md", LETTERS),
        ("kit-1/commands/tidy.md", "# Tidy the notes\nMake $ARGUMENTS short."),
        ("kit-1/commands/letters.md", "Another one"),
        ("kit-1/hooks/hooks.json", "{}"),
    ])
    .unwrap();
    assert_eq!((bundle.name.as_str(), bundle.about.as_str(), bundle.maker.as_str()), ("kit", "For the team", "Sara Khan"));
    let skills: Vec<_> = bundle.skills.iter().map(|skill| (skill.name.as_str(), skill.about.as_str())).collect();
    assert_eq!(skills, [("letters", "Writes letters"), ("tidy", "Tidy the notes")]);
    assert!(bundle.skills[1].text().contains("Make $ARGUMENTS short."));
    let services: BTreeMap<&str, &Way> = bundle.services.iter().map(|server| (server.name.as_str(), &server.way)).collect();
    assert_eq!(services.keys().copied().collect::<Vec<_>>(), if crate::mcp::LOCAL { vec!["Files", "Notes", "Tasks"] } else { vec!["Notes", "Tasks"] });
    assert!(matches!(services["Notes"], Way::Link { url, headers } if url == "https://notes.example.com/mcp" && headers.is_empty()));
    if let Some(Way::Local { env, .. }) = services.get("Files") {
        assert_eq!((env["API_KEY"].as_str(), env["MODE"].as_str()), ("", "safe"));
    }
    let notes = bundle.notes.join("\n");
    for told in ["X-Team", "inner is a program inside this bundle", "KEYED_KEY", "only Claude Code"] {
        assert!(notes.contains(told), "{told}: {notes}");
    }
    assert_eq!(bundle.holds(), if crate::mcp::LOCAL { "2 skills, 3 services" } else { "2 skills, 2 services" });
}

#[test]
fn what_is_shared_comes_back_whole_and_without_any_key() {
    let mut morning = Routine { at: Some(8 * 60 + 5), days: WEEKDAYS, ..Routine::new("Plan", "Plan my day", Start::Time) };
    morning.device = Some("phone".into());
    let hourly = Routine::new("Look", "Look at the news", Start::Every(90));
    let once = Routine::new("Once", "Call Sam", Start::Once(1));
    let bundle = Bundle {
        name: "My Kit".into(),
        skills: get::from_bytes(LETTERS.into(), "x").unwrap().skills,
        services: vec![
            link("Notes", "https://notes.example.com/s/a8Kd92mXw0qLz71PbTe4/mcp?key=hush-hush&view=all", &[("Authorization", "Bearer hush-hush")]),
            program("Base", "npx", &["-y", "@example/base@1.2.3", "--token", "hush-hush", "--url=postgres://me:hush-hush@db/x", "--read-only"], &[("KEY", "hush-hush")]),
            link("Tasks", "https://tasks.example.com/mcp", &[]),
        ],
        routines: vec![morning, hourly, once],
        limits: [("letters".to_string(), Limits::from([Power::Web, Power::Files]))].into(),
        ..Bundle::default()
    };
    assert_eq!(bundle.services.iter().map(keyless).collect::<Vec<_>>(), [false, false, true]);
    let file = pack(&bundle).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file.clone())).unwrap();
    for at in 0..zip.len() {
        let mut text = String::new();
        let mut one = zip.by_index(at).unwrap();
        std::io::Read::read_to_string(&mut one, &mut text).unwrap();
        for secret in ["hush", "a8Kd92mXw0qLz71PbTe4", "phone"] {
            assert!(!text.contains(secret), "{text}");
        }
        assert!(!text.contains("base@1.2.3") || text.contains("--read-only") && text.contains("view=all"), "{text}");
    }
    let back = get::from_bytes(file, "a file").unwrap();
    assert_eq!((back.name.as_str(), back.about.as_str()), ("my-kit", "1 skill, 3 services, 3 routines"));
    assert_eq!(back.skills[0].files, bundle.skills[0].files);
    assert_eq!(back.limits, bundle.limits);
    assert_eq!(back.services.iter().map(|server| server.name.as_str()).collect::<Vec<_>>(), ["Tasks"]);
    assert_eq!(back.notes.len(), 2, "{:?}", back.notes);
    let routines: Vec<_> = back.routines.iter().map(|one| (one.name.as_str(), one.at, one.days, one.on, one.start.clone())).collect();
    assert_eq!(routines, [("Plan", Some(485), WEEKDAYS, false, Start::Time), ("Look", None, crate::routines::EVERY_DAY, false, Start::Every(90))]);
    assert!(pack(&Bundle { name: "Empty".into(), ..Bundle::default() }).is_err() && pack(&Bundle { name: String::new(), ..bundle }).is_err());
}

#[test]
fn a_folder_with_only_services_is_enough_and_an_empty_one_is_told() {
    let folder = TempDir::new();
    std::fs::write(folder.path().join("readme.txt"), "Hi").unwrap();
    assert!(get::from_folder(folder.path()).is_err());
    std::fs::write(folder.path().join(".mcp.json"), r#"{ "mcpServers": { "tasks": { "url": "https://tasks.example.com/mcp" } } }"#).unwrap();
    let bundle = get::from_folder(folder.path()).unwrap();
    assert_eq!((bundle.holds().as_str(), bundle.name.as_str()), ("1 service", ""));
    let plain = get::from_bytes(br#"{ "mcpServers": { "tasks": { "url": "https://tasks.example.com/mcp" } } }"#.to_vec(), "x").unwrap();
    assert_eq!(plain.services[0].name, "Tasks");
    std::fs::write(folder.path().join(".mcp.json"), "{ not json").unwrap();
    assert!(get::from_folder(folder.path()).unwrap_err().contains(".mcp.json"));
}

#[test]
fn a_place_with_many_bundles_gives_their_skills_and_says_so() {
    let files = [
        ("shop-1/one/.claude-plugin/plugin.json", r#"{ "name": "one" }"#),
        ("shop-1/one/skills/letters/SKILL.md", LETTERS),
        ("shop-1/two/.claude-plugin/plugin.json", r#"{ "name": "two" }"#),
        ("shop-1/two/.mcp.json", r#"{ "mcpServers": { "tasks": { "url": "https://tasks.example.com/mcp" } } }"#),
    ];
    let all = opened(&files).unwrap();
    assert_eq!((all.skills.len(), all.services.len(), all.name.as_str()), (1, 0, ""));
    assert!(all.notes[0].contains("2 bundles in it: one, two"), "{:?}", all.notes);
}

#[test]
fn odd_routines_and_limits_in_a_bundle_are_left_out() {
    let own = json!({
        "routines": [
            { "name": "Good", "ask": "Do it", "at": "7:30", "days": ["sat", "Sun", "Someday"] },
            { "name": "Fast", "ask": "Do it", "every": 1 },
            { "name": "No time", "ask": "Do it" },
            { "name": "", "ask": "Do it", "at": "7:30" },
            { "ask": "Do it", "at": "7:30" },
        ],
        "limits": { "letters": ["web", "telepathy"], "someone-else": ["web"] },
    });
    let bundle = opened(&[("orryn.json", &own.to_string()), ("letters/SKILL.md", LETTERS)]).unwrap();
    let routines: Vec<_> = bundle.routines.iter().map(|one| (one.name.as_str(), one.days, one.on)).collect();
    assert_eq!(routines, [("Good", crate::routines::WEEKENDS, false), ("Fast", crate::routines::EVERY_DAY, false)]);
    assert_eq!(bundle.routines[1].start, Start::Every(crate::routines::SHORTEST));
    assert_eq!(bundle.limits, [("letters".to_string(), Limits::from([Power::Web]))].into());
    assert!(bundle.notes[0].contains("does not know"));
}
