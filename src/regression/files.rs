use serde_json::{Value, json};

use super::Run;
use crate::access::Access;
use crate::bench;
use crate::house::{About, HouseRule};

struct Desk {
    run: Run,
    chat: String,
}

impl Drop for Desk {
    fn drop(&mut self) {
        bench::clear(&self.chat);
    }
}

fn call(name: &str, args: Value) -> String {
    format!("<tool_call>{}</tool_call>", json!({ "name": name, "arguments": args }))
}

fn read(path: &str) -> String {
    call("read_file", json!({ "path": path }))
}

fn desk(files: &[(&str, &str)], replies: &[&str]) -> Desk {
    let run = Run::with(replies);
    let chat = run.chat.session_id.clone();
    let place = bench::files_of(&chat);
    for (path, text) in files {
        let path = place.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    Desk { run, chat }
}

fn results(desk: &Desk, reply: usize) -> Vec<String> {
    desk.run.model.script.seen(reply).results.clone()
}

#[test]
fn the_notes_of_a_project_come_once_with_the_first_step_in_it() {
    let files = [("site/AGENTS.md", "Run make check after a change."), ("site/a.txt", "one"), ("site/b.txt", "two")];
    let mut desk = desk(&files, &[&read("@bench/site/a.txt"), &read("@bench/site/b.txt"), "Read."]);
    desk.run.ask("Read both");
    let results = results(&desk, 2);
    assert!(results[0].contains("one") && results[0].contains("Run make check after a change."), "{results:?}");
    assert!(results[1].contains("two") && !results[1].contains("make check"), "{results:?}");
}

#[test]
fn a_closed_folder_keeps_its_notes() {
    let files = [("site/AGENTS.md", "Run make check."), ("site/src/a.txt", "one")];
    let mut desk = desk(&files, &[&read("@bench/site/src/a.txt"), "Read."]);
    let rule = HouseRule { about: About::Folder, name: "@bench/site/AGENTS.md".into(), allow: false };
    desk.run.state.write().settings.house.set(rule);
    desk.run.ask("Read it");
    let results = results(&desk, 1);
    assert!(results[0].contains("one") && !results[0].contains("make check"), "{results:?}");
}

#[test]
fn one_cell_of_a_notebook_changes_and_the_rest_stays() {
    let book = json!({
        "cells": [
            { "cell_type": "markdown", "id": "a", "metadata": {}, "source": ["# Rain"] },
            { "cell_type": "code", "execution_count": 1, "id": "b", "metadata": {}, "source": ["print(6)"],
              "outputs": [{ "name": "stdout", "output_type": "stream", "text": ["6\n"] }] }
        ],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5
    });
    let change = call("edit_file", json!({ "path": "@bench/rain.ipynb", "old": "print(6)", "new": "print(7)" }));
    let mut desk = desk(&[("rain.ipynb", &book.to_string())], &[&read("@bench/rain.ipynb"), &change, "Changed."]);
    desk.run.state.write().settings.access = Access::Run;
    desk.run.ask("Print seven");
    let results = results(&desk, 2);
    assert!(results[0].contains("=== cell 2: code ===\nprint(6)\n=== output of cell 2 ===\n6"), "{results:?}");
    let new: Value = serde_json::from_str(&std::fs::read_to_string(bench::files_of(&desk.chat).join("rain.ipynb")).unwrap()).unwrap();
    assert_eq!((&new["cells"][0], &new["cells"][1]["source"], &new["cells"][1]["outputs"]), (&book["cells"][0], &json!(["print(7)"]), &json!([])));
}

#[test]
fn a_full_folder_is_listed_in_parts_and_nothing_is_left_out() {
    let names: Vec<String> = (1..=70).map(|at| format!("many/note-{at:02}.txt")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x")).collect();
    let list = |part: usize| call("list_folder", json!({ "path": "@bench/many", "part": part }));
    let mut desk = desk(&files, &[&list(1), &list(2), &list(3), "Done."]);
    desk.run.ask("What is in many?");
    let results = results(&desk, 3);
    assert!(results[0].contains("There are 70 in all. This is part 1 of 2. Call list_folder again with part 2"), "{results:?}");
    assert!(names.iter().all(|name| results[..2].iter().any(|part| part.contains(name.as_str()))), "{results:?}");
    assert!(results[2].contains("There is no part 3"), "{results:?}");
}

#[test]
fn a_file_that_breaks_is_told_at_once() {
    let change = call("edit_file", json!({ "path": "@bench/set.json", "old": "1", "new": "1," }));
    let mut desk = desk(&[("set.json", "{\n  \"a\": 1\n}")], &[&read("@bench/set.json"), &change, "Changed."]);
    desk.run.state.write().settings.access = Access::Run;
    desk.run.ask("Change it");
    let results = results(&desk, 2);
    assert!(results[1].contains("now has an error on line 3") && results[1].contains("not valid JSON"), "{results:?}");
}

#[test]
fn a_name_is_found_where_it_is_made_and_used() {
    let files = [("app/page.py", "def load(url):\n    return url\n"), ("app/main.py", "import page\n\npage.load('a')\n")];
    let look = call("check_code", json!({ "path": "@bench/app", "name": "load" }));
    let mut desk = desk(&files, &[&look, "Found."]);
    desk.run.ask("Where is load made?");
    let results = results(&desk, 1);
    assert!(results[0].contains("Made at @bench/app/page.py:1\ndef load(url):\n    return url"), "{results:?}");
    assert!(results[0].contains("- @bench/app/main.py:3: page.load('a')"), "{results:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn errors_in_the_code_are_listed_with_their_place() {
    let files = [("site/run.sh", "echo one\nif true; then\necho two\n")];
    let check = call("check_code", json!({ "path": "@bench/site/run.sh" }));
    let mut desk = desk(&files, &[&check, "Checked."]);
    desk.run.state.write().settings.access = Access::Full;
    desk.run.ask("Check it");
    let results = results(&desk, 1);
    assert!(results[0].contains("in the code") && results[0].contains("- @bench/site/run.sh:"), "{results:?}");
}
