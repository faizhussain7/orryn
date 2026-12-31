use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;

use super::Run;
use super::turns::{at_the_desk, call};
use crate::agent::{Answer, StepKind, StepStatus, said};
use crate::assistant::Desk;
use crate::chat::Chat;
use crate::screen::show;
use crate::voice::Voice;

const BATTERY: &str = "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"battery\"}}</tool_call>";

impl Run {
    pub(super) fn until(&mut self, what: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !what(self) {
            assert!(Instant::now() < deadline, "it never came to that");
            self.chat.sync(&self.state);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn begin(&mut self, prompt: &str, call: usize, pieces: usize) {
        self.model.script.hold(call, pieces);
        self.say(prompt);
        self.until(|run| run.model.script.waits());
        self.chat.sync(&self.state);
    }

    pub(super) fn say(&mut self, words: &str) {
        assert!(self.chat.send(words, &self.state, Arc::new(|| {})));
    }

    fn talk<R>(&mut self, voice: &mut Voice, act: impl FnOnce(&mut Desk) -> R) -> R {
        let wake: crate::agent::Wake = Arc::new(|| {});
        act(&mut Desk { voice, chat: &mut self.chat, state: &self.state, wake, out: Vec::new() })
    }
}

#[test]
fn words_during_a_task_change_the_task_and_nothing_done_is_lost() {
    let mut run = Run::with(&[BATTERY, "Your battery is at a level that is fine for the day.", "Battery and storage are both fine."]);
    run.begin("How is my battery?", 1, 1);
    run.say("Also tell me about the storage");
    assert_eq!(run.finish(), "Battery and storage are both fine.");
    assert_eq!(run.chat.messages.len(), 2, "it stays one reply");
    let next = run.model.script.seen(2);
    assert_eq!(next.results.len(), 1, "the battery is still known");
    assert!(next.last_user().contains("Also tell me about the storage"), "{}", next.last_user());
    let steps = &run.chat.messages[1].steps;
    assert_eq!(said(steps), ["Also tell me about the storage"]);
    assert!(steps.iter().all(|step| step.status != StepStatus::Running));
    assert!(steps.iter().any(|step| step.kind == StepKind::Tool));
}

#[test]
fn words_before_the_answer_begins_join_the_question() {
    let mut run = Run::with(&["A dog.", "A cat."]);
    run.begin("Name a pet", 0, 0);
    run.say("But not a dog");
    assert_eq!(run.finish(), "A cat.");
    assert_eq!(run.chat.messages.len(), 2);
    let asked = run.model.script.seen(1);
    assert!(asked.last_user().contains("Name a pet") && asked.last_user().contains("But not a dog"), "{}", asked.last_user());
}

#[test]
fn words_during_a_plain_answer_become_the_next_message() {
    let mut run = Run::with(&["Once upon a time there was a dog who lived by the sea.", "Once there was a cat."]);
    run.begin("Tell me a story", 0, 1);
    run.say("Make it about a cat");
    assert_eq!(run.finish(), "Once there was a cat.");
    let bodies: Vec<&str> = run.chat.messages.iter().map(|message| message.body.as_str()).collect();
    assert_eq!(bodies, ["Tell me a story", "Once upon a time there w", "Make it about a cat", "Once there was a cat."]);
    assert!(said(&run.chat.messages[1].steps).is_empty());
    assert_eq!(run.chat.followed(), Some((run.chat.messages[1].id, run.chat.messages[3].id)));
}

#[test]
fn a_step_waiting_for_a_yes_is_dropped_when_the_user_wants_something_else() {
    let open = call("use_app", json!({ "app": "WhatsApp", "task": "send Sara Khan: I am late" }));
    let send = call("control", json!({ "steps": ["type 3 'I am late'", "tap 4"] }));
    let (stage, mut run) = at_the_desk(&[&open, &send, "Nothing was sent."], 0);
    run.say("Open WhatsApp and send Sara Khan that I am late");
    run.until(|run| {
        let Some(ask) = run.chat.messages.last().and_then(|reply| reply.ask.as_ref()) else { return false };
        let sends = ask.text.contains("“Send”");
        if !sends {
            run.chat.answer(ask.id, Answer::Yes);
        }
        sends
    });
    run.say("Wait, do not send it");
    assert_eq!(run.finish(), "Nothing was sent.");
    assert!(!stage.took().iter().any(|did| did.contains("pressed: Send")));
    let last = run.model.script.calls() - 1;
    let seen = run.model.script.seen(last);
    assert!(seen.last_user().contains("do not send it"), "{}", seen.last_user());
    let result = seen.results.last().unwrap();
    assert!(result.contains("something new") && !result.contains("said no"), "{result}");
}

#[test]
fn a_page_is_written_to_its_end_and_the_words_come_next() {
    let page = "```html\n<!doctype html><html><head><title>Hi</title></head><body><p>Hi there, this is a page.</p></body></html>\n```";
    let mut run = Run::with(&[page, "It is a greeting."]);
    run.begin("Make a page that says hi", 0, 1);
    run.say("What is it for?");
    assert!(!run.model.script.waits() || run.chat.pending());
    run.model.script.go_on();
    assert_eq!(run.finish(), "It is a greeting.");
    assert!(run.chat.messages[1].body.contains("Hi there"));
    assert_eq!(run.chat.messages[2].body, "What is it for?");
}

#[test]
fn stop_still_stops_everything_even_after_new_words() {
    let mut run = Run::with(&[BATTERY, "Your battery is at a level that is fine for the day.", "This is never asked for."]);
    run.begin("How is my battery?", 1, 1);
    run.chat.stop();
    run.say("Hello");
    let reply = run.finish().to_string();
    assert_eq!(run.chat.messages.len(), 4, "a new message after a stop starts a new reply");
    assert_eq!(reply, "This is never asked for.");
}

#[test]
fn what_was_said_is_kept_for_a_retry_and_for_later_questions() {
    let mut run = Run::with(&["A dog.", "A cat.", "Another cat.", "Yes, a cat."]);
    run.begin("Name a pet", 0, 0);
    run.say("But not a dog");
    run.finish();
    assert!(run.chat.regenerate(&run.state, Arc::new(|| {})));
    assert_eq!(run.finish(), "Another cat.");
    assert!(run.model.script.seen(2).last_user().contains("But not a dog"));
    assert_eq!(said(&run.chat.messages[1].steps), ["But not a dog"]);
    run.ask("Was that a cat?");
    let users = run.model.script.seen(3).users;
    assert!(users.iter().any(|user| user.contains("Name a pet") && user.contains("But not a dog")), "{users:?}");
}

#[test]
fn a_photo_or_a_command_waits_until_the_work_is_done() {
    let mut run = Run::with(&["A dog that lives by the sea and likes to swim.", "A cat."]);
    run.begin("Name a pet", 0, 1);
    assert!(!run.chat.send("/web news", &run.state, Arc::new(|| {})));
    run.model.script.go_on();
    assert!(run.finish().contains("A dog"));
}

#[test]
fn typing_or_speaking_to_the_assistant_steers_and_stop_stops() {
    let mut run = Run::with(&[BATTERY, "Your battery is at a level that is fine for the day.", "Battery and storage are both fine."]);
    run.state.write().settings.speak_answers = false;
    let mut voice = Voice::default();
    run.begin("How is my battery?", 1, 1);
    let running = run.chat.messages[1].id;
    run.talk(&mut voice, |desk| desk.typed("Also tell me about the storage"));
    assert_eq!(voice.reply, Some(running), "the same reply goes on");
    assert_eq!(run.finish(), "Battery and storage are both fine.");
    assert_eq!(run.chat.messages.len(), 2);

    let mut run = Run::with(&[BATTERY, "Your battery is at a level that is fine for the day."]);
    run.begin("How is my battery?", 1, 1);
    run.talk(&mut voice, |desk| desk.typed("Stop"));
    assert!(!run.chat.pending(), "stop means stop");
    assert_eq!(run.chat.messages.len(), 2);
}

#[test]
fn the_bar_shows_the_new_words_and_the_task_goes_on_with_them() {
    let open = call("use_app", json!({ "app": "WhatsApp", "task": "write to Sara Khan" }));
    let write = call("control", json!({ "steps": ["type 3 'I am late'"] }));
    let (stage, mut run) = at_the_desk(&[&open, "Now I will write that you are late to her.", &write, "It is typed."], 6);
    run.state.write().settings.access = crate::access::Access::Run;
    run.model.script.hold(1, 1);
    run.say("Open WhatsApp");
    run.until(|run| run.model.script.waits());
    let (mut voice, mut other) = (Voice::default(), Chat::default());
    Desk { voice: &mut voice, chat: &mut other, state: &run.state, wake: Arc::new(|| {}), out: Vec::new() }
        .tell_work("Write to Sara that I am late");
    assert!(other.messages.is_empty(), "the words go to the work in the bar, not to another chat");
    assert_eq!(show::view().0.title, "“Write to Sara that I am late”");
    assert_eq!(run.finish(), "It is typed.");
    assert!(stage.took().contains(&"WhatsApp typed: I am late".to_string()));
}
