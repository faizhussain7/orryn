use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::meet::Partner;
use super::wire::{Line, Trouble, tag};
use super::{Asked, Here, Question, Thought, Told, coded, find, hex, key};
use crate::agent::AgentStep;
use crate::cloud::{Account, Local, Model, Service, model_id};
use crate::llm::{self, ChatMsg, GenerationStats, InferenceEngine, Wish};
use crate::state::SharedState;

const TICK: Duration = Duration::from_millis(100);
pub(super) const SILENCE: Duration = Duration::from_secs(25);
const GOODBYE: Duration = Duration::from_secs(6);
const NOW: &str = "now";

pub(super) fn keep(partner: &Partner, at: SocketAddr, state: &SharedState) {
    let mut account = Account::new(Service::Computer, &at.to_string(), &coded(&partner.key));
    account.id = partner.id.to_string();
    account.name.clone_from(&partner.name);
    account.picked = vec![NOW.into()];
    let id = state.write().add_cloud(account);
    crate::cloud::refresh(&id, state);
}

pub(super) fn explain(name: &str, trouble: &Trouble) -> String {
    match trouble {
        Trouble::Away => format!("{name} cannot be reached. It may be asleep, or on another network"),
        Trouble::Unknown => format!("{name} does not know this device any more. Remove it here and connect it again"),
        Trouble::Lost => format!("The connection to {name} broke"),
    }
}

pub(super) fn reach(account: &Account, state: &SharedState) -> Result<Line, String> {
    let secret = key(&account.key).ok_or_else(|| explain(&account.name, &Trouble::Unknown))?;
    let known = account.base.parse::<SocketAddr>().ok();
    let first = known.map(|at| Line::call(at, Some(&secret)));
    let trouble = match first {
        Some(Ok(line)) => return Ok(line),
        Some(Err(trouble)) => trouble,
        None => Trouble::Away,
    };
    let Some(at) = find::known(&hex(&tag(&secret))).filter(|at| Some(*at) != known) else {
        return Err(explain(&account.name, &trouble));
    };
    let line = Line::call(at, Some(&secret)).map_err(|trouble| explain(&account.name, &trouble))?;
    state.write().change_cloud(&account.id, |account| account.base = at.to_string());
    Ok(line)
}

pub(crate) fn learn(account: &Account, state: &SharedState) -> Result<(), String> {
    let line = reach(account, state)?;
    let lost = |trouble| explain(&account.name, &trouble);
    line.say(&Asked::Look).map_err(lost)?;
    let Some(Told::Here(Here { name, model, tasks, .. })) = line.hear(SILENCE).map_err(lost)? else {
        return Err(lost(Trouble::Lost));
    };
    let mut state = state.write();
    state.change_cloud(&account.id, |account| {
        account.name = super::tidy(&name);
        account.tasks = tasks;
        account.models = model
            .into_iter()
            .map(|offer| Model {
                id: NOW.into(),
                name: super::tidy(&offer.name),
                context: offer.context,
                sees: offer.sees,
                tools: true,
                ..Model::default()
            })
            .collect();
    });
    state.sync_engine_label();
    Ok(())
}

pub(crate) struct Borrowed {
    state: SharedState,
    account: Account,
    model: Model,
    label: String,
    wish: Wish,
    local: Local,
}

impl Borrowed {
    pub fn new(state: &SharedState, account: &Account, model: &Model, wish: Wish, local: Local) -> Self {
        Self {
            state: state.clone(),
            account: account.clone(),
            model: model.clone(),
            label: account.tag(model),
            wish,
            local,
        }
    }
}

impl InferenceEngine for Borrowed {
    fn label(&self) -> &str {
        &self.label
    }

    fn ready(&self) -> bool {
        self.account.open()
    }

    fn supports_tools(&self) -> bool {
        self.model.tools
    }

    fn sees(&self) -> bool {
        self.model.sees
    }

    fn generate_stream(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        context: &str,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        let name = &self.account.name;
        let go_local = |why: &str, on_chunk: &mut dyn FnMut(&str) -> bool| {
            crate::cloud::go_local(&self.state, &self.local, why, (messages, tools, context), cancel, on_chunk)
        };
        let thought = Thought { messages: Cow::Borrowed(messages), tools: Cow::Borrowed(tools), context: context.into(), wish: self.wish };
        let line = match reach(&self.account, &self.state) {
            Ok(line) => line,
            Err(problem) => return go_local(&problem, on_chunk),
        };
        if let Err(trouble) = line.say(&Asked::Think(thought)) {
            return go_local(&explain(name, &trouble), on_chunk);
        }
        let mut heard = Instant::now();
        let mut stopped = None::<Instant>;
        let mut said = false;
        let nothing = || GenerationStats { model_name: self.label.clone(), ..GenerationStats::default() };
        loop {
            if stopped.is_none() && cancel.load(Ordering::Relaxed) {
                let _ = line.say(&Asked::Stop);
                stopped = Some(Instant::now());
            }
            if stopped.is_some_and(|at| at.elapsed() > GOODBYE) {
                return Ok(nothing());
            }
            let words = match line.hear::<Told>(TICK) {
                Ok(Some(words)) => words,
                Ok(None) if heard.elapsed() < SILENCE => continue,
                _ if stopped.is_some() => return Ok(nothing()),
                _ if said => return Err(format!("{} while it was answering. Try again", explain(name, &Trouble::Lost))),
                _ => return go_local(&explain(name, &Trouble::Lost), on_chunk),
            };
            heard = Instant::now();
            match words {
                Told::Piece(piece) if stopped.is_none() => {
                    said = true;
                    if !on_chunk(&piece) {
                        let _ = line.say(&Asked::Stop);
                        stopped = Some(Instant::now());
                    }
                }
                Told::Thought { stats, used, size } => {
                    llm::note_context(used, size);
                    return Ok(GenerationStats { model_name: self.remember(size, &stats.model_name), ..stats });
                }
                Told::Refused(problem) if said => return Err(problem),
                Told::Refused(problem) => return go_local(&problem, on_chunk),
                _ => {}
            }
        }
    }
}

impl Borrowed {
    fn remember(&self, size: u32, name: &str) -> String {
        let mut model = self.model.clone();
        if size > 0 {
            model.context = size;
        }
        let name = super::tidy(&crate::chat::short_model_name(name));
        if !name.is_empty() {
            model.name = name;
        }
        if model != self.model {
            let mut state = self.state.write();
            state.change_cloud(&self.account.id, |account| {
                account.models.iter_mut().filter(|known| known.id == model.id).for_each(|known| known.clone_from(&model));
            });
            state.sync_engine_label();
        }
        self.account.tag(&model)
    }
}

pub(crate) enum News {
    Steps(Vec<AgentStep>),
    Ask(Option<Question>),
    Over(Result<String, String>),
}

pub(crate) struct Lent {
    line: Line,
    name: String,
    heard: Instant,
}

impl Lent {
    pub fn give(account: &Account, job: &str, state: &SharedState) -> Result<Self, String> {
        let line = reach(account, state)?;
        line.say(&Asked::Work { job: job.into() }).map_err(|trouble| explain(&account.name, &trouble))?;
        Ok(Self { line, name: account.name.clone(), heard: Instant::now() })
    }

    pub fn answer(&self, id: u64, yes: bool) {
        let _ = self.line.say(&Asked::Answer { id, yes });
    }

    pub fn stop(&self) {
        let _ = self.line.say(&Asked::Stop);
    }

    pub fn next(&mut self) -> Option<News> {
        let lost = || {
            format!(
                "The connection to {} broke. The task may still go on there, and its chat on that computer shows how it ends",
                self.name
            )
        };
        let words = match self.line.hear::<Told>(TICK) {
            Ok(Some(words)) => words,
            Ok(None) if self.heard.elapsed() < SILENCE => return None,
            _ => return Some(News::Over(Err(lost()))),
        };
        self.heard = Instant::now();
        match words {
            Told::Steps(steps) => Some(News::Steps(steps)),
            Told::Ask(question) => Some(News::Ask(Some(question))),
            Told::Settled => Some(News::Ask(None)),
            Told::Done(text) => Some(News::Over(Ok(text))),
            Told::Refused(problem) => Some(News::Over(Err(problem))),
            _ => None,
        }
    }
}

pub fn model_of(account: &Account) -> String {
    model_id(&account.id, NOW)
}
