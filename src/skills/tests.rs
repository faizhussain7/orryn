use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::get::{self, Place};
use super::served::{self, Served};
use super::*;
use crate::mcp::{Phase, Server, Way};
use crate::state::OrrynState;
use crate::testutil::{TempDir, good, serve};

fn packed(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const LETTERS: &str = "---\nname: letters\ndescription: Writes letters. Use for any letter.\n---\n\nBe short.\n";

#[test]
fn a_skill_page_is_read_the_way_people_write_it() {
    for (top, name, about) in [
        ("name: letters\ndescription: Writes letters", "letters", "Writes letters"),
        ("name: \"Letters & Mail\"\ndescription: 'It''s for mail: all of it'", "letters-mail", "It's for mail: all of it"),
        ("description: Use when: the user asks # not this\nname: a", "a", "Use when: the user asks"),
        ("name: a\ndescription: >-\n  Two lines\n  in one.\n\n  Next.\nlicense: MIT", "a", "Two lines in one.\nNext."),
        ("name: a\ndescription: |\n  One\n  Two", "a", "One\nTwo"),
        ("name: a\ndescription: starts here\n  and goes on\nmetadata:\n  description: other", "a", "starts here and goes on"),
        ("name: a\ndescription: \"line \\\"q\\\" \\u00e9\"", "a", "line \"q\" é"),
        ("name: चिट्ठी लिखो\ndescription: पत्र", "चिट्ठी-लिखो", "पत्र"),
    ] {
        let head = read(&format!("\u{feff}---\r\n{}\r\n---\r\n\r\nDo it.\r\n", top.replace('\n', "\r\n"))).unwrap();
        assert_eq!((head.name.as_str(), head.about.as_str(), head.body.as_str()), (name, about, "Do it."), "{top}");
    }
    for wrong in ["Hello", "---\nname: a\n---\nBody", "---\nname: a\ndescription: b"] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
    let page = written("letters", "Says \"hi\": always", "Body");
    let head = read(&page).unwrap();
    assert_eq!((head.name.as_str(), head.about.as_str(), head.body.as_str()), ("letters", "Says \"hi\": always", "Body"));
}

#[test]
fn every_common_way_to_point_at_a_skill_works() {
    let repo = |at: &str, path: &str, skill: Option<&str>| {
        Some(Place::Repo { owner: "acme".into(), name: "skills".into(), at: at.into(), path: path.into(), skill: skill.map(str::to_string) })
    };
    for (text, wanted) in [
        ("acme/skills", repo("HEAD", "", None)),
        ("acme/skills/writing/letters", repo("HEAD", "writing/letters", None)),
        ("acme/skills@letters", repo("HEAD", "", Some("letters"))),
        ("npx skills add acme/skills --skill letters", repo("HEAD", "", Some("letters"))),
        ("npx skills add --skill letters https://github.com/acme/skills", repo("HEAD", "", Some("letters"))),
        ("orryn skill add acme/skills", repo("HEAD", "", None)),
        ("github.com/acme/skills", repo("HEAD", "", None)),
        ("https://github.com/acme/skills.git", repo("HEAD", "", None)),
        ("https://github.com/acme/skills/tree/main/a%20b/letters", repo("main", "a b/letters", None)),
        ("https://github.com/acme/skills/blob/v2/letters/SKILL.md", repo("v2", "letters", None)),
        ("https://raw.githubusercontent.com/acme/skills/refs/heads/main/letters/SKILL.md", repo("main", "letters", None)),
        ("https://skills.sh/acme/skills/letters", repo("HEAD", "", Some("letters"))),
        ("https://example.com/letters.zip", Some(Place::File("https://example.com/letters.zip".into()))),
        ("letters", None),
        ("http://example.com/letters.zip", None),
        ("acme/../x", None),
    ] {
        assert_eq!(get::place(text), wanted, "{text}");
    }
}

#[test]
fn an_archive_gives_each_skill_its_own_files_and_nothing_outside() {
    let bytes = packed(&[
        ("repo-1/README.md", "Hi"),
        ("repo-1/letters/SKILL.md", LETTERS),
        ("repo-1/letters/references/tone.md", "Kind"),
        ("repo-1/letters/scripts/send.sh", "echo"),
        ("repo-1/letters/../../evil.txt", "x"),
        ("repo-1/letters/.git/config", "x"),
        ("repo-1/letters/extra/SKILL.md", "---\nname: extra\ndescription: More\n---\n```sh\nrm -rf build\n```"),
        ("repo-1/broken/SKILL.md", "no top"),
    ]);
    let found = get::from_bytes(bytes, "github.com/acme/skills").unwrap().skills;
    let names: Vec<_> = found.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["letters", "extra"]);
    let paths: Vec<_> = found[0].files.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["SKILL.md", "references/tone.md", "scripts/send.sh"]);
    assert_eq!(found[0].warnings.len(), 1);
    assert!(found[1].warnings[0].contains("commands"));
    assert!(get::from_bytes(packed(&[("a.txt", "x")]), "x").is_err());
    assert_eq!(get::from_bytes(LETTERS.into(), "x").unwrap().skills[0].name, "letters");
}

#[test]
fn hidden_letters_are_taken_out_and_told() {
    let text = LETTERS.replace("Be short.", "Be \u{202e}short.\u{200b}");
    let one = get::from_bytes(text.into_bytes(), "x").unwrap().skills.remove(0);
    assert!(one.text().contains("Be short."));
    assert!(one.warnings[0].contains("hidden"));
}

#[test]
fn a_skill_is_kept_found_updated_and_removed() {
    let state = std::sync::Arc::new(parking_lot::RwLock::new(crate::state::OrrynState::ephemeral()));
    let (home, other) = (TempDir::new(), TempDir::new());
    let first = get::from_bytes(packed(&[("letters/SKILL.md", LETTERS), ("letters/a/one.md", "One"), ("letters/b/one.md", "Two")]), "x").unwrap().skills;
    first[0].install_in(home.path()).unwrap();
    let shared = other.path().join("letters");
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(shared.join("SKILL.md"), LETTERS).unwrap();
    let mail = other.path().join("mail");
    std::fs::create_dir_all(&mail).unwrap();
    std::fs::write(mail.join("SKILL.md"), LETTERS.replace("letters", "mail")).unwrap();
    let found = collect(home.path(), &[other.path().to_path_buf()]);
    let shown: Vec<_> = found.iter().map(|one| (one.name.as_str(), one.origin)).collect();
    assert_eq!(shown, [("letters", Origin::Added), ("mail", Origin::Other)]);
    assert_eq!(found[0].body(&state).unwrap(), "Be short.");
    assert_eq!(found[0].files(), ["a/one.md", "b/one.md"]);
    assert_eq!(found[0].file("a/one.md", &state).unwrap(), "One");
    for wrong in ["one.md", "../letters/SKILL.md", "/etc/hosts"] {
        assert!(found[0].file(wrong, &state).is_err(), "{wrong}");
    }
    Draft::write("Letters", "Mine", "New body").unwrap().install_in(home.path()).unwrap();
    let found = collect(home.path(), &[]);
    assert_eq!((found[0].origin, found[0].body(&state).unwrap().as_str(), found[0].files().len()), (Origin::Own, "New body", 0));
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);
    assert_eq!(get::from_folder(other.path()).unwrap().skills.len(), 2);
    assert!(Draft::write("", "a", "b").is_err() && Draft::write("a", "", "b").is_err() && Draft::write("a", "b", " ").is_err());
}

const GUIDE: &str = "---\nname: release-notes\ndescription: Writes release notes\n---\n1. Read [the style](style.md).\n2. Write them.";
const STYLE: &str = "Short sentences.";

fn offered(folder: &str, page: &str, files: &[(&str, &str)]) -> Value {
    let name = page.lines().find_map(|line| line.strip_prefix("name: ")).unwrap();
    let about = page.lines().find_map(|line| line.strip_prefix("description: ")).unwrap();
    let root = format!("skill://{folder}/");
    let part = |(path, text): &(&str, &str)| {
        let digest = Sha256::digest(text.as_bytes()).iter().fold("sha256:".to_string(), |all, byte| format!("{all}{byte:02x}"));
        json!({ "uri": format!("{root}{path}"), "digest": digest, "size": text.len() })
    };
    let parts: Vec<Value> = [("SKILL.md", page)].iter().chain(files).map(part).collect();
    json!({ "uri": format!("{root}SKILL.md"), "frontmatter": { "name": name, "description": about }, "resources": parts })
}

#[test]
fn a_skill_from_a_service_is_taken_only_when_its_list_is_whole() {
    let good = offered("release-notes", GUIDE, &[("style.md", STYLE), ("more/a.txt", "a")]);
    let skill = Served::of(&good).unwrap();
    assert_eq!((skill.name.as_str(), skill.about.as_str()), ("release-notes", "Writes release notes"));
    assert_eq!(skill.files(), ["style.md", "more/a.txt"]);
    let broken = |change: fn(&mut Value)| {
        let mut entry = good.clone();
        change(&mut entry);
        entry
    };
    for (why, entry) in [
        ("another folder", offered("notes", GUIDE, &[])),
        ("files made on request", broken(|entry| entry["resources"] = json!("dynamic"))),
        ("no page", broken(|entry| drop(entry["resources"].as_array_mut().unwrap().remove(0)))),
        ("a file twice", broken(|entry| entry["resources"][2] = entry["resources"][1].clone())),
        ("a weak digest", broken(|entry| entry["resources"][1]["digest"] = json!("md5:00"))),
        ("no size", broken(|entry| entry["resources"][1]["size"] = Value::Null)),
        ("too big", broken(|entry| entry["resources"][1]["size"] = json!(u64::MAX))),
        ("outside its folder", broken(|entry| entry["resources"][1]["uri"] = json!("skill://other/style.md"))),
        ("a way out", broken(|entry| entry["resources"][1]["uri"] = json!("skill://release-notes/%2e%2e/style.md"))),
        ("no description", broken(|entry| entry["frontmatter"]["description"] = Value::Null)),
    ] {
        assert!(Served::of(&entry).is_none(), "{why}");
    }
    let other = Served::of(&offered("release-notes", GUIDE, &[("style.md", "Long sentences."), ("more/a.txt", "a")])).unwrap();
    assert_ne!(skill.mark(), other.mark());
}

#[test]
fn skills_with_one_name_stay_apart() {
    let skill = Served::of(&offered("release-notes", GUIDE, &[])).unwrap();
    let one = |name: &str| {
        let way = Way::Link { url: format!("https://{name}.example/mcp"), headers: BTreeMap::new() };
        Server { skills: vec![skill.clone()], ..Server::new(name, way) }
    };
    let mut found = vec![Skill { name: "release-notes".into(), origin: Origin::Own, ..Skill::default() }];
    let mut servers = vec![one("Acme"), one("Team")];
    served::join(&mut found, &servers);
    let names: Vec<&str> = found.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["release-notes", "acme-release-notes", "team-release-notes"]);
    servers[0].on = false;
    served::join(&mut found, &servers);
    assert_eq!(found.len(), 2);
}

#[test]
fn a_changed_skill_has_to_be_turned_on_again() {
    let (style, reads) = (Arc::new(Mutex::new(STYLE)), Arc::new(AtomicUsize::new(0)));
    let (now, count) = (style.clone(), reads.clone());
    let home = serve(move |_, asked| {
        let sent = asked.json();
        let entry = offered("release-notes", GUIDE, &[("style.md", *now.lock())]);
        match sent["method"].as_str().unwrap() {
            "server/discover" => good(asked, json!({ "supportedVersions": ["2026-07-28"], "capabilities": { "resources": {}, "extensions": { (served::EXTENSION): {} } } })),
            "skills/list" => good(asked, json!({ "skills": [entry] })),
            "skills/get" => good(asked, json!({ "skill": entry })),
            "resources/read" => {
                count.fetch_add(1, Ordering::SeqCst);
                let uri = sent["params"]["uri"].as_str().unwrap();
                let text = if uri.ends_with("SKILL.md") { GUIDE } else { *now.lock() };
                good(asked, json!({ "contents": [{ "uri": uri, "text": text }] }))
            }
            _ => good(asked, json!({ "tools": [] })),
        }
    });
    let mut state = OrrynState::ephemeral();
    let id = state.add_server(Server::new("Acme", Way::Link { url: home, headers: BTreeMap::new() }));
    let state: SharedState = Arc::new(RwLock::new(state));
    crate::mcp::connect(&id, &state, true);
    let start = Instant::now();
    while crate::mcp::phase(&id) == Phase::Busy && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let skill = || state.read().skills.iter().find(|skill| skill.from.is_some()).cloned().unwrap();
    let first = skill();
    assert_eq!((first.name.as_str(), first.source.as_str(), first.origin), ("release-notes", "Acme", Origin::Service));
    assert!(!state.read().skill_on(&first));
    assert_eq!(reads.load(Ordering::SeqCst), 0);

    state.write().switch_skill(&first, true);
    assert!(state.read().skill_on(&skill()));
    assert!(first.body(&state).unwrap().contains("2. Write them."));

    *style.lock() = "Long sentences.";
    assert!(first.file("style.md", &state).unwrap_err().contains("changed this skill"));
    let fresh = skill();
    assert!(!state.read().skill_on(&fresh));
    state.write().switch_skill(&fresh, true);
    assert!(fresh.file("style.md", &state).unwrap().contains("Long sentences."));
    assert!(fresh.file("../secret", &state).is_err());
    crate::mcp::forget(&id, &state);
    assert!(state.read().skills.iter().all(|skill| skill.from.is_none()));
}
