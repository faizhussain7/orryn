use super::Run;
use crate::personal::{Copy, Document, Owner, Person, Sort, desk};

const NUMBER: &str = "X1234567";

fn call(name: &str, arguments: &str) -> String {
    format!("<tool_call>{{\"name\":\"{name}\",\"arguments\":{arguments}}}</tool_call>")
}

fn known(replies: &[&str]) -> (Run, String) {
    let run = Run::with(replies);
    let mut state = run.state.write();
    state.change_profile(|me| me.name = "Sara Khan".into()).unwrap();
    state.keep_person(Person { id: "o".into(), name: "Omar Khan".into(), relation: "brother".into(), ..Person::default() }).unwrap();
    let copies = vec![Copy::new("passport.jpg", vec![1; 20].into())];
    let mine = Document { sort: Sort::Passport, number: NUMBER.into(), copies: copies.clone(), ..Document::default() };
    let theirs = Document { owner: Some(Owner { id: "o".into(), name: "Omar Khan".into() }), number: "Y7654321".into(), ..mine.clone() };
    let id = state.keep_paper(mine).unwrap();
    state.keep_paper(theirs).unwrap();
    drop(state);
    (run, id)
}

#[test]
fn a_saved_document_opens_at_once_and_its_number_stays_out_of_the_prompt() {
    let open = call("saved_document", r#"{"which":"Passport"}"#);
    let (mut run, id) = known(&[&open, "Here is your passport."]);
    run.ask("Show my passport");
    assert_eq!(desk::wanted(), Some(id));
    let (first, second) = (run.model.script.seen(0), run.model.script.seen(1));
    assert!(first.tools.contains(&"saved_document".into()), "{:?}", first.tools);
    assert!(first.context.contains("Omar Khan (brother)"), "{}", first.context);
    assert!(second.results[0].contains("open on the user's screen"), "{:?}", second.results);
    for seen in [first, second] {
        let all = format!("{} {:?} {:?}", seen.context, seen.users, seen.results);
        assert!(!all.contains(NUMBER) && !all.contains("Y7654321"), "{all}");
    }
}

#[test]
fn a_question_about_a_document_gives_only_that_one() {
    let read = call("saved_document", r#"{"which":"Passport","read":true}"#);
    let (mut run, _) = known(&[&read, "It is X1234567."]);
    run.ask("What is my passport number?");
    let results = run.model.script.seen(1).results;
    assert!(results[0].contains(NUMBER) && !results[0].contains("Y7654321"), "{results:?}");
}

#[test]
fn a_photo_comes_into_the_chat_and_no_model_sees_it() {
    let show = call("saved_document", r#"{"which":"Photo (Omar Khan)"}"#);
    let (mut run, _) = known(&[&show, "Here it is.", "You are welcome."]);
    let photo: std::sync::Arc<[u8]> = vec![7; 30].into();
    let omar = run.state.read().personal.people[0].clone();
    run.state.write().keep_person(Person { photo: photo.clone(), ..omar }).unwrap();
    run.ask("Show a photo of my brother");
    let shown: Vec<_> = crate::photo::shown(&run.chat.messages.last().unwrap().blocks).cloned().collect();
    assert_eq!(shown.iter().map(|one| (one.title.as_str(), one.bytes.clone())).collect::<Vec<_>>(), [("Omar Khan", photo)]);
    assert!(run.model.script.seen(1).results[0].contains("You have not seen it"));
    run.ask("Thanks");
    for turn in 0..3 {
        assert_eq!(run.model.script.seen(turn).photos, 0, "turn {turn}");
    }
}

#[test]
fn turning_personalize_off_hides_all_of_it() {
    let (mut run, _) = known(&["Hello."]);
    run.state.write().settings.use_personal = false;
    run.ask("Hi");
    let seen = run.model.script.seen(0);
    assert!(!seen.tools.contains(&"saved_document".into()) && !seen.context.contains("Khan"), "{}", seen.context);
}

#[test]
fn a_wish_for_another_device_says_how_to_connect_it() {
    let want = call("not_connected", r#"{"what":"another_device"}"#);
    let mut run = Run::with(&[&want, "Your phone is not connected yet.", "Hello."]);
    run.ask("Find the invoice on my phone");
    let results = run.model.script.seen(1).results;
    assert!(results[0].contains("Settings, Your devices"), "{results:?}");
    run.state.write().settings.reminders = false;
    run.ask("Hi");
    assert!(!run.model.script.seen(2).tools.contains(&"not_connected".into()));
}
