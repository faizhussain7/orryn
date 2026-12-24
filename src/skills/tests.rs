use std::io::Write;

use super::get::{self, Place};
use super::*;
use crate::testutil::TempDir;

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
    let found = get::from_bytes(bytes, "github.com/acme/skills").unwrap();
    let names: Vec<_> = found.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["letters", "extra"]);
    let paths: Vec<_> = found[0].files.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(paths, ["SKILL.md", "references/tone.md", "scripts/send.sh"]);
    assert_eq!(found[0].warnings.len(), 1);
    assert!(found[1].warnings[0].contains("commands"));
    assert!(get::from_bytes(packed(&[("a.txt", "x")]), "x").is_err());
    assert_eq!(get::from_bytes(LETTERS.into(), "x").unwrap()[0].name, "letters");
}

#[test]
fn hidden_letters_are_taken_out_and_told() {
    let text = LETTERS.replace("Be short.", "Be \u{202e}short.\u{200b}");
    let one = get::from_bytes(text.into_bytes(), "x").unwrap().remove(0);
    assert!(one.text().contains("Be short."));
    assert!(one.warnings[0].contains("hidden"));
}

#[test]
fn a_skill_is_kept_found_updated_and_removed() {
    let (home, other) = (TempDir::new(), TempDir::new());
    let first = get::from_bytes(packed(&[("letters/SKILL.md", LETTERS), ("letters/a/one.md", "One"), ("letters/b/one.md", "Two")]), "x").unwrap();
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
    assert_eq!(found[0].body().unwrap(), "Be short.");
    assert_eq!(found[0].files(), ["a/one.md", "b/one.md"]);
    assert_eq!(found[0].file("a/one.md").unwrap(), "One");
    for wrong in ["one.md", "../letters/SKILL.md", "/etc/hosts"] {
        assert!(found[0].file(wrong).is_err(), "{wrong}");
    }
    Draft::write("Letters", "Mine", "New body").unwrap().install_in(home.path()).unwrap();
    let found = collect(home.path(), &[]);
    assert_eq!((found[0].origin, found[0].body().unwrap().as_str(), found[0].files().len()), (Origin::Own, "New body", 0));
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);
    assert_eq!(get::from_folder(other.path()).unwrap().len(), 2);
    assert!(Draft::write("", "a", "b").is_err() && Draft::write("a", "", "b").is_err() && Draft::write("a", "b", " ").is_err());
}
