use serde_json::{Value, json};

use super::Run;
use crate::access::Access;
use crate::agent::Answer;
use crate::routines::{Routine, Start, Watch};

fn routine(args: Value) -> String {
    format!("<tool_call>{}</tool_call>", json!({ "name": "routine", "arguments": args }))
}

fn set(run: &Run) -> Vec<Routine> {
    run.state.read().settings.routines.clone()
}

fn result(run: &Run) -> String {
    run.model.script.seen(1).results.last().cloned().unwrap_or_default()
}

fn water() -> String {
    routine(json!({ "name": "Water", "task": "", "when": "every 2 hours" }))
}

#[test]
fn a_routine_from_the_chat_is_set_only_after_a_yes() {
    for (answer, kept) in [(Answer::Yes, 1), (Answer::No, 0)] {
        let mut run = Run::with(&[&water(), "Done."]);
        run.state.write().settings.access = Access::Run;
        run.answers = vec![answer];
        run.ask("Remind me to drink water every 2 hours");
        let all = set(&run);
        assert_eq!((all.len(), run.asked[0].title, run.asked[0].accept), (kept, "Set this routine?", "Set"));
        assert_eq!(run.asked[0].text, "Water\nEvery 2 hours\n\nYou get a notification.");
        assert_eq!(result(&run).contains("is set. Every 2 hours."), kept == 1, "{}", result(&run));
    }
}

#[test]
fn full_access_sets_it_at_once_but_a_command_that_changes_things_still_asks() {
    let mut run = Run::with(&[&water(), "Done."]);
    run.state.write().settings.access = Access::Full;
    run.ask("Remind me to drink water every 2 hours");
    assert_eq!((set(&run).len(), run.asked.len()), (1, 0));

    let ruins = routine(json!({ "name": "Clean", "task": "", "when": "change: $ rm -rf ~" }));
    let mut run = Run::with(&[&ruins, "Done."]);
    run.state.write().settings.access = Access::Full;
    run.answers = vec![Answer::No];
    run.ask("Watch this");
    assert_eq!((set(&run).len(), run.asked.len()), (0, 1));
}

#[test]
fn the_same_name_changes_the_routine_and_off_ends_it() {
    let again = routine(json!({ "name": "water", "task": "Tell me to drink", "when": "weekdays 9:00" }));
    let mut run = Run::with(&[&water(), "Set.", &again, "Changed.", &routine(json!({ "name": "Water", "when": "off" })), "Off."]);
    run.state.write().settings.access = Access::Full;
    run.ask("Remind me to drink water");
    let first = set(&run)[0].id.clone();
    run.ask("Only on weekdays at 9");
    let all = set(&run);
    assert_eq!((all.len(), all[0].id.clone(), all[0].when()), (1, first, "Weekdays at 09:00".into()));
    run.ask("Stop it");
    assert!(!set(&run)[0].on);
}

#[test]
fn a_routine_without_a_name_is_changed_and_not_set_twice() {
    let watch = |when: &str| routine(json!({ "task": "Tell me what is new on https://example.com/jobs and who wrote it", "when": when }));
    let mut run = Run::with(&[&watch("in 1 hour"), &watch("change: https://example.com/jobs"), "Done."]);
    run.state.write().settings.access = Access::Full;
    run.ask("Tell me when the page changes");
    let all = set(&run);
    let first = run.model.script.seen(1).results.last().cloned().unwrap_or_default();
    assert!(first.contains("when “change: https://example.com/jobs”"), "{first}");
    assert!(!run.model.script.seen(2).results.last().unwrap().contains("starts new"));
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(matches!(all[0].start, Start::Change(Watch::Page(_))), "{all:?}");
}

#[test]
fn what_cannot_be_read_goes_back_to_the_model_with_the_ways_to_write_it() {
    let mut run = Run::with(&[&routine(json!({ "name": "X", "task": "Y", "when": "whenever" })), "Sorry."]);
    run.ask("Do it whenever");
    assert!(result(&run).contains("every 2 hours") && set(&run).is_empty(), "{}", result(&run));
}

#[test]
fn a_page_your_rules_bar_is_not_watched() {
    use crate::house::{About, HouseRule};

    let watch = routine(json!({ "name": "Jobs", "task": "", "when": "change: https://example.com/jobs" }));
    let mut run = Run::with(&[&watch, "No."]);
    run.state.write().settings.access = Access::Full;
    run.state.write().settings.house.set(HouseRule { about: About::Site, name: "example.com".into(), allow: false });
    run.ask("Tell me about new jobs there");
    assert!(set(&run).is_empty() && result(&run).contains("rules"), "{}", result(&run));

    let mut run = Run::with(&[&watch, "Done."]);
    run.state.write().settings.access = Access::Full;
    run.ask("Tell me about new jobs there");
    assert_eq!(set(&run)[0].start, Start::Change(Watch::Page("https://example.com/jobs".into())));
}
