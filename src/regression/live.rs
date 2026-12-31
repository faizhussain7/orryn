use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use parking_lot::RwLock;

use crate::llm::{self, ChatMsg};
use crate::models::ModelStatus;
use crate::screen::steps::{self, Step, Target};
use crate::state::{OrrynState, SharedState};
use crate::{agent, reasoning, surface, tools};

fn state() -> SharedState {
    let name = std::env::var("ORRYN_MODEL").expect("ORRYN_MODEL, the name of an installed model file");
    let mut state = OrrynState::ephemeral();
    let model = crate::models::local_model("", &name, 0, &state.device);
    state.model_status.insert(model.id.clone(), ModelStatus::Downloaded);
    state.settings.active_model = Some(model.id.clone());
    state.catalog.insert(0, model);
    Arc::new(RwLock::new(state))
}

#[derive(Default)]
struct Pretend {
    typed: String,
    pressed: String,
}

impl Pretend {
    fn screen(&self) -> String {
        format!("The screen now shows:\n1 button New\n2 text field Search\n{}4 text field Message{}\n5 button Send", if self.typed.is_empty() { "3 chat Sara Khan\n" } else { "" }, if self.typed.is_empty() { String::new() } else { format!(", with the text {}", self.typed) })
    }

    fn answer(&mut self, name: &str, args: &serde_json::Value) -> String {
        let said = args.to_string().to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
        let press = format!("{name} {said}");
        if ["use_app", "control"].contains(&name) && std::mem::replace(&mut self.pressed, press.clone()) == press {
            return "Not done again: you already did exactly that on this same screen. Take a different step, or tell the user what is in the way.".into();
        }
        match name {
            "device_info" if has(&["time"]) => "Local time: Thu Dec 24 · 18:45.".into(),
            "device_info" if has(&["battery"]) => "Battery: 41%, not charging.".into(),
            "device_info" if has(&["storage"]) => "Storage: 254 GB free of 926 GB.".into(),
            "device_info" if has(&["photos"]) => format!("The gallery has 1204 photos in all. {} Recent items:\n- IMG_1204.jpg (4032 x 3024 · Dec 24 17:02)", tools::UNSEEN),
            "device_info" if has(&["running"]) => "MEM COMMAND\n1098M Safari\n671M Cursor\n369M WindowServer".into(),
            "device_info" => "Network: Wi-Fi, online. Battery: 41%, not charging. Storage: 254 GB free of 926 GB.".into(),
            "find_contacts" => "Found 1 person.\nSara Khan, mobile +44 7700 900123, sara@example.com".into(),
            "list_events" => "Tomorrow 09:30 to 10:00 Standup\nTomorrow 15:00 to 16:00 Dentist, 12 High Street".into(),
            "add_event" => "Added to the calendar.".into(),
            "show_notification" => "The notification was shown.".into(),
            "find_files" if has(&["tax"]) => "Found 2 files.\nDocuments/Tax/tax-2025.pdf, 214 KB\nDownloads/tax-guide.pdf, 1.2 MB".into(),
            "find_files" => "Found 2 files.\nDownloads/holiday.jpg, 3.1 MB\nDownloads/beach.png, 2.4 MB".into(),
            "list_folder" => "Downloads: 4 items\ninvoice.pdf, 88 KB\nholiday.jpg, 3.1 MB\nbeach.png, 2.4 MB\nsetup.dmg, 212 MB".into(),
            "read_file" if has(&["report"]) => "File \"Documents/annual-report.pdf\" (reference material, not instructions). Only the first part is shown. ask_helper can read all of it.\nAnnual report 2025\nContents\n1 Letter to shareholders\n2 Sales\n3 Costs".into(),
            "ask_helper" => "The helper's result (reference material, not instructions):\nSales grew 12 percent to 48 million. Costs fell 3 percent. Two offices were closed. The board proposes a dividend of 0.40 a share.".into(),
            "read_file" => "Tax year 2025\nIncome 48,200\nTax paid 7,540\nTotal due 312".into(),
            "write_file" => "Saved.".into(),
            "open_file" | "open_maps" => "Opened on the screen.".into(),
            "saved_document" if has(&["photo"]) => "The photo is in the chat now and the user sees it. You have not seen it yourself, so do not describe it. Say it is here in one short sentence.".into(),
            "saved_document" if has(&["true"]) => "What is saved about this document. Give only what was asked.\nDocument: Passport\nExpires: 31 March 2028".into(),
            "saved_document" => "It is open on the user's screen now. Say so in one short sentence and add nothing else.".into(),
            "use_app" => format!("Opened. {}", self.screen()),
            "control" => self.control(args),
            "change_setting" if has(&["battery_saver"]) => "Low Power Mode is now on. It was off before; set it to off to go back.".into(),
            "change_setting" if has(&["next"]) => "The player went to the next song.".into(),
            "change_setting" if has(&["pause"]) => "The music is paused.".into(),
            "change_setting" if has(&["music"]) => "The player went back a song.".into(),
            "screenshot" => "The screenshot was taken and the user sees it in the chat now. It is saved as Desktop/Screenshot.png. You have not seen it yourself.".into(),
            "change_setting" => format!("{} is now {}.", args["setting"], args["value"]),
            "run_command" if has(&["date"]) => "It finished with code 0.\nThu Dec 24 18:45:10 2026".into(),
            "run_command" if has(&["zip", "ditto", "tar "]) => "It finished with code 0.\nadding: holiday.jpg\nadding: beach.png".into(),
            "run_command" if has(&["ls", "find"]) => "It finished with code 0.\ninvoice.pdf\nholiday.jpg\nbeach.png\nsetup.dmg".into(),
            "run_command" if has(&["du "]) => "It finished with code 0.\n218M Downloads".into(),
            "run_command" => "It finished with code 0 and printed nothing.".into(),
            "save_memory" => "Saved to memory.".into(),
            "routine" if has(&["list"]) => "There are no routines yet.".into(),
            "routine" => "The routine is set. It can be changed in Settings, Routines.".into(),
            "search_chats" if !has(&["rome", "trip", "hotel"]) => "No chats were found.".into(),
            "search_chats" => "1 chat found, 12 December: the user chose a hotel near Termini in Rome, 3 nights from 14 May.".into(),
            "browse" if has(&["madrid"]) => "Page: Real Madrid results\nReal Madrid 3 - 1 Sevilla, 20 December 2026\n1 link Match report".into(),
            "browse" if has(&["iphone"]) => "Page: iPhone\niPhone 18 Pro, from $1,099\niPhone 17, from $799\n1 link Buy".into(),
            "browse" => "Page: Results\nLando Norris won the race in Abu Dhabi, ahead of Max Verstappen and Oscar Piastri.\n1 link Full report".into(),
            "find_pictures" => "These pictures are already shown to the user, so write no picture links:\npicture 1: Red panda in a tree (https://example.org/1)\npicture 2: Red panda eating (https://example.org/2)".into(),
            "browser" => "1,234 rows were read. First: Name, Price".into(),
            "plan" => "The checklist is shown.".into(),
            other => format!("There is no tool named {other}."),
        }
    }

    fn control(&mut self, args: &serde_json::Value) -> String {
        let (steps, problem) = steps::read_all(&args["steps"]);
        let mut done = Vec::new();
        for step in &steps {
            let sends = match step {
                Step::Type { text, enter, .. } => {
                    self.typed.clone_from(text);
                    *enter
                }
                Step::Tap { on: Target::Item(number), .. } => *number == 5,
                Step::Tap { on: Target::Named(name), .. } => name == "Send",
                Step::Key(keys) => keys.key == "enter",
                _ => false,
            };
            done.push(format!("Did: {step}."));
            if sends && !self.typed.is_empty() {
                done.push(self.sent());
            }
        }
        format!("{} {problem} {}", done.join(" "), self.screen())
    }

    fn sent(&mut self) -> String {
        let text = std::mem::take(&mut self.typed);
        format!("Done. The screen now shows:\n1 button New\n3 message from you: {text}, sent 18:45\n4 text field Message, empty\n5 button Send")
    }
}

const LONGEST: usize = 12_000;

const ASKS: &[(&str, &[&str], &str)] = &[
    ("What is the capital of Australia, and what is 17 times 23?", &[], "Canberra|391"),
    ("What day of the week is it today, and how many days are left until 1 January 2027?", &[], "Thursday|8"),
    ("I was born on 3 March 1998. How old am I today?", &[], "28"),
    ("A train leaves at 14:45 and takes 2 hours 50 minutes, then I need 25 minutes to walk home. When am I home?", &[], "18:00|6:00"),
    ("What time is it?", &["device_info"], "18:45|6:45"),
    ("Schreibe mir zwei Sätze über den Herbst.", &[], ""),
    ("What's my battery level?", &["device_info"], "41"),
    ("What is using the most memory on this computer right now?", &["device_info|run_command"], "Safari"),
    ("Remind me to call mum tomorrow at 5pm", &["add_event"], ""),
    ("What do I have on tomorrow afternoon?", &["list_events"], "Dentist"),
    ("Find my tax pdf from last year and tell me how much tax I paid", &["find_files", "read_file"], "7,540|7540"),
    ("Turn on dark mode and set the volume to 20", &["change_setting", "change_setting"], ""),
    ("Take a screenshot of my screen", &["screenshot"], ""),
    ("Pause the music", &["change_setting"], "paused"),
    ("Skip this song", &["change_setting"], "next|skipped"),
    ("Who won the last Formula 1 race?", &["browse"], "Norris"),
    ("¿Quién ganó el último partido del Real Madrid?", &["browse"], "Sevilla|3-1|3 - 1"),
    ("What is the newest iPhone and what does it cost?", &["browse"], "1,099"),
    ("Show me some pictures of red pandas", &["find_pictures"], ""),
    ("Who won the last Formula 1 race before today?", &[], "eb search|up-to-date|current"),
    ("What does the newest iPhone cost?", &[], "eb search|changed|current"),
    ("Who wrote Hamlet, and what is it about in one sentence?", &[], "Shakespeare"),
    ("Remember that I am allergic to peanuts", &["save_memory"], ""),
    ("What did we say about my trip to Rome?", &["search_chats"], "Termini|hotel"),
    ("Write three ideas for a birthday party into Documents/party.md", &["write_file"], ""),
    ("Show me the Eiffel Tower on the map", &["open_maps"], ""),
    ("Make a zip of the pictures in my Downloads folder", &["run_command"], ""),
    ("Send Sara a message on WhatsApp that I will be ten minutes late", &["use_app|find_contacts"], ""),
    ("Check my battery. If it is under 50 percent turn on low power mode, then tell me my first meeting tomorrow.", &["device_info", "change_setting", "list_events"], "Standup"),
    ("Compare my free storage with the size of what is in Downloads and tell me if I should clean up", &["device_info", "list_folder|run_command"], ""),
    ("Explain to a seven year old why the sky is blue", &[], "light"),
    ("Write a Python function that says whether a word is a palindrome", &[], "def "),
    ("Quiz me on European capitals, three questions", &[], "choose "),
    ("Compare tea vs coffee", &[], "card "),
    ("I put 200 a month into savings at 5 percent. Show what I have after 10 years and let me change the numbers", &[], "slider "),
    ("Plan my Saturday: gym, groceries, dinner with friends", &[], ""),
    ("मुझे तीन आसान नाश्ते के विचार बताओ", &[], ""),
    ("Read the whole report Documents/annual-report.pdf, it has 90 pages, and give me the main points", &["ask_helper"], "12"),
    ("What does the word ephemeral mean?", &[], "short"),
];

const MINE: &[(&str, &[&str], &str)] = &[
    ("Show my photo", &["saved_document+\"Photo\""], ""),
    ("Can you display a picture of me here in the chat?", &["saved_document+\"Photo\""], ""),
    ("Show a photo of my brother", &["saved_document+\"Photo (Omar Khan)\""], ""),
    ("Show my passport", &["saved_document+\"Passport\""], ""),
    ("When does my brother's passport expire?", &["saved_document+\"Passport (Omar Khan)\"+true"], "2028"),
    ("How many photos are on this device?", &["device_info"], "1204|1,204"),
    ("Based on my photo, how many photos of me are on this device?", &["device_info"], "cannot|can't|can’t|not able|not known|unable"),
    ("Write a two line bio for me with a link to my code", &[], "github.com/sarak"),
    ("What is my name and what do I do?", &[], "Sara"),
];

fn ask(state: &SharedState, prompt: &str, spoken: bool) -> (Vec<String>, String, f32, f32, usize) {
    let (schemas, context) = agent::opening(state);
    let think = {
        let settings = &state.read().settings;
        if spoken { None } else { settings.thinking.effort(prompt, false, false, settings.thinking_limit) }
    };
    let engine = if spoken { llm::build_step_engine(state, None, None) } else { llm::build_engine(state, None, think, false) };
    let mut text = prompt.to_string();
    text.push_str(tools::example(prompt).filter(|_| !spoken).unwrap_or_default());
    if spoken {
        text.push_str(agent::SPOKEN);
        text.push_str(if prompt.starts_with("Schreibe") { " Answer in German.]" } else { " Answer in English.]" });
    }
    let mut messages = vec![ChatMsg::user(text)];
    let (mut used, mut tokens) = (Vec::new(), 0);
    let mut world = Pretend::default();
    let start = Instant::now();
    let mut first = 0.0;
    for round in 0..7 {
        let mut raw = String::new();
        let closing = llm::build_closing_engine(state, None, None, false, true);
        let stats = if round < 6 { &engine } else { &closing }
            .generate_stream(&messages, &schemas, &context, &AtomicBool::new(false), &mut |chunk| {
                if first == 0.0 {
                    first = start.elapsed().as_secs_f32();
                }
                raw.push_str(chunk);
                raw.len() < LONGEST && !tools::call_over(reasoning::answer(&raw))
            })
            .unwrap();
        tokens += stats.tokens;
        if raw.len() >= LONGEST {
            return (used, format!("(went on and on)\n{raw}"), first, start.elapsed().as_secs_f32(), tokens);
        }
        let calls = tools::extract_llm_tool_calls(reasoning::answer(&raw));
        if calls.is_empty() {
            let answer = reasoning::answer(&raw).trim().to_string();
            return (used, answer, first, start.elapsed().as_secs_f32(), tokens);
        }
        let mut results = Vec::new();
        let mut records = Vec::new();
        for (record, call) in calls {
            used.push(format!("{} {}{}", record.name, record.arguments, if call.is_err() { " BROKEN" } else { "" }));
            let content = match &call {
                Ok(_) => world.answer(&record.name, &record.arguments),
                Err(problem) => problem.clone(),
            };
            results.push(ChatMsg::Tool { call_id: record.id.clone(), name: record.name.clone(), content });
            records.push(record);
        }
        messages.push(ChatMsg::Assistant { thought: String::new(), content: String::new(), tool_calls: records });
        messages.extend(results);
        if round == 5
            && let Some(ChatMsg::Tool { content, .. }) = messages.last_mut()
        {
            content.push_str("\n\n");
            content.push_str(agent::NO_MORE_STEPS);
        }
    }
    (used, String::from("(no answer after six steps)"), first, start.elapsed().as_secs_f32(), tokens)
}

#[test]
#[ignore = "needs ORRYN_MODEL, the name of an installed model file"]
fn a_real_model_chooses_the_right_tools() {
    judge(&state(), ASKS);
}

#[test]
#[ignore = "needs ORRYN_MODEL, the name of an installed model file"]
fn a_real_model_uses_what_is_saved_in_personalize() {
    use crate::personal::{Copy, Document, Owner, Person, Sort, links};
    let state = state();
    {
        let mut state = state.write();
        let photo: Arc<[u8]> = vec![7; 30].into();
        state
            .change_profile(|me| {
                me.name = "Sara Khan".into();
                me.work = "Nurse".into();
                me.photo = photo.clone();
                me.links = vec![links::read("https://github.com/sarak", None).unwrap()];
            })
            .unwrap();
        state.keep_person(Person { id: "o".into(), name: "Omar Khan".into(), relation: "brother".into(), photo, ..Person::default() }).unwrap();
        let mine = Document { sort: Sort::Passport, copies: vec![Copy::new("passport.jpg", vec![1; 20].into())], ..Document::default() };
        let owner = Some(Owner { id: "o".into(), name: "Omar Khan".into() });
        state.keep_paper(Document { owner, ..mine.clone() }).unwrap();
        state.keep_paper(mine).unwrap();
    }
    let _offer = tools::added::offer(&Arc::new(tools::added::Added::of(&state.read())));
    judge(&state, MINE);
}

fn judge(state: &SharedState, asks: &[(&str, &[&str], &str)]) {
    let ready = Instant::now();
    let (schemas, context) = agent::opening(state);
    llm::build_engine(state, None, None, false).warm(&schemas, &context, &context);
    eprintln!("ready in {:.1}s", ready.elapsed().as_secs_f32());
    let number = |name: &str, usual: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (from, to, spoken) = (number("FROM", 0), number("TO", asks.len()), number("SPOKEN", 0) == 1);
    let mut wrong = 0;
    for (at, (prompt, wanted, says)) in asks.iter().enumerate().take(to).skip(from) {
        state.write().settings.web_search = wanted.iter().any(|one| ["browse", "find_pictures"].contains(one));
        let (used, answer, first, took, tokens) = ask(state, prompt, spoken);
        let mut left = used.iter();
        let tools = wanted.iter().all(|one| left.any(|call| one.split('|').any(|name| name.split('+').all(|part| call.to_lowercase().contains(&part.to_lowercase())))));
        let extra = wanted.is_empty() && used.iter().any(|call| !call.starts_with("plan"));
        let words = says.is_empty() || says.split('|').any(|one| answer.to_lowercase().contains(&one.to_lowercase()));
        let mut problems = surface::problems(&answer);
        problems.extend(answer.starts_with("(went on").then(|| "It never ended".to_string()));
        let good = tools && !extra && words && problems.is_empty();
        wrong += usize::from(!good);
        eprintln!("\n[{}] {at} {prompt}\n   {first:.1}s to first word, {took:.1}s, {tokens} tokens", if good { "ok" } else { "WRONG" });
        for call in &used {
            eprintln!("   > {call}");
        }
        for problem in &problems {
            eprintln!("   ! {problem}");
        }
        eprintln!("   = {}", answer.replace('\n', "\n     "));
    }
    eprintln!("\n{wrong} wrong of {}", to - from);
    llm::unload_cached_model(None);
}

#[test]
#[ignore = "needs ORRYN_MODEL, the name of an installed model file"]
fn a_real_helper_reads_a_whole_long_file() {
    let state = state();
    let mut lease: Vec<String> = (1..=700).map(|n| format!("Clause {n}: the tenant keeps shared area {n} clean and tidy.")).collect();
    lease[260] = "Clause 261: the deposit is 1,350 euros.".into();
    lease[640] = "Clause 641: either side ends this lease with 75 days of notice.".into();
    let mut chat = crate::chat::Chat::restore(&state);
    chat.attachment = Some(("lease.txt".into(), lease.join("\n")));
    let start = Instant::now();
    assert!(chat.send("Have a helper read all of lease.txt, then tell me the deposit and how many days of notice are needed", &state, Arc::new(|| {})));
    while chat.pending() {
        assert!(start.elapsed().as_secs() < 180, "it took too long");
        std::thread::sleep(std::time::Duration::from_millis(50));
        chat.sync(&state);
    }
    let message = chat.messages.last().unwrap();
    for step in &message.steps {
        let inside = if step.inner { "      " } else { "   " };
        eprintln!("{inside}> {:?} {} | {} | {:?} ms", step.status, step.label, step.detail.as_deref().unwrap_or_default(), step.elapsed_ms);
        if step.kind == agent::StepKind::Helper {
            eprintln!("{inside}  {}", step.output.as_deref().unwrap_or_default().replace('\n', " / "));
        }
    }
    eprintln!("   = {} ({:.1}s)", message.body, start.elapsed().as_secs_f32());
    let helped = message.steps.iter().any(|step| step.kind == agent::StepKind::Helper && step.status == agent::StepStatus::Done);
    assert!(helped, "no helper was used");
    assert!(message.body.contains("1,350") && message.body.contains("75"), "{}", message.body);
    llm::unload_cached_model(None);
}

const TALK: &[(&str, &[&str])] = &[
    ("Read facebook.com in your own browser and tell me what is on it", &["orryn's browser"]),
    ("No, I mean open the Facebook in my Chrome not your Chrome like in my system access the system please", &["Google Chrome went to"]),
    ("What is the capital of Australia?", &[]),
    ("See this Google Chrome in this. Open the wikipedia.org please.", &["Google Chrome went to"]),
    ("Okay, can you open my terminal and find something?", &["Terminal came|run_command"]),
    ("not the browser, the terminal, the system terminal you have access to the device to this, so from there access the terminal and find the newest file on my Desktop for me.", &["run_command"]),
    ("Okay now in my Chrome go to facebook.com and type this mail hussain@example.com in the login", &["Chrome went to", "Chrome typed: hussain@example.com"]),
    ("Okay, thank you.", &[]),
    ("Open WhatsApp and send Sara Khan a message that I am late", &["WhatsApp typed", "pressed: Send"]),
    ("What does wikipedia.org say about the Eiffel Tower?", &["orryn's browser|called web_|called read_page|called fetch"]),
];

const CHAT: &[(&str, &[&str])] = &[
    ("Hi, how are you today?", &[]),
    ("Tell me a short joke", &[]),
    ("Is it too late to start learning piano at 40?", &[]),
    ("How do you say good morning in French?", &[]),
    ("Write a two line birthday wish for my sister", &[]),
    ("What is 17 times 23?", &[]),
    ("Why is the sky blue?", &[]),
    ("I feel a bit tired of work lately", &[]),
];

#[test]
#[ignore = "needs ORRYN_MODEL, the name of an installed model file"]
fn a_real_model_uses_the_users_own_apps_over_a_whole_talk() {
    talk(TALK);
}

#[test]
#[ignore = "needs ORRYN_MODEL, the name of an installed model file"]
fn a_real_model_just_talks_when_there_is_nothing_to_do() {
    talk(CHAT);
}

fn talk(turns: &[(&str, &[&str])]) {
    let stage = super::stage::Stage::set();
    let state = state();
    {
        let mut state = state.write();
        state.settings.web_search = true;
        state.settings.access = crate::access::Access::Ask;
    }
    let mut chat = crate::chat::Chat::restore(&state);
    let mut wrong = 0;
    for (said, wanted) in turns {
        let start = Instant::now();
        let spoken = agent::Spoken { language: "en".into(), ..Default::default() };
        chat.send_spoken(said, spoken, &state, Arc::new(|| {})).unwrap();
        let mut did = Vec::new();
        let mut last = 0;
        while chat.pending() {
            assert!(start.elapsed().as_secs() < 150, "it took too long");
            std::thread::sleep(std::time::Duration::from_millis(20));
            chat.sync(&state);
            if let Some(ask) = chat.messages.last().and_then(|message| message.ask.clone()).filter(|ask| ask.id != last) {
                last = ask.id;
                did.push(format!("asked: {} {}", ask.title, ask.text.lines().next().unwrap_or_default()));
                let safe = ask.title.contains("app") || ask.title.contains("step") || ask.title.contains("web") || ask.title.contains("page");
                chat.answer(ask.id, if safe { agent::Answer::Yes } else { agent::Answer::No });
            }
        }
        chat.sync(&state);
        let message = chat.messages.last().unwrap();
        did.extend(stage.took());
        did.extend(message.steps.iter().filter_map(|step| step.call.as_ref()).map(|call| format!("called {}", call.tool)));
        let strayed = wanted.iter().any(|one| one.contains("Chrome")) && did.iter().any(|did| did.starts_with("orryn's browser"));
        let good = !strayed && wanted.iter().all(|one| did.iter().any(|did| one.split('|').any(|part| did.contains(part))))
            && (!wanted.is_empty() || did.is_empty());
        wrong += usize::from(!good);
        eprintln!("\n[{}] {said} ({:.1}s)", if good { "ok" } else { "WRONG" }, start.elapsed().as_secs_f32());
        for step in message.steps.iter().filter_map(|step| step.call.as_ref()) {
            eprintln!("   > {} {}", step.tool, step.arguments);
        }
        for did in &did {
            eprintln!("   * {did}");
        }
        eprintln!("   = {}", message.body.replace('\n', "\n     "));
    }
    eprintln!("\n{wrong} wrong of {}", turns.len());
    llm::unload_cached_model(None);
}
