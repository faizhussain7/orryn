use crate::page;
use crate::thinking::Thinking;
use crate::tools::about_device;

const PAGES: &[&str] = &[
    "Make a countdown timer with start, pause and reset.",
    "Make a to-do list I can add to and tick off.",
    "Make a simple calculator.",
    "Make a stopwatch",
    "build me a kanban board",
    "Create a pricing card with a dark mode switch",
    "Make a quiz about space",
    "design a landing page for a bakery",
    "make a counter app",
    "Show me a chart of these numbers: 3, 5, 8",
    "Make a habit tracker",
    "build a flashcard app for spanish words",
    "make a tip calculator",
    "Make a to do list app",
    "visualize bubble sort",
];

const NOT_PAGES: &[&str] = &[
    "What is the capital of Australia?",
    "What do you remember about me?",
    "Open bbc.com/news and tell me the first three headlines.",
    "Open example.com, then open wikipedia.org in a new tab and tell me both page titles.",
    "Make a list of fruits",
    "Make me a sandwich recipe",
    "Write a python script that sorts a list",
    "How do I build a timer in rust?",
    "What is my battery level?",
    "Tell me a joke",
    "Summarise this file",
    "Why is the sky blue?",
    "Who made Zig?",
    "I have to do my homework",
];

const DEVICE: &[&str] = &[
    "What is my battery level?",
    "How much storage do I have left on my phone?",
    "What is on my calendar tomorrow?",
    "Open the calculator app",
    "Remind me to call mum at 5",
    "Find my notes.txt file",
    "Take a screenshot",
    "Send a screenshot to Sara on WhatsApp",
    "Pause the music",
    "Set my alarm for 7",
];

const NOT_DEVICE: &[&str] = &[
    "What is the capital of Australia?",
    "Why is the sky blue?",
    "Explain how photosynthesis works",
    "Write a poem about autumn",
];

#[test]
fn page_requests_are_told_apart_from_everything_else() {
    let mut wrong: Vec<String> = PAGES
        .iter()
        .filter(|prompt| !page::wanted(prompt))
        .map(|prompt| format!("should be a page request: {prompt}"))
        .collect();
    wrong.extend(
        NOT_PAGES
            .iter()
            .filter(|prompt| page::wanted(prompt))
            .map(|prompt| format!("should not be a page request: {prompt}")),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn device_questions_are_routed_to_the_device_tools() {
    let mut wrong: Vec<String> = DEVICE
        .iter()
        .filter(|prompt| !about_device(prompt))
        .map(|prompt| format!("should use device tools: {prompt}"))
        .collect();
    wrong.extend(
        NOT_DEVICE
            .iter()
            .filter(|prompt| about_device(prompt))
            .map(|prompt| format!("should not use device tools: {prompt}")),
    );
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn page_requests_never_think_without_a_limit() {
    for limit in [0usize, 500, 4000, 100_000] {
        for prompt in PAGES {
            let effort = Thinking::Auto.effort(prompt, true, false, limit);
            let used = effort.unwrap_or(0);
            assert!(used > 0 && used <= 1200, "{prompt} with limit {limit} gave {effort:?}");
        }
    }
}

#[test]
fn changes_to_a_shown_page_are_recognised_as_edits() {
    for prompt in [
        "Change the heading to Goodbye",
        "make the buttons bigger",
        "Add a reset button",
        "please remove the footer",
        "fix the colours",
        "make it darker",
    ] {
        assert!(page::edits(prompt), "{prompt}");
    }
    for prompt in ["What does this page do?", "Thanks", "Why is it blue?"] {
        assert!(!page::edits(prompt), "{prompt}");
    }
}
