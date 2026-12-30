use std::sync::Arc;

use super::{Pair, computer, phone};
use crate::link::share::{SYNC_ABOUT, SYNC_PAPERS, round};
use crate::link::things::Own;
use crate::personal::{Copy, Document, Person, Profile, Sort};
use crate::regression::Run;
use crate::state::{MemoryItem, SharedState};

const BOTH: Own = Own { about: true, papers: true };
const ABOUT: Own = Own { about: true, papers: false };

struct Two {
    desk: Pair,
    phone: Run,
}

fn two(desk: Own, phone_side: Own) -> Two {
    let mut pair = computer(&[], false);
    pair.computer.state.write().devices[0].own = desk;
    pair.account.own = phone_side;
    let phone = phone(&[], &[], &pair.account);
    Two { desk: pair, phone }
}

impl Two {
    fn desk(&self) -> &SharedState {
        &self.desk.computer.state
    }

    fn phone(&self) -> &SharedState {
        &self.phone.state
    }

    fn sync(&self) -> Result<(), String> {
        round(&self.desk.account, self.phone())
    }
}

fn person(id: &str, name: &str) -> Person {
    Person { id: id.into(), name: name.into(), ..Person::default() }
}

fn passport(number: &str) -> Document {
    let copies = vec![Copy::new("passport.jpg", vec![9; 70].into())];
    Document { sort: Sort::Passport, number: number.into(), copies, ..Document::default() }
}

fn fill(state: &SharedState) {
    let mut state = state.write();
    state.change_profile(|profile| profile.name = "Sara Khan".into()).unwrap();
    state.keep_person(person("o", "Omar Khan")).unwrap();
    state.keep_paper(passport("X1234567")).unwrap();
}

fn held(state: &SharedState) -> (String, usize, usize) {
    let state = state.read();
    (state.personal.profile.name.clone(), state.personal.people.len(), state.personal.papers.len())
}

#[test]
fn nothing_personal_moves_until_both_sides_allow_it() {
    for (desk, here) in [(Own::default(), BOTH), (BOTH, Own::default())] {
        let two = two(desk, here);
        fill(two.desk());
        let answer = two.sync();
        assert_eq!(answer.is_err(), here == BOTH, "{answer:?}");
        assert_eq!(held(two.phone()), (String::new(), 0, 0));
        assert!(two.phone().read().sessions.is_empty());
    }
}

#[test]
fn everything_about_me_becomes_the_same_with_the_scans() {
    let two = two(BOTH, BOTH);
    fill(two.desk());
    two.desk().write().memories.push(MemoryItem { id: "m".into(), text: "Likes tea".into(), created_at: 1 });
    two.sync().unwrap();
    assert_eq!(held(two.phone()), ("Sara Khan".into(), 1, 1));
    let phone = two.phone().read();
    let copy = &phone.personal.papers[0].copies[0];
    assert_eq!(phone.copy_of(copy).unwrap(), Arc::<[u8]>::from(vec![9; 70]));
    assert!(phone.memories.is_empty(), "chats and memories have their own switch");
}

#[test]
fn photos_of_people_and_links_go_along() {
    let two = two(ABOUT, ABOUT);
    fill(two.desk());
    let photo: Arc<[u8]> = vec![7; 90].into();
    let link = crate::personal::links::read("https://github.com/sarak", None).unwrap();
    {
        let mut desk = two.desk().write();
        desk.keep_person(Person { photo: photo.clone(), ..person("o", "Omar Khan") }).unwrap();
        desk.change_profile(|profile| profile.links.push(link.clone())).unwrap();
    }
    two.sync().unwrap();
    {
        let mut phone = two.phone().write();
        assert_eq!(phone.personal.people[0].photo, photo);
        assert_eq!(phone.personal.profile.links, [link]);
        phone.keep_person(person("o", "Omar Khan")).unwrap();
    }
    two.sync().unwrap();
    assert!(two.desk().read().personal.people[0].photo.is_empty(), "a photo removed on one goes on both");
}

#[test]
fn documents_stay_where_they_are_when_only_about_me_is_shared() {
    let two = two(ABOUT, BOTH);
    fill(two.desk());
    two.phone().write().keep_paper(passport("Z7654321")).unwrap();
    let why = two.sync().unwrap_err();
    assert!(why.contains(SYNC_PAPERS) && !why.contains(SYNC_ABOUT), "{why}");
    assert_eq!(held(two.phone()), ("Sara Khan".into(), 1, 1));
    assert_eq!(two.phone().read().personal.papers[0].number, "Z7654321");
    assert_eq!(two.desk().read().personal.papers[0].number, "X1234567");
}

#[test]
fn the_newest_change_wins_and_a_removed_one_goes_on_both() {
    let two = two(BOTH, BOTH);
    fill(two.desk());
    two.desk().write().keep_person(person("l", "Lina")).unwrap();
    two.sync().unwrap();
    {
        let mut phone = two.phone().write();
        phone.keep_person(Person { relation: "brother".into(), ..person("o", "Omar Khan") }).unwrap();
        phone.forget_person("l").unwrap();
        let id = phone.personal.papers[0].id.clone();
        phone.forget_paper(&id).unwrap();
    }
    two.desk().write().change_profile(|profile| profile.city = "Rome".into()).unwrap();
    two.sync().unwrap();
    assert_eq!(held(two.desk()), ("Sara Khan".into(), 1, 0));
    assert_eq!(two.desk().read().personal.people[0].relation, "brother");
    assert_eq!(two.phone().read().personal.profile.city, "Rome");
}

#[test]
fn the_same_person_and_document_saved_twice_become_one() {
    let two = two(BOTH, BOTH);
    fill(two.desk());
    fill(two.phone());
    two.phone().write().change_profile(|profile| profile.work = "Nurse".into()).unwrap();
    two.sync().unwrap();
    two.sync().unwrap();
    for side in [two.desk(), two.phone()] {
        assert_eq!(held(side), ("Sara Khan".into(), 1, 1));
        let state = side.read();
        assert_eq!(state.personal.profile, Profile { changed_at: state.personal.profile.changed_at, ..profile() });
        assert!(state.copy_of(&state.personal.papers[0].copies[0]).is_ok());
    }
}

fn profile() -> Profile {
    Profile { name: "Sara Khan".into(), work: "Nurse".into(), ..Profile::default() }
}

#[test]
fn turning_it_off_deletes_nothing_and_an_old_orryn_is_told_apart() {
    let mut two = two(BOTH, BOTH);
    fill(two.desk());
    two.sync().unwrap();
    let id = two.desk.account.id.clone();
    two.phone().write().change_cloud(&id, |account| account.own = Own::default());
    assert_eq!(held(two.phone()), ("Sara Khan".into(), 1, 1));
    two.desk.account.personal = false;
    let why = two.sync().unwrap_err();
    assert!(why.contains("newest Orryn"), "{why}");
}
