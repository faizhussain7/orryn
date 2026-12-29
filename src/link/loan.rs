use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;

use super::guest::{SILENCE, explain};
use super::wire::{Line, Trouble};
use super::{Asked, Device, Loaned, Offer, Thought, Told};
use crate::cloud::{Account, Model};
use crate::llm::{self, ChatMsg, Demand, GenerationStats, InferenceEngine, Route, Wish};
use crate::state::SharedState;

const TICK: Duration = Duration::from_millis(100);

pub(super) type Words = (u64, Told<'static>);

pub struct Loan {
    line: Arc<Line>,
    said: Mutex<Receiver<Words>>,
    turn: AtomicU64,
    account: Account,
    model: Model,
    chat: String,
}

impl Loan {
    pub(super) fn new(line: &Arc<Line>, device: &Device, loaned: Loaned) -> (Arc<Self>, Sender<Words>) {
        let (tell, said) = channel();
        let loan = Self {
            line: line.clone(),
            said: Mutex::new(said),
            turn: AtomicU64::new(0),
            account: device.account(""),
            model: loaned.model.into(),
            chat: loaned.chat,
        };
        (Arc::new(loan), tell)
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn chat(&self) -> &str {
        &self.chat
    }

    pub fn label(&self) -> String {
        self.account.tag(&self.model)
    }

    pub fn engine(self: &Arc<Self>, wish: Wish) -> Box<dyn InferenceEngine> {
        llm::expect_context(self.model.context);
        Box::new(Lender { loan: self.clone(), label: self.label(), wish })
    }

    fn enough(&self, turn: u64, label: &str) -> GenerationStats {
        let _ = self.line.say(&Told::Enough(turn));
        GenerationStats { model_name: label.to_string(), ..GenerationStats::default() }
    }
}

struct Lender {
    loan: Arc<Loan>,
    label: String,
    wish: Wish,
}

impl InferenceEngine for Lender {
    fn label(&self) -> &str {
        &self.label
    }

    fn ready(&self) -> bool {
        true
    }

    fn supports_tools(&self) -> bool {
        self.loan.model.tools
    }

    fn sees(&self) -> bool {
        self.loan.model.sees
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        let said = self.loan.said.lock();
        let turn = self.loan.turn.fetch_add(1, Ordering::Relaxed);
        let lost = |trouble| explain(&self.loan.account.name, &trouble);
        let thought = Thought {
            messages: Cow::Borrowed(messages),
            tools: Cow::Borrowed(tools),
            context: context.into(),
            wish: self.wish,
            model: "".into(),
        };
        self.loan.line.say(&Told::Think(turn, thought)).map_err(lost)?;
        let mut heard = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(self.loan.enough(turn, &self.label));
            }
            let (of, words) = match said.recv_timeout(TICK) {
                Ok(words) => words,
                Err(RecvTimeoutError::Timeout) if heard.elapsed() < SILENCE => continue,
                Err(_) => return Err(lost(Trouble::Lost)),
            };
            heard = Instant::now();
            if of != turn {
                continue;
            }
            match words {
                Told::Piece(piece) if !on_chunk(&piece) => return Ok(self.loan.enough(turn, &self.label)),
                Told::Thought { stats, used, size } => {
                    llm::note_context(used, size);
                    return Ok(GenerationStats { model_name: self.label.clone(), ..stats });
                }
                Told::Refused(problem) => return Err(problem),
                _ => {}
            }
        }
    }
}

pub(super) struct Thinking {
    pub turn: u64,
    cancel: Arc<AtomicBool>,
    work: JoinHandle<()>,
}

impl Thinking {
    pub fn start(
        line: &Arc<Line>,
        turn: u64,
        thought: Thought<'static>,
        state: &SharedState,
        route: Option<&Route>,
    ) -> Option<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let (line, state, route, stop) = (line.clone(), state.clone(), route.cloned(), cancel.clone());
        let work = move || {
            let open = || Ok(llm::engine(&state, route.as_ref(), thought.wish));
            answer(open, &thought, &stop, |words| line.say(&Asked::Told(turn, words)).is_ok());
        };
        let work = std::thread::Builder::new().name("orryn-loan".into()).spawn(work).ok()?;
        Some(Self { turn, cancel, work })
    }

    pub fn busy(&self) -> bool {
        !self.work.is_finished()
    }
}

impl Drop for Thinking {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub(super) fn answer(
    open: impl FnOnce() -> Result<Box<dyn InferenceEngine>, String>,
    thought: &Thought<'_>,
    cancel: &AtomicBool,
    say: impl Fn(Told) -> bool,
) {
    let before = llm::context();
    let engine = match open() {
        Ok(engine) => engine,
        Err(why) => {
            say(Told::Refused(why));
            return;
        }
    };
    let _asking = Demand::new();
    let done = engine.generate_stream(&thought.messages, &thought.tools, &thought.context, cancel, &mut |piece| {
        say(Told::Piece(piece.to_string()))
    });
    let (used, size) = llm::context().unwrap_or_default();
    if let Some((used, size)) = before {
        llm::note_context(used, size);
    }
    say(match done {
        Ok(stats) => Told::Thought { stats, used, size },
        Err(problem) => Told::Refused(problem),
    });
}

pub(super) fn offer(state: &SharedState, route: Option<&Route>) -> Option<Offer> {
    let state = state.read();
    match route {
        Some(Route::Chosen(id)) => state.cloud(id).map(|(account, model)| Offer::relayed(account, model)),
        Some(Route::Lent(_)) => None,
        None => state.local_model().map(|model| Offer::own(model, llm::context().map_or(0, |(_, size)| size))),
    }
}
