use std::collections::BTreeSet;

use super::{Pair, computer, phone};
use crate::genui::{Picture, UiBlock};
use crate::link::share::{SYNC, round};
use crate::link::things::{Entry, Key, Kind};
use crate::projects::File;
use crate::regression::Run;
use crate::state::{ChatSession, MemoryItem, OrrynState, SavedMessage, SharedState, pictures};

struct Both {
    desk: Pair,
    phone: Run,
}

fn both() -> Both {
    let mut desk = computer(&[], false);
    desk.computer.state.write().devices[0].sync = true;
    desk.account.sync = true;
    let phone = phone(&[], &[], &desk.account);
    Both { desk, phone }
}

impl Both {
    fn desk(&self) -> &SharedState {
        &self.desk.computer.state
    }

    fn phone(&self) -> &SharedState {
        &self.phone.state
    }

    fn sync(&self) {
        round(&self.desk.account, self.phone()).unwrap();
    }

    fn settled(&self) {
        self.sync();
        assert_eq!(all(self.desk()), all(self.phone()));
    }
}

fn all(state: &SharedState) -> BTreeSet<(Key, String)> {
    let entries = OrrynState::index(state, &Kind::ALL.into()).entries.into_iter();
    entries.map(|Entry { key, print, .. }| (key, print)).collect()
}

fn chat(id: &str, words: &[&str], at: i64) -> ChatSession {
    let messages = words.iter().zip(1..).map(|(body, id)| SavedMessage {
        id,
        user: id % 2 == 1,
        body: (*body).to_string(),
        ..SavedMessage::default()
    });
    ChatSession { id: id.into(), title: words[0].into(), updated_at: at, messages: messages.collect(), ..ChatSession::default() }
}

fn memory(id: &str, text: &str) -> MemoryItem {
    MemoryItem { id: id.into(), text: text.into(), created_at: 1 }
}

fn edit(state: &SharedState, id: &str, words: &[&str], at: i64) {
    let mut state = state.write();
    let known = state.sessions.iter_mut().find(|one| one.id == id).unwrap();
    *known = ChatSession { title: known.title.clone(), ..chat(id, words, at) };
}

fn bodies(state: &SharedState, id: &str) -> Vec<String> {
    let state = state.read();
    let found = state.sessions.iter().find(|one| one.id == id);
    found.map(|one| one.messages.iter().map(|message| message.body.clone()).collect()).unwrap_or_default()
}

#[test]
fn chats_memories_projects_and_pictures_become_the_same_on_both() {
    let both = both();
    {
        let mut desk = both.desk().write();
        let mut with_picture = chat("desk", &["A cat please", "Here"], 5);
        let cat = Picture { id: "cat".into(), title: "Cat".into(), page_url: String::new(), bytes: vec![7; 90].into() };
        with_picture.messages[1].blocks = vec![UiBlock::Gallery { title: "Cats".into(), items: vec![cat] }];
        desk.sessions.push(with_picture);
        desk.memories.push(memory("one", "Likes tea"));
        desk.change_project("Work", |project| project.add(File::new("plan.txt", "The plan"))).unwrap();
    }
    {
        let mut phone = both.phone().write();
        phone.sessions.push(ChatSession { folder: Some("work".into()), ..chat("phone", &["Hello", "Hi"], 9) });
        phone.memories.extend([memory("two", "Likes tea"), memory("three", "Lives in Rome")]);
        phone.change_project("work", |project| project.instruct("Be short."));
    }
    both.settled();
    let phone = both.phone().read();
    assert_eq!(phone.sessions.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["phone", "desk"]);
    assert_eq!(phone.sessions[0].folder.as_deref(), Some("Work"));
    assert_eq!(pictures(&phone.sessions[1]).next().unwrap().bytes.len(), 90);
    assert_eq!(phone.memories.len(), 2);
    assert_eq!((phone.projects.len(), phone.projects[0].files.len()), (1, 1));
    assert_eq!(phone.projects[0].instructions, "Be short.");
    drop(phone);
    let before = all(both.phone());
    both.settled();
    assert_eq!(all(both.phone()), before);
}

#[test]
fn later_changes_and_deletions_go_the_right_way() {
    let both = both();
    for (id, at) in [("a", 1), ("b", 2), ("c", 3), ("d", 4)] {
        both.desk().write().sessions.push(chat(id, &["Hello", "Hi"], at));
    }
    both.desk().write().memories.push(memory("m", "Likes tea"));
    both.settled();
    edit(both.desk(), "a", &["Hello", "Hi", "More", "Sure"], 10);
    both.phone().write().rename_session("b", "Named here");
    both.phone().write().delete_session("c");
    both.desk().write().delete_session("d");
    both.desk().write().forget_memory("m").unwrap();
    both.settled();
    assert_eq!(bodies(both.phone(), "a").len(), 4);
    let desk = both.desk().read();
    assert_eq!(desk.sessions.iter().map(|one| one.id.as_str()).collect::<BTreeSet<_>>(), BTreeSet::from(["a", "b"]));
    assert_eq!(desk.sessions.iter().find(|one| one.id == "b").unwrap().title, "Named here");
    assert!(desk.memories.is_empty() && both.phone().read().memories.is_empty());
}

#[test]
fn a_change_wins_over_a_deletion_on_the_other_side() {
    let both = both();
    both.desk().write().sessions.extend([chat("a", &["Hello", "Hi"], 1), chat("b", &["Hello", "Hi"], 1)]);
    both.settled();
    both.desk().write().delete_session("a");
    edit(both.phone(), "a", &["Hello", "Hi", "More"], 5);
    both.phone().write().delete_session("b");
    edit(both.desk(), "b", &["Hello", "Hi", "More"], 5);
    both.settled();
    assert!([both.desk(), both.phone()].iter().all(|side| ["a", "b"].iter().all(|id| bodies(side, id).len() == 3)));
}

#[test]
fn a_chat_that_went_on_in_two_places_is_kept_twice() {
    let both = both();
    both.desk().write().sessions.push(chat("a", &["Hello", "Hi"], 1));
    both.settled();
    edit(both.desk(), "a", &["Hello", "Hi", "At the desk"], 5);
    edit(both.phone(), "a", &["Hello", "Hi", "On the phone"], 9);
    both.settled();
    let phone = both.phone().read();
    let last: Vec<&str> = phone.sessions.iter().map(|one| one.messages[2].body.as_str()).collect();
    assert_eq!(last, ["On the phone", "At the desk"]);
    assert_eq!((phone.sessions[0].id.as_str(), phone.sessions[1].title.as_str()), ("a", "Hello (copy)"));
}

#[test]
fn a_chat_that_only_went_on_in_one_place_is_not_doubled() {
    let both = both();
    both.desk().write().sessions.push(chat("a", &["Hello", "Hi"], 1));
    both.phone().write().sessions.push(ChatSession { pinned: true, ..chat("a", &["Hello", "Hi", "More"], 1) });
    both.settled();
    let desk = both.desk().read();
    assert_eq!((desk.sessions.len(), desk.sessions[0].messages.len(), desk.sessions[0].pinned), (1, 3, true));
}

#[test]
fn a_full_list_drops_nothing_on_either_side() {
    let both = both();
    both.desk().write().sessions.extend((0..200).map(|at| chat(&format!("desk {at}"), &["Hello"], 1_000 + at)));
    both.phone().write().sessions.extend((0..150).map(|at| chat(&format!("phone {at}"), &["Hello"], at)));
    both.sync();
    assert_eq!((both.desk().read().sessions.len(), both.phone().read().sessions.len()), (200, 200));
    let kept = both.phone().read().sessions.iter().filter(|one| one.id.starts_with("phone")).count();
    assert_eq!(kept, 150);
    both.phone().write().upsert_session(chat("new", &["Hello"], 5_000));
    let gone = ["desk 150", "desk 199"].map(|id| bodies(both.phone(), id).is_empty());
    assert_eq!(gone, [false, false]);
    both.sync();
    assert_eq!(both.desk().read().sessions.iter().filter(|one| one.id.starts_with("desk")).count(), 200);
}

#[test]
fn turning_it_off_and_on_again_deletes_nothing() {
    let both = both();
    both.desk().write().sessions.push(chat("a", &["Hello", "Hi"], 1));
    both.settled();
    let id = both.desk.account.id.clone();
    both.phone().write().change_cloud(&id, |account| account.sync = false);
    both.phone().write().delete_session("a");
    both.phone().write().change_cloud(&id, |account| account.sync = true);
    both.settled();
    assert_eq!(bodies(both.phone(), "a").len(), 2);
}

#[test]
fn nothing_leaves_a_computer_that_did_not_allow_it() {
    let both = both();
    both.desk().write().sessions.push(chat("a", &["Private"], 1));
    both.phone().write().sessions.push(chat("b", &["Mine"], 1));
    both.desk().write().devices[0].sync = false;
    let why = round(&both.desk.account, both.phone()).unwrap_err();
    assert!(why.contains(SYNC), "{why}");
    assert_eq!((both.desk().read().sessions.len(), both.phone().read().sessions.len()), (1, 1));
}

#[test]
fn an_answer_that_is_still_being_written_waits() {
    let both = both();
    let mut writing = chat("a", &["Hello", "Hi the"], 1);
    writing.messages[1].unfinished = Some(0);
    both.desk().write().sessions.push(writing);
    both.sync();
    assert!(both.phone().read().sessions.is_empty());
    edit(both.desk(), "a", &["Hello", "Hi there"], 2);
    both.settled();
}

#[test]
fn an_open_chat_follows_the_other_device() {
    let mut both = both();
    both.phone().write().sessions.push(chat("a", &["Hello", "Hi"], 1));
    both.phone.chat.open_session("a", &both.phone.state);
    both.settled();
    edit(both.desk(), "a", &["Hello", "Hi there"], 5);
    both.sync();
    assert!(both.phone.chat.catch_up(&both.phone.state));
    assert_eq!(both.phone.chat.messages[1].body, "Hi there");
    both.desk().write().delete_session("a");
    both.sync();
    assert!(both.phone.chat.catch_up(&both.phone.state));
    both.phone.chat.new_session(&both.phone.state);
    assert!(both.phone().read().sessions.is_empty(), "a deleted chat came back");
    assert!(all(both.phone()).iter().all(|(key, _)| key.kind != Kind::Chat));
}
