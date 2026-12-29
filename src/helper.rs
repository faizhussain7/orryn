use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use jni::JNIEnv;
use jni::objects::{JClass, JFloatArray, JString};
use jni::sys::{jboolean, jlong};
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::agent::{Answer, Wake};
use crate::assistant::{Desk, Effect, Sight};
use crate::chat::Chat;
use crate::platform::assist;
use crate::state::{SharedState, shared_state};
use crate::voice::{ASIDE, AWAY, Event, Levels, Mode, Setup, Voice};

enum Order {
    Tick,
    Open(bool),
    Close,
    Leave,
    Press,
    Mute,
    Typing(bool),
    Type(String),
    See,
    LookAway,
    Unpair,
    Languages,
    Speaker,
    Insert,
    Answer(u64, bool),
    Interject(bool),
    Tell(String),
    App,
}

static LINE: Mutex<Option<Sender<Order>>> = Mutex::new(None);
static LEVELS: Mutex<Option<Levels>> = Mutex::new(None);
static WANTED: Mutex<Option<Wanted>> = Mutex::new(None);
static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub chat: String,
    pub talk: bool,
}

pub fn wanted(wake: impl FnOnce() -> Wake) -> Option<Wanted> {
    let mut known = WAKE.lock();
    if known.is_none() {
        *known = Some(wake());
    }
    WANTED.lock().take()
}

fn send(order: Order) {
    let mut line = LINE.lock();
    let order = match &*line {
        Some(sender) => match sender.send(order) {
            Ok(()) => return,
            Err(back) => back.0,
        },
        None => order,
    };
    let (sender, orders) = channel();
    let _ = sender.send(order);
    let again = sender.clone();
    *line = Some(sender);
    let _ = std::thread::Builder::new()
        .name("orryn-assistant".into())
        .spawn(move || run(&orders, &again));
}

pub fn interject(on: bool) {
    send(Order::Interject(on));
}

pub fn tell(words: String) {
    send(Order::Tell(words));
}

fn picture(voice: &Voice, chat: &Chat, state: &SharedState) -> Value {
    let aloud = state.read().settings.speak_answers;
    let look = Sight { voice, chat, aloud }.look();
    let mut shown = json!(look);
    shown["answer"] = crate::background::readable(&look.answer).into();
    shown["floating"] = voice.floating.into();
    shown["typing"] = voice.typing.into();
    shown["ready"] = (voice.files.now() == Setup::Ready).into();
    shown["empty"] = look.empty().into();
    shown["busy"] = chat.pending().into();
    shown["guest"] = chat.guest.into();
    shown
}

fn run(orders: &Receiver<Order>, again: &Sender<Order>) {
    const LINGER: Duration = Duration::from_secs(60);
    let state = shared_state();
    let told = Arc::new(AtomicBool::new(false));
    let wake: Wake = {
        let (again, told) = (again.clone(), told.clone());
        Arc::new(move || {
            if !told.swap(true, Ordering::AcqRel) {
                let _ = again.send(Order::Tick);
            }
        })
    };
    let mut voice = Voice::default();
    voice.panel = true;
    voice.apart = true;
    *LEVELS.lock() = Some(voice.levels.clone());
    let mut chat = Chat::default();
    let mut shown = Value::Null;
    let mut wait = Duration::ZERO;
    let mut used = Instant::now();
    loop {
        let order = match orders.recv_timeout(wait) {
            Ok(order) => order,
            Err(RecvTimeoutError::Timeout) => Order::Tick,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        told.store(false, Ordering::Release);
        if matches!(order, Order::Open(_) | Order::Interject(true) | Order::Tell(_)) {
            chat.join(&state);
        }
        chat.sync(&state);
        let mut desk = Desk {
            voice: &mut voice,
            chat: &mut chat,
            state: &state,
            wake: wake.clone(),
            out: Vec::new(),
        };
        let mut open = None;
        match order {
            Order::Tick => {}
            Order::Open(locked) => desk.pop(locked),
            Order::Close => desk.close(),
            Order::Leave => desk.leave(),
            Order::Press => desk.press(),
            Order::Mute => desk.mute(),
            Order::Typing(on) => desk.write(on),
            Order::LookAway => desk.look_away(),
            Order::Unpair => desk.translate(None),
            Order::Languages => desk.voice.pack.get(desk.wake.clone()),
            Order::Speaker => {
                let on = desk.sight().look().aloud;
                desk.speaker(!on);
            }
            Order::Type(text) => {
                desk.voice.typing = false;
                desk.typed(&text);
            }
            Order::See => desk.see(crate::screen::ASK),
            Order::Insert => {
                let answer = desk.sight().look().answer;
                let text = crate::background::readable(&answer);
                desk.leave();
                assist::hide();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(350));
                    crate::platform::intents::insert(&text);
                });
            }
            Order::Answer(id, yes) => desk.answer(id, if yes { Answer::Yes } else { Answer::No }),
            Order::Interject(true) => desk.interject(),
            Order::Interject(false) => desk.leave_it(),
            Order::Tell(words) => desk.tell_work(&words),
            Order::App => {
                open = Some(desk.voice.files.now() != Setup::Ready);
                desk.leave();
            }
        }
        desk.drive();
        wait = LINGER;
        for effect in std::mem::take(&mut desk.out) {
            match effect {
                Effect::After(time) => wait = wait.min(time),
                Effect::Summon => open = Some(true),
                Effect::Say(text) => desk.voice.problem = Some(text),
                _ => {}
            }
        }
        if chat.pending() {
            wait = wait.min(Duration::from_millis(100));
        }
        if let Some(talk) = open {
            let has = !chat.messages.is_empty();
            assist::hide();
            assist::open_app(if has { &chat.session_id } else { "" }, talk);
        }
        let look = picture(&voice, &chat, &state);
        if look != shown {
            if voice.floating {
                assist::show(look.clone());
            } else if shown["floating"] == true {
                assist::hide();
            }
            shown = look;
        }
        let aside = ASIDE.load(Ordering::Acquire);
        if voice.floating || chat.pending() || aside {
            used = Instant::now();
            if aside {
                wait = wait.min(Duration::from_secs(if voice.free() { 5 } else { 1 }));
            }
        } else if used.elapsed() >= LINGER {
            let mut line = LINE.lock();
            if orders.try_recv().is_err() {
                *line = None;
                break;
            }
        }
    }
    voice.let_go();
}

fn words(env: &mut JNIEnv, text: &JString) -> String {
    env.get_string(text).map(String::from).unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeOpen(_: JNIEnv, _: JClass, locked: jboolean) {
    send(Order::Open(locked != 0));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeDo(mut env: JNIEnv, _: JClass, what: JString) {
    send(match words(&mut env, &what).as_str() {
        "close" => Order::Close,
        "leave" => Order::Leave,
        "press" => Order::Press,
        "mute" => Order::Mute,
        "typing" => Order::Typing(true),
        "typed" => Order::Typing(false),
        "see" => Order::See,
        "unsee" => Order::LookAway,
        "unpair" => Order::Unpair,
        "languages" => Order::Languages,
        "speaker" => Order::Speaker,
        "insert" => Order::Insert,
        "app" => Order::App,
        _ => return,
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeType(mut env: JNIEnv, _: JClass, text: JString) {
    let text = words(&mut env, &text);
    send(Order::Type(text));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeAnswer(
    _: JNIEnv,
    _: JClass,
    id: jlong,
    yes: jboolean,
) {
    send(Order::Answer(id as u64, yes != 0));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeListen(_: JNIEnv, _: JClass, on: jboolean) {
    ASIDE.store(on != 0, Ordering::Release);
    send(Order::Tick);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeSeen(_: JNIEnv, _: JClass, on: jboolean) {
    if on != 0 {
        crate::link::standby::back();
    }
    AWAY.store(on == 0, Ordering::Release);
    if on == 0 {
        if ASIDE.load(Ordering::Acquire) {
            send(Order::Tick);
        }
        return;
    }
    let wake = WAKE.lock().clone();
    if let Some(wake) = wake {
        wake();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeLevels(env: JNIEnv, _: JClass, into: JFloatArray) {
    let levels = LEVELS.lock().clone();
    if let Some(levels) = levels {
        let all: Vec<f32> = levels.bands.iter().flat_map(|band| band.get()).collect();
        let _ = env.set_float_array_region(&into, 0, &all);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynAssist_nativeWanted(
    mut env: JNIEnv,
    _: JClass,
    chat: JString,
    talk: jboolean,
) {
    let chat = words(&mut env, &chat);
    *WANTED.lock() = Some(Wanted { chat, talk: talk != 0 });
    let wake = WAKE.lock().clone();
    if let Some(wake) = wake {
        wake();
    }
}

enum Dictation {
    Tick,
    Finish,
    Cancel,
}

static WRITING: Mutex<Option<(u64, Sender<Dictation>)>> = Mutex::new(None);

fn write(id: u64, only: Vec<String>, orders: &Receiver<Dictation>, again: Sender<Dictation>) {
    let wake: Wake = Arc::new(move || {
        let _ = again.send(Dictation::Tick);
    });
    let mut voice = Voice::default();
    if voice.files.now() != Setup::Ready {
        return assist::dictated(id, "missing", "");
    }
    if crate::notes::on() {
        return assist::dictated(id, "busy", "");
    }
    voice.choose(&only, false);
    voice.listen(Mode::Talk, &wake);
    assist::dictated(id, "ready", "");
    let mut last = String::new();
    'heard: loop {
        match orders.recv_timeout(Duration::from_secs(60)) {
            Ok(Dictation::Tick) => {}
            Ok(Dictation::Finish) => voice.finish(),
            Ok(Dictation::Cancel) | Err(_) => break,
        }
        if voice.lost() {
            assist::dictated(id, "busy", "");
            break;
        }
        for event in voice.events() {
            match event {
                Event::Began => assist::dictated(id, "began", ""),
                Event::Part(text) | Event::Pause(text) => {
                    if text != last {
                        assist::dictated(id, "part", &text);
                        last = text;
                    }
                }
                Event::Heard(heard, _) => {
                    assist::dictated(id, "done", &heard.text);
                    break 'heard;
                }
                Event::Silence | Event::Nothing => {
                    assist::dictated(id, "nothing", "");
                    break 'heard;
                }
                Event::Failed(problem) => {
                    assist::dictated(id, "failed", &problem);
                    break 'heard;
                }
                Event::Woke => {}
            }
        }
    }
    voice.let_go();
    let mut now = WRITING.lock();
    if now.as_ref().is_some_and(|(mine, _)| *mine == id) {
        *now = None;
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynDictation_nativeStart(
    mut env: JNIEnv,
    _: JClass,
    id: jlong,
    language: JString,
) {
    let id = id as u64;
    let language = words(&mut env, &language);
    let code = language.split(['-', '_']).next().unwrap_or_default().to_lowercase();
    let only = if crate::voice::name(&code).is_some() {
        vec![code]
    } else {
        shared_state().read().settings.languages.clone()
    };
    let (sender, orders) = channel();
    let again = sender.clone();
    if let Some((_, old)) = WRITING.lock().replace((id, sender)) {
        let _ = old.send(Dictation::Cancel);
    }
    let _ = std::thread::Builder::new()
        .name("orryn-dictation".into())
        .spawn(move || write(id, only, &orders, again));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynDictation_nativeStop(
    _: JNIEnv,
    _: JClass,
    id: jlong,
    cancel: jboolean,
) {
    let now = WRITING.lock();
    if let Some((_, sender)) = now.as_ref().filter(|(mine, _)| *mine == id as u64) {
        let _ = sender.send(if cancel != 0 { Dictation::Cancel } else { Dictation::Finish });
    }
}
