use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::find::{self, Call, Reply};
use super::wire::{Door, Line};
use super::{Asked, Device, Here, Offer, PORT, Question, Thought, Told, WAKE, hex, key, meet, name, near, system, told};
use crate::agent::{Answer, Wake};
use crate::chat::{Chat, short_model_name};
use crate::llm::{self, Demand};
use crate::state::SharedState;

const GUESTS: usize = 8;
const FRESH: i64 = 60;
const ASK: Duration = Duration::from_secs(20);
const PULSE: Duration = Duration::from_secs(4);
const TICK: Duration = Duration::from_millis(250);
const NO_MODEL: &str = "has no model yet. Download one in Orryn on that computer";

pub(super) struct Serving {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

static SERVING: LazyLock<Mutex<Option<Serving>>> = LazyLock::new(Mutex::default);
static GUESTED: AtomicUsize = AtomicUsize::new(0);
static BUSY: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

struct Seat;

impl Seat {
    fn take() -> Option<Self> {
        let seat = Self;
        (GUESTED.fetch_add(1, Ordering::AcqRel) < GUESTS).then_some(seat)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        GUESTED.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Job(String);

impl Job {
    fn take(id: &str) -> Option<Self> {
        let mut busy = BUSY.lock();
        if busy.iter().any(|one| one == id) {
            return None;
        }
        busy.push(id.to_string());
        Some(Self(id.to_string()))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        BUSY.lock().retain(|one| *one != self.0);
    }
}

pub fn port() -> Option<u16> {
    SERVING.lock().as_ref().map(|serving| serving.port)
}

pub fn sync(state: &SharedState) -> Result<(), String> {
    let wanted = super::SERVES && state.read().settings.share;
    let mut serving = SERVING.lock();
    match (wanted, serving.is_some()) {
        (true, false) => *serving = Some(start(state, PORT)?),
        (false, true) => {
            if let Some(one) = serving.take() {
                stop(&one);
            }
            drop(serving);
            meet::close();
        }
        _ => {}
    }
    Ok(())
}

fn stop(serving: &Serving) {
    serving.stop.store(true, Ordering::Release);
    let here = SocketAddr::from((Ipv4Addr::LOCALHOST, serving.port));
    let _ = TcpStream::connect_timeout(&here, Duration::from_millis(300));
    if let Ok(socket) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
        let _ = socket.send_to(&[], (Ipv4Addr::LOCALHOST, PORT));
    }
}

pub(super) fn start(state: &SharedState, wanted: u16) -> Result<Serving, String> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, wanted))
        .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(|problem| format!("Other devices cannot reach this computer: {problem}"))?;
    let port = listener.local_addr().map_err(|problem| problem.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let (over, shared) = (stop.clone(), state.clone());
    let door = move || {
        for stream in listener.incoming() {
            if over.load(Ordering::Acquire) {
                return;
            }
            match stream {
                Ok(stream) => welcome(stream, &shared),
                Err(_) => std::thread::sleep(TICK),
            }
        }
    };
    std::thread::Builder::new().name("orryn-link".into()).spawn(door).map_err(|problem| problem.to_string())?;
    if let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, wanted)) {
        let (over, shared) = (stop.clone(), state.clone());
        let ears = move || {
            while !over.load(Ordering::Acquire) {
                if find::hear(&socket, |call| known(call, port, &shared)).is_none() {
                    std::thread::sleep(TICK);
                }
            }
        };
        let _ = std::thread::Builder::new().name("orryn-find".into()).spawn(ears);
    }
    Ok(Serving { stop, port })
}

fn known(call: &Call, port: u16, state: &SharedState) -> Option<Reply> {
    let wanted = match call {
        Call::Open => meet::is_open(),
        Call::Known(id) => state.read().devices.iter().any(|device| device.tag() == *id),
    };
    wanted.then(|| Reply { orryn: name(), system: system().into(), port })
}

fn welcome(stream: TcpStream, state: &SharedState) {
    let close = stream.peer_addr().is_ok_and(|from| near(from.ip()));
    let Some(seat) = Seat::take().filter(|_| close) else {
        return;
    };
    let state = state.clone();
    let _ = std::thread::Builder::new().name("orryn-link".into()).spawn(move || {
        let _seat = seat;
        let mut guest = None;
        let met = Line::answer(stream, |door| match door {
            Door::Meet => meet::is_open().then_some(None),
            Door::Work(tag) => {
                let id = hex(&tag);
                guest = state.read().devices.iter().find(|device| device.tag() == id).cloned();
                guest.as_ref().and_then(|device| key(&device.key)).map(Some)
            }
        });
        match (met, guest) {
            (Some((line, Door::Meet)), _) => {
                meet::greet(&line, &state);
                line.finish();
            }
            (Some((line, Door::Work(_))), Some(device)) => {
                saw(&device, &state);
                serve(&line, &device, &state);
                line.finish();
            }
            _ => {}
        }
    });
}

fn saw(device: &Device, state: &SharedState) {
    let now = chrono::Utc::now().timestamp();
    if now - device.seen >= FRESH {
        state.write().change_device(&device.id, |device| device.seen = now);
        told();
    }
}

fn welcomes(device: &Device, state: &SharedState) -> bool {
    let state = state.read();
    state.settings.share && state.devices.iter().any(|known| known.key == device.key)
}

fn serve(line: &Line, device: &Device, state: &SharedState) {
    let words = match line.hear::<Asked>(ASK) {
        Ok(Some(words)) => words,
        _ => return,
    };
    match words {
        Asked::Look => {
            let _ = line.say(&Told::Here(here(device, state)));
        }
        Asked::Think(thought) => think(line, device, state, &thought),
        Asked::Work { job } => work(line, device, state, &job),
        Asked::Index => super::share::serve(line, device, state),
        _ => {}
    }
}

fn here(device: &Device, state: &SharedState) -> Here {
    let state = state.read();
    let model = state.local_model().map(|model| Offer {
        name: short_model_name(&model.name),
        context: llm::context().filter(|_| state.in_cloud().is_none()).map_or(0, |(_, size)| size),
        sees: crate::models::sight::here(&model.repo).is_some(),
    });
    Here { name: name(), system: system().into(), model, tasks: device.tasks && state.settings.use_tools }
}

fn think(line: &Line, device: &Device, state: &SharedState, thought: &Thought<'_>) {
    let engine = match llm::build_lent_engine(state, thought.wish) {
        Some(Ok(engine)) => engine,
        Some(Err(problem)) => {
            let _ = line.say(&Told::Refused(format!("{} could not open its model: {problem}", name())));
            return;
        }
        None => {
            let _ = line.say(&Told::Refused(format!("{} {NO_MODEL}", name())));
            return;
        }
    };
    let (cancel, over) = (AtomicBool::new(false), AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut pulse = Instant::now();
            while !over.load(Ordering::Acquire) {
                match line.hear::<Asked>(TICK) {
                    Ok(None) => {}
                    _ => return cancel.store(true, Ordering::Release),
                }
                if pulse.elapsed() >= PULSE {
                    pulse = Instant::now();
                    if !welcomes(device, state) || line.say(&Told::Still).is_err() {
                        return cancel.store(true, Ordering::Release);
                    }
                }
            }
        });
        let _asking = Demand::new();
        let done = engine.generate_stream(
            &thought.messages,
            &thought.tools,
            &thought.context,
            &cancel,
            &mut |piece| line.say(&Told::Piece(piece.to_string())).is_ok(),
        );
        over.store(true, Ordering::Release);
        let (used, size) = llm::context().unwrap_or_default();
        let _ = line.say(&match done {
            Ok(stats) => Told::Thought { stats, used, size },
            Err(problem) => Told::Refused(problem),
        });
    });
}

fn wake() -> Wake {
    WAKE.get().cloned().unwrap_or_else(|| Arc::new(|| {}))
}

fn work(line: &Line, device: &Device, state: &SharedState, job: &str) {
    let refuse = |why: String| {
        let _ = line.say(&Told::Refused(why));
    };
    if !device.tasks || !state.read().settings.use_tools {
        return refuse(format!("{} does not take tasks from this device", name()));
    }
    let Some(_job) = Job::take(&device.key) else {
        return refuse(format!("{} is still working on the last task from this device", name()));
    };
    let Some(turn) = Chat::lent(job, state, wake()) else {
        return refuse(format!("{} could not start on it", name()));
    };
    told();
    let mut gone = false;
    let (mut shown, mut asked, mut pulse) = (Vec::new(), None, Instant::now());
    loop {
        if !turn.cancelled() && !welcomes(device, state) {
            turn.cancel();
        }
        let now = turn.snapshot();
        let steps = if gone { Vec::new() } else { serde_json::to_vec(&now.steps).unwrap_or_default() };
        if !gone && steps != shown {
            shown = steps;
            pulse = Instant::now();
            gone = line.say(&Told::Steps(now.steps)).is_err();
        }
        if let Some(finished) = now.finished {
            let words = match finished {
                Some(Ok(_)) => Told::Done(crate::reasoning::answer(&now.text).trim().to_string()),
                Some(Err(problem)) => Told::Refused(problem),
                None => Told::Refused(format!("It was stopped on {}", name())),
            };
            let _ = line.say(&words);
            break;
        }
        if gone {
            std::thread::sleep(TICK);
            continue;
        }
        let ask = now.ask.map(|ask| Question { id: ask.id, title: ask.title.into(), text: ask.text, note: ask.note });
        if ask != asked {
            gone |= line.say(&ask.clone().map_or(Told::Settled, Told::Ask)).is_err();
            asked = ask;
        }
        if pulse.elapsed() >= PULSE {
            pulse = Instant::now();
            gone |= line.say(&Told::Still).is_err();
        }
        match line.hear::<Asked>(TICK) {
            Ok(Some(Asked::Answer { id, yes })) => turn.answer(id, if yes { Answer::Yes } else { Answer::No }),
            Ok(Some(Asked::Stop)) => turn.cancel(),
            Ok(_) => {}
            Err(_) => gone = true,
        }
    }
    told();
}
