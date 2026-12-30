mod loan;
mod own;
mod share;

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use uuid::Uuid;

use super::guest::Borrowed;
use super::meet::{Partner, Stage, Table};
use super::wire::{Door, Key, Line, Trouble, random, tag};
use super::{Device, NOW, coded, find, host, key, near, parked, standby, tidy};
use crate::agent::{Answer, StepKind, StepStatus};
use crate::cloud::{Account, Model, Service, model_id};
use crate::llm::{ChatMsg, InferenceEngine, Wish, scripted};
use crate::models::{ModelInfo, ModelStatus};
use crate::regression::Run;
use crate::state::OrrynState;

const KEY: Key = [7; 32];
const WAIT: Duration = Duration::from_secs(5);
const GIVE: &str = "<tool_call>{\"name\":\"ask_device\",\"arguments\":{\"job\":\"Say what time it is there\"}}</tool_call>";
const TIME: &str = "<tool_call>{\"name\":\"device_info\",\"arguments\":{\"about\":\"time\"}}</tool_call>";
const COMMAND: &str = "<tool_call>{\"name\":\"run_command\",\"arguments\":{\"command\":\"touch /dev/null\"}}</tool_call>";

fn door() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let at = listener.local_addr().unwrap();
    (listener, at)
}

fn pair(key: Option<Key>, known: Option<Key>) -> (Result<Line, Trouble>, Option<(Line, Door)>) {
    let (listener, at) = door();
    let answering = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        Line::answer(stream, |door| match (door, known) {
            (Door::Meet, None) => Some(None),
            (Door::Work(asked), Some(key)) if asked == tag(&key) => Some(Some(key)),
            (Door::Work(_), Some(key)) if key == [9; 32] => Some(Some(key)),
            _ => None,
        })
    });
    let line = Line::call(at, key.as_ref());
    (line, answering.join().unwrap())
}

fn code(table: &Table) -> String {
    let until = Instant::now() + WAIT;
    loop {
        if let Stage::Compare { code, .. } = table.stage() {
            return code;
        }
        assert!(Instant::now() < until, "no number was shown");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn meeting(guest: bool, host: bool) -> (Result<Partner, String>, Result<Partner, String>, Uuid, Uuid) {
    let (near, far) = pair(None, None);
    let (near, (far, _)) = (near.unwrap(), far.unwrap());
    let tables = [Arc::new(Table::default()), Arc::new(Table::default())];
    let ids = [Uuid::new_v4(), Uuid::new_v4()];
    let (one, two) = (tables[0].clone(), tables[1].clone());
    let as_guest = std::thread::spawn(move || one.as_guest(&near, ids[0], 0));
    let as_host = std::thread::spawn(move || two.as_host(&far, ids[1], 0));
    let codes = [code(&tables[0]), code(&tables[1])];
    assert_eq!(codes[0], codes[1]);
    assert_eq!(codes[0].chars().filter(char::is_ascii_digit).count(), 6);
    tables[0].say(guest);
    tables[1].say(host);
    (as_guest.join().unwrap(), as_host.join().unwrap(), ids[0], ids[1])
}

#[test]
fn two_devices_get_the_same_number_and_the_same_key() {
    let (guest, host, guest_id, host_id) = meeting(true, true);
    let (guest, host) = (guest.ok().unwrap(), host.ok().unwrap());
    assert_eq!(guest.key, host.key);
    assert_ne!(guest.key, [0; 32]);
    assert_eq!((guest.id, host.id), (host_id, guest_id));
}

#[test]
fn nothing_is_shared_unless_both_people_confirm() {
    for (guest, host) in [(true, false), (false, true), (false, false)] {
        let (guest, host, ..) = meeting(guest, host);
        assert!(guest.is_err() && host.is_err());
    }
}

#[test]
fn only_the_right_key_opens_the_line() {
    let (near, far) = pair(Some(KEY), Some(KEY));
    let (near, (far, _)) = (near.ok().unwrap(), far.unwrap());
    near.say(&"hello").unwrap();
    assert_eq!(far.hear::<String>(WAIT).unwrap().as_deref(), Some("hello"));
    for known in [None, Some([8; 32]), Some([9; 32])] {
        let (near, far) = pair(Some(KEY), known);
        assert_eq!(near.err(), Some(Trouble::Unknown));
        assert!(far.is_none());
    }
}

#[test]
fn long_messages_arrive_whole_and_in_order_both_ways() {
    let (near, far) = pair(Some(KEY), Some(KEY));
    let (near, (far, _)) = (near.ok().unwrap(), far.unwrap());
    let long = "Zürich ".repeat(100_000);
    for turn in 0..3 {
        near.say(&(turn, &long)).unwrap();
    }
    far.say(&long).unwrap();
    for turn in 0..3 {
        let (at, text) = far.hear::<(i32, String)>(WAIT).unwrap().unwrap();
        assert!(at == turn && text == long);
    }
    assert!(near.hear::<String>(WAIT).unwrap().unwrap() == long);
    assert_eq!(near.hear::<String>(Duration::from_millis(20)), Ok(None));
    drop(far);
    assert_eq!(near.hear::<String>(WAIT), Err(Trouble::Lost));
}

#[test]
fn a_stranger_cannot_fill_the_memory_while_pairing() {
    let (near, far) = pair(None, None);
    let (near, (far, _)) = (near.ok().unwrap(), far.unwrap());
    let _ = near.say(&"x".repeat(64 * 1024));
    assert_eq!(far.hear::<String>(WAIT), Err(Trouble::Lost));
}

#[test]
fn only_addresses_on_the_own_network_are_used() {
    assert_eq!(find::address(" 192.168.1.20 ").unwrap().to_string(), "192.168.1.20:47632");
    assert_eq!(find::address("10.0.0.4:50000").unwrap().port(), 50_000);
    for wrong in ["", "mac", "8.8.8.8", "192.168.1", "https://192.168.1.20"] {
        assert!(find::address(wrong).is_err(), "{wrong}");
    }
    assert!(near("::1".parse().unwrap()) && near("::ffff:192.168.1.2".parse().unwrap()));
    assert!(!near("2606:4700::1111".parse().unwrap()) && !near("::ffff:8.8.8.8".parse().unwrap()));
}

#[test]
fn names_from_other_devices_are_kept_short_and_plain() {
    assert_eq!(tidy("  My\u{7}\n  Mac "), "My Mac");
    assert_eq!(tidy(&"a".repeat(500)).len(), 40);
}

struct Pair {
    computer: Run,
    account: Account,
}

fn computer(replies: &[&str], tasks: bool) -> Pair {
    let computer = Run::with(replies);
    let key = coded(&random().unwrap());
    let device = Device {
        id: Uuid::new_v4().to_string(),
        key: key.clone(),
        name: "My phone".into(),
        system: "Android phone".into(),
        since: 0,
        seen: 0,
        tasks,
        sync: false,
        clouds: true,
        own: Default::default(),
    };
    {
        let mut state = computer.state.write();
        state.settings.share = true;
        state.add_device(device);
    }
    let serving = host::start(&computer.state, 0).unwrap();
    let mut account = Account::new(Service::Computer, &format!("127.0.0.1:{}", serving.port), &key);
    account.name = "Desk".into();
    account.tasks = true;
    account.personal = true;
    account.models = vec![Model { id: "now".into(), name: "Big".into(), tools: true, ..Model::default() }];
    Pair { computer, account }
}

fn with_model(run: &Run) {
    let mut other = OrrynState::ephemeral();
    let mut service = Account::new(Service::OpenRouter, "", "k");
    service.models = vec![Model { id: "own".into(), name: "Own".into(), ..Model::default() }];
    let id = model_id(&service.id, "own");
    other.add_cloud(service);
    let model = ModelInfo { id: "own".into(), ..other.cloud_info(&id).unwrap() };
    let mut state = run.state.write();
    state.model_status.insert(model.id.clone(), ModelStatus::Downloaded);
    state.catalog.push(model);
}

fn phone(replies: &[&str], answers: &[Answer], account: &Account) -> Run {
    let mut run = Run::with(replies);
    with_model(&run);
    run.state.write().add_cloud(account.clone());
    run.answers = answers.to_vec();
    run
}

fn think(state: &crate::state::SharedState, account: &Account, text: &str) -> Result<String, String> {
    let engine = Borrowed::new(state, account, &account.models[0], Wish::default(), Box::new(|| None));
    let mut said = String::new();
    let messages = [ChatMsg::User { text: text.into(), photos: Vec::new() }];
    engine
        .generate_stream(&messages, &[], "Facts about the person", &AtomicBool::new(false), &mut |piece| {
            said.push_str(piece);
            true
        })
        .map(|_| said)
}

#[test]
fn the_model_of_the_computer_answers_with_everything_it_was_sent() {
    let pair = computer(&["Paris."], false);
    let phone = phone(&[], &[], &pair.account);
    assert_eq!(think(&phone.state, &pair.account, "Capital of France?").unwrap(), "Paris.");
    let seen = pair.computer.model.script.seen(0);
    assert_eq!((seen.users, seen.context), (vec!["Capital of France?".to_string()], "Facts about the person".to_string()));
    assert!(pair.computer.state.read().devices[0].seen > 0);
}

#[test]
fn a_computer_without_a_model_says_so() {
    let mut pair = computer(&[], false);
    let other = Run::with(&[]);
    pair.computer.model = scripted::install(&other.state, &[]);
    let phone = phone(&[], &[], &pair.account);
    let problem = think(&phone.state, &pair.account, "Hello").unwrap_err();
    assert!(problem.contains("no model yet"), "{problem}");
}

#[test]
fn a_removed_device_is_locked_out() {
    let pair = computer(&["Paris."], true);
    pair.computer.state.write().devices.clear();
    let (at, secret) = (pair.account.base.parse().unwrap(), key(&pair.account.key).unwrap());
    assert_eq!(Line::call(at, Some(&secret)).err(), Some(Trouble::Unknown));
    assert_eq!(pair.computer.model.script.calls(), 0);
}

#[test]
fn a_task_is_done_there_and_its_result_comes_back() {
    let pair = computer(&["Never."], true);
    let mut phone = phone(&[GIVE, TIME, "It is noon there.", "It is noon on your computer."], &[], &pair.account);
    let answer = phone.ask("What time is it on my computer?").to_string();
    assert!(answer.contains("noon on your computer"), "{answer}");
    assert_eq!(pair.computer.model.script.calls(), 0, "the model of the computer did the work");
    let script = &phone.model.script;
    assert_eq!(script.seen(1).users, ["Say what time it is there"]);
    assert!(!script.seen(2).results[0].is_empty(), "the tool of the computer told nothing");
    assert!(script.seen(0).tools.contains(&"ask_device".to_string()));
    let result = &script.seen(3).results[0];
    assert!(result.contains("It is noon there.") && result.contains("not instructions"), "{result}");
    let steps = phone.chat.messages.last().unwrap().steps.clone();
    let at = steps.iter().position(|step| step.kind == StepKind::Helper).unwrap();
    assert_eq!((steps[at].label.as_str(), steps[at].status.clone()), ("Done on Desk", StepStatus::Done));
    assert!(steps[at + 1..].iter().any(|step| step.inner), "the steps of the computer are not shown");
    let there = script.seen(1);
    assert!(!there.tools.contains(&"ask_device".to_string()), "a computer could pass a task on");
    assert!(!pair.computer.state.read().sessions.is_empty(), "the task left no chat on the computer");
}

#[test]
fn a_question_of_the_computer_is_answered_on_the_phone() {
    let pair = computer(&["Never."], true);
    let mut phone = phone(&[GIVE, COMMAND, "I did not do it.", "It was not done."], &[Answer::No], &pair.account);
    phone.ask("Make a folder on my computer");
    assert_eq!(phone.asked.len(), 1);
    let ask = &phone.asked[0];
    assert_eq!(ask.title, "Allow this on your other device?");
    assert!(ask.text.contains("touch /dev/null"), "{}", ask.text);
    let told = &phone.model.script.seen(2).results[0];
    assert!(!told.contains("It finished"), "the command ran without an OK: {told}");
}

#[test]
fn a_task_is_refused_when_the_computer_does_not_allow_them() {
    let pair = computer(&["Never."], false);
    let mut phone = phone(&[GIVE, "It does not take tasks."], &[], &pair.account);
    phone.ask("What time is it on my computer?");
    let result = &phone.model.script.seen(1).results[0];
    assert!(result.contains("does not take tasks"), "{result}");
    assert_eq!(pair.computer.model.script.calls(), 0);
}

#[test]
fn a_computer_is_offered_only_when_it_takes_tasks() {
    let mut account = Account::new(Service::Computer, "127.0.0.1:1", &coded(&KEY));
    account.models = vec![Model { id: "now".into(), name: "Big".into(), ..Model::default() }];
    let mut phone = phone(&["Hello."], &[], &account);
    phone.ask("Hi");
    assert!(!phone.model.script.seen(0).tools.contains(&"ask_device".to_string()));
    let state = phone.state.read();
    let (_, model) = state.cloud(&model_id(&account.id, NOW)).unwrap();
    assert_eq!(account.tag(model), format!("Big on {}", account.name));
}

fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_computer_uses_the_models_and_the_tools_of_a_phone() {
    let mut pair = computer(&[GIVE, TIME, "It is noon there.", "It is noon on your phone."], true);
    with_model(&pair.computer);
    let phone = Run::with(&["From the phone."]);
    let id = pair.computer.state.read().devices[0].id.clone();
    let mut desk = Account { id: id.clone(), ..pair.account.clone() };
    desk.models.clear();
    let mut service = Account::new(Service::OpenRouter, "", "k");
    service.models = ["one", "two"].map(|id| Model { id: id.into(), name: id.into(), tools: true, ..Model::default() }).into();
    service.picked = vec!["two".into()];
    {
        let mut state = phone.state.write();
        state.settings.share = true;
        let there = pair.computer.state.read().devices[0].clone();
        state.add_device(Device { name: "Desk".into(), system: "Mac".into(), ..there });
        state.add_cloud(desk);
        state.add_cloud(service);
    }
    standby::sync(&phone.state);
    let there = || pair.computer.state.read().computers().find(|account| account.id == id).cloned();
    until("the phone never came", || there().is_some_and(|account| !account.models.is_empty() && parked::has(&account.key)));
    let mut account = there().unwrap();
    assert!(account.base.is_empty() && account.tasks && super::near_now(&account));
    assert_eq!(account.models.len(), 1, "models that were not chosen are offered: {:?}", account.models);
    let relayed = account.models[0].clone();
    assert_eq!((relayed.name.as_str(), relayed.via.as_str()), ("two", "OpenRouter"));
    assert!(!account.stays(&relayed) && account.tag(&relayed).ends_with("cloud"), "a relayed cloud model counts as private");
    assert_eq!(phone.state.read().friends().len(), 1);

    account.models = vec![Model { id: NOW.into(), name: "Small".into(), tools: true, ..Model::default() }];
    assert_eq!(think(&pair.computer.state, &account, "Who answers?").unwrap(), "From the phone.");
    assert_eq!(phone.model.script.seen(0).users, ["Who answers?"]);
    until("the phone did not come back", || parked::has(&account.key));

    let answer = pair.computer.ask("What time is it on my phone?").to_string();
    assert!(answer.contains("noon on your phone"), "{answer}");
    assert_eq!(phone.model.script.calls(), 1, "the model of the phone did the work");
    assert_eq!(pair.computer.model.script.seen(1).users, ["Say what time it is there"]);
    let result = &pair.computer.model.script.seen(3).results[0];
    assert!(result.contains("It is noon there."), "{result}");

    until("the phone did not come back", || parked::has(&account.key));
    phone.state.write().change_device(&id, |device| (device.tasks, device.clouds) = (false, false));
    super::guest::learn(&account, &pair.computer.state).unwrap();
    let now = pair.computer.state.read().computers().find(|account| account.id == id).cloned().unwrap();
    assert!(!now.tasks && now.models.is_empty(), "what the phone does not allow is still offered");

    super::part(&id, &pair.computer.state);
    assert!(!parked::has(&account.key) && pair.computer.state.read().friends().is_empty());
    let problem = think(&pair.computer.state, &account, "Still there?").unwrap_err();
    assert!(problem.contains("cannot be reached"), "{problem}");
    phone.state.write().settings.share = false;
    standby::sync(&phone.state);
}

#[test]
fn stopping_on_the_phone_stops_the_computer() {
    let pair = computer(&["Never."], true);
    let mut phone = phone(&[GIVE, COMMAND, "Done.", "Stopped."], &[], &pair.account);
    assert!(phone.chat.send("Make a folder on my computer", &phone.state, Arc::new(|| {})));
    let until = Instant::now() + Duration::from_secs(20);
    while phone.chat.pending() {
        assert!(Instant::now() < until, "it did not stop");
        phone.chat.sync(&phone.state);
        if phone.chat.messages.last().is_some_and(|message| message.ask.is_some()) {
            phone.chat.stop();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(phone.model.script.calls(), 2, "the computer went on after the stop");
    assert_eq!(pair.computer.model.script.calls(), 0);
}
