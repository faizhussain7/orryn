use super::Run;

const MAIL: &str = "Inbox\nSara: lunch at one?\nBank: your statement is ready\nTeam: notes from Monday";

fn told(run: &Run, at: usize) -> Vec<String> {
    run.model.script.seen(at).users
}

#[test]
fn every_question_about_a_screen_still_has_what_was_on_it() {
    let mut run = Run::with(&["Sara asks about lunch.", "At one.", "Your statement is ready."]);
    for (at, question) in ["What is on this screen?", "When?", "और बैंक ने क्या लिखा है?"].into_iter().enumerate() {
        run.chat.look("Mail".into(), MAIL.into());
        run.ask(question);
        let users = told(&run, at);
        assert!(users[0].contains("Sara: lunch at one?"), "{users:?}");
        assert!(users.last().unwrap().contains(question), "{users:?}");
        assert_eq!(users.iter().filter(|user| user.contains("Sara: lunch")).count(), 1, "sent twice: {users:?}");
    }
}

#[test]
fn a_changed_screen_is_read_again_and_a_ticking_clock_is_not() {
    let list: Vec<String> = (0..40).map(|row| format!("Row {row}")).collect();
    let page = |clock: &str| format!("{clock}\n{}", list.join("\n"));
    let mut run = Run::with(&["One.", "Two.", "Three."]);
    run.chat.look("Bank".into(), page("10:41"));
    run.ask("What is this?");
    run.chat.look("Bank".into(), page("10:42"));
    run.ask("And now?");
    assert_eq!(told(&run, 1).iter().filter(|user| user.contains("Row 7")).count(), 1);
    run.chat.look("Mail".into(), MAIL.into());
    run.ask("What about this one?");
    assert!(told(&run, 2).last().unwrap().contains("in Mail"));
}

#[test]
fn a_screen_is_forgotten_when_the_person_stops_sharing_it() {
    let mut run = Run::with(&["Lunch.", "I cannot see it."]);
    run.chat.look("Mail".into(), MAIL.into());
    run.ask("What is on this screen?");
    run.chat.look_away();
    run.ask("What did Sara say?");
    assert!(told(&run, 1).iter().all(|user| !user.contains("lunch at one")));
}

#[test]
fn what_was_on_a_screen_is_never_saved() {
    let mut run = Run::with(&["Lunch."]);
    run.chat.look("Mail".into(), MAIL.into());
    run.ask("What is on this screen?");
    let saved = serde_json::to_string(&run.state.read().sessions).unwrap();
    assert!(saved.contains("What is on this screen?"));
    assert!(!saved.contains("lunch at one"));
}
