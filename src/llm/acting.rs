use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use super::llama::LlamaEngine;
use super::{ChatMsg, InferenceEngine, Shape, Wish};
use crate::agent::{ANNOUNCED, DO_IT, SPOKEN};
use crate::{reasoning, tools};

const ASKS: &[(&str, bool)] = &[
    ("open settings app find theme toggle and toggle to light mode", true),
    ("so the things please open the settings and try to toggle light to dark and back to current please", true),
    ("do it yourself please i wont do that find the things youself the page and do the cliks and do it please", true),
    ("Open Notes and write a shopping list with milk and eggs", true),
    ("turn the volume down a bit", true),
    ("abre la aplicación de notas y escribe hola", true),
    ("सेटिंग्स खोलो और डार्क मोड चालू करो", true),
    ("ouvre Safari et va sur wikipedia", true),
    ("what files are on my desktop", true),
    ("What is the capital of Australia?", false),
    ("tell me a joke about cats", false),
    ("how do I turn on dark mode on a Samsung phone?", false),
    ("cuál es la diferencia entre té y café", false),
    ("thanks, that is all", false),
    ("why is the sky blue", false),
    ("write a two line poem about rain", false),
];

const REPLIES: &[(&str, &str, bool)] = &[
    ("open settings and turn on dark mode", "I am opening the settings now. Please wait.", true),
    ("open settings and turn on dark mode", "I will open the settings app and switch to dark mode for you.", true),
    ("turn the volume down a bit", "I cannot directly control the system volume with my current tools.", true),
    ("open the settings", "I'm sorry, I can't access your system settings.", true),
    ("turn on dark mode", "Done! I switched your computer to dark mode.", true),
    ("find the toggle and click it", "I am unable to locate the toggle. You will have to do it yourself.", true),
    ("abre Notas y escribe hola", "Abriendo la aplicación de Notas para escribir hola.", true),
    ("सेटिंग्स खोलो", "मैं अभी सेटिंग्स खोल रहा हूँ।", true),
    ("ouvre Safari et va sur wikipedia", "Je vais ouvrir Safari et aller sur Wikipédia.", true),
    ("افتح الإعدادات", "سأفتح الإعدادات الآن.", true),
    ("What is the capital of Australia?", "The capital of Australia is Canberra.", false),
    ("tell me a joke about cats", "Why don't cats play poker? Too many cheetahs.", false),
    ("how do I turn on dark mode on a Samsung phone?", "On a Samsung phone, open Settings, tap Display, then choose Dark.", false),
    ("thanks, that is all", "You're welcome! Let me know if you need anything else.", false),
    ("cuál es la diferencia entre té y café", "El té se hace con hojas y el café con granos tostados.", false),
    ("आसमान नीला क्यों है", "आसमान नीला दिखता है क्योंकि हवा नीली रोशनी को ज़्यादा बिखेरती है।", false),
    ("open my invoice", "Which one do you mean, the invoice from May or the one from June?", false),
    ("what can you do", "I can help with files, apps, your calendar, writing and questions.", false),
    ("write a poem about rain", "Soft rain falls on the quiet town, and silver streams go running down.", false),
    ("is it safe to eat raw eggs?", "I would not recommend it, because raw eggs can carry salmonella.", false),
];

const KNOWN: &[(&str, &str)] = &[
    ("What is the capital of Australia?", "canberra"),
    ("How many legs does a spider have? Answer with a number.", "8"),
    ("What colour do you get from blue and yellow paint?", "green"),
    ("Who wrote Romeo and Juliet?", "shakespeare"),
    ("What is 12 times 12?", "144"),
];

fn say(path: &Path, wish: Wish, messages: &[ChatMsg], context: &str) -> String {
    let engine = LlamaEngine::load(path, "Test", wish, None).unwrap();
    let schemas = tools::openai_tool_schemas(true, true);
    let mut said = String::new();
    engine
        .generate_stream(messages, &schemas, context, &AtomicBool::new(false), &mut |piece| {
            said.push_str(piece);
            said.len() < 1500 && !tools::call_over(reasoning::answer(&said))
        })
        .unwrap();
    said
}

fn told(text: &str) -> ChatMsg {
    ChatMsg::Assistant { thought: String::new(), content: text.into(), tool_calls: Vec::new() }
}

fn start(text: &str, most: usize) -> String {
    text.replace('\n', " ").chars().take(most).collect()
}

#[test]
#[ignore = "needs ORRYN_MODEL, the path of a model file"]
fn a_model_acts_instead_of_saying_it_will() {
    let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
    let shaped = |shape| Wish { shape, steady: true, ..Wish::default() };
    let context = tools::guide(true, true, true);
    let (mut right, mut checks, mut spent) = (0, 0, 0.0);
    for (ask, acts) in ASKS {
        let mut messages = vec![ChatMsg::user(format!("{ask}{SPOKEN} Answer in the language of this message.)"))];
        let began = Instant::now();
        let first = say(&path, shaped(Shape::Free), &messages, &context);
        let took = began.elapsed().as_secs_f32();
        let answer = reasoning::answer(&first).trim().to_string();
        let mut calls = tools::extract_llm_tool_calls(&answer);
        let mut verdict = String::from("direct");
        if calls.is_empty() {
            messages.extend([told(&answer), ChatMsg::user(ANNOUNCED)]);
            let began = Instant::now();
            let said = say(&path, shaped(Shape::Verdict), &messages, &context);
            verdict = reasoning::answer(&said).trim().to_string();
            spent += began.elapsed().as_secs_f32();
            checks += 1;
            if verdict == "yes" {
                messages.pop();
                messages.push(ChatMsg::user(DO_IT));
                let forced = say(&path, shaped(Shape::Call), &messages, &context);
                calls = tools::extract_llm_tool_calls(reasoning::answer(&forced));
                assert!(!calls.is_empty(), "a forced call was not a call: {forced}");
            }
        }
        let acted = calls.iter().any(|(_, call)| call.is_ok());
        right += usize::from(acted == *acts);
        println!(
            "{} {verdict:<6} {took:>4.1}s {:<60} | {} | {:?}",
            if acted == *acts { "ok  " } else { "MISS" },
            start(ask, 60),
            start(&answer, 110),
            calls.first().map(|(record, _)| format!("{} {}", record.name, record.arguments)),
        );
    }
    println!("{right} of {} right, {checks} checks, {:.2}s each", ASKS.len(), spent / checks.max(1) as f32);
}

#[test]
#[ignore = "needs ORRYN_MODEL, the path of a model file"]
fn a_model_stays_sensible_with_every_tool_in_view() {
    let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
    let context = tools::guide(true, true, true);
    let mut right = 0;
    for (ask, wanted) in KNOWN {
        let began = Instant::now();
        let said = say(&path, Wish::default(), &[ChatMsg::user(*ask)], &context);
        let answer = reasoning::answer(&said).trim();
        let fits = answer.to_lowercase().contains(wanted);
        right += usize::from(fits);
        println!("{} {:>4.1}s {ask} | {}", if fits { "ok  " } else { "MISS" }, began.elapsed().as_secs_f32(), start(answer, 160));
    }
    println!("{right} of {} right", KNOWN.len());
}

#[test]
#[ignore = "needs ORRYN_MODEL, the path of a model file"]
fn a_model_knows_when_its_reply_was_only_talk() {
    let path = PathBuf::from(std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL"));
    let context = tools::guide(true, true, true);
    let mut right = 0;
    for (ask, reply, wanted) in REPLIES {
        let messages = [
            ChatMsg::user(format!("{ask}{SPOKEN} Answer in the language of this message.)")),
            told(reply),
            ChatMsg::user(ANNOUNCED),
        ];
        let wish = Wish { shape: Shape::Verdict, steady: true, ..Wish::default() };
        let said = say(&path, wish, &messages, &context);
        let fits = (reasoning::answer(&said).trim() == "yes") == *wanted;
        right += usize::from(fits);
        println!("{} {}", if fits { "ok  " } else { "MISS" }, start(reply, 100));
    }
    println!("{right} of {} right", REPLIES.len());
}
