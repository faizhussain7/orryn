use std::collections::{HashSet, VecDeque};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;

use super::stream::{Ask, Decoder, Done, Trouble, Writer, run};
use super::turns::{self, Call};
use super::{Account, Level, Model, Service, TAG, Wire, chat, claude, limits, model_id, responses, signin};
use crate::llm::{self, ChatMsg, GenerationStats, InferenceEngine, Shape};
use crate::state::SharedState;
use crate::thinking::Thinking;

const PATIENT: i64 = 20;
const TRIES: u32 = 2;
const KEPT_ECHOES: usize = 400;
const LETTERS: usize = 3;
const SMALL: usize = 24_000;

type Asked<'a> = (&'a [ChatMsg], &'a [Value], &'a str);
pub type Local = Box<dyn Fn() -> Option<Result<(String, Box<dyn InferenceEngine>), String>> + Send + Sync>;

struct Echo {
    model: String,
    calls: Vec<String>,
    items: Vec<Value>,
}

static ECHOES: LazyLock<Mutex<VecDeque<Echo>>> = LazyLock::new(Mutex::default);
static PLAIN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub struct CloudEngine {
    state: SharedState,
    account: Account,
    model: Model,
    label: String,
    shape: Shape,
    local: Local,
}

fn echo(model: &str, calls: &[Call]) -> Option<Vec<Value>> {
    let first = calls.first()?.known.as_deref()?;
    let all = ECHOES.lock();
    let found = all.iter().rev().find(|echo| echo.model == model && echo.calls.first().map(String::as_str) == Some(first))?;
    let same = found.calls.len() == calls.len()
        && found.calls.iter().zip(calls).all(|(kept, call)| call.known.as_ref() == Some(kept));
    same.then(|| found.items.clone())
}

fn keep_echo(model: &str, done: &mut Done) {
    if done.echo.is_empty() || done.calls.is_empty() {
        return;
    }
    let mut all = ECHOES.lock();
    all.push_back(Echo {
        model: model.to_string(),
        calls: std::mem::take(&mut done.calls),
        items: std::mem::take(&mut done.echo),
    });
    let over = all.len().saturating_sub(KEPT_ECHOES);
    all.drain(..over);
}

pub fn too_long(status: u16, code: &str, words: &str) -> bool {
    let both = format!("{code} {words}").to_lowercase();
    status == 413
        || matches!(status, 400 | 422)
            && ["context length", "context_length", "context window", "too long", "too many tokens", "maximum context"]
                .iter()
                .any(|part| both.contains(part))
}

pub fn explain(name: &str, status: u16, code: &str, words: &str) -> String {
    let more = if words.is_empty() { String::new() } else { format!(". It said: {words}") };
    match status {
        401 => format!("{name} did not accept the sign-in or key. Open Settings, then Cloud models{more}"),
        402 => format!("There is no credit left at {name}{more}"),
        403 => format!("{name} does not allow this for your account{more}"),
        404 => format!("{name} does not offer this model any more. Choose another one{more}"),
        429 => format!("The limit of {name} is reached"),
        _ if too_long(status, code, words) => format!("This chat is too long for this model. Start a new chat{more}"),
        408 | 500.. => format!("{name} has a problem right now. Try again in a minute{more}"),
        _ => format!("{name} refused the request{more}"),
    }
}

impl CloudEngine {
    pub fn new(state: &SharedState, account: &Account, model: &Model, shape: Shape, local: Local) -> Self {
        Self {
            state: state.clone(),
            account: account.clone(),
            model: model.clone(),
            label: account.tag(model),
            shape,
            local,
        }
    }

    fn id(&self) -> String {
        model_id(&self.account.id, &self.model.id)
    }

    fn effort(&self) -> &'static str {
        let level = self.account.levels.get(&self.model.id).copied();
        let level = level.unwrap_or_else(|| match self.state.read().settings.thinking {
            Thinking::Off => Level::Low,
            Thinking::Auto => Level::Medium,
            Thinking::On => Level::High,
        });
        self.account.service.effort(level)
    }

    fn room(&self, tools: &[Value], system: &str) -> usize {
        if self.model.context == 0 {
            return usize::MAX;
        }
        let answer = self.model.context.min(self.model.most.clamp(4_096, 32_000)) / 2;
        let fixed = system.len() + tools.iter().map(|tool| tool.to_string().len()).sum::<usize>();
        ((self.model.context - answer) as usize * LETTERS).saturating_sub(fixed).max(4_000)
    }

    fn go_local(
        &self,
        why: &str,
        asked: Asked<'_>,
        cancel: &AtomicBool,
        on_chunk: &mut dyn FnMut(&str) -> bool,
    ) -> Result<GenerationStats, String> {
        go_local(&self.state, &self.local, why, asked, cancel, on_chunk)
    }
}

pub(crate) fn go_local(
    state: &SharedState,
    local: &Local,
    why: &str,
    (messages, tools, context): Asked<'_>,
    cancel: &AtomicBool,
    on_chunk: &mut dyn FnMut(&str) -> bool,
) -> Result<GenerationStats, String> {
    let wanted = {
        let settings = &state.read().settings;
        settings.cloud_fallback || settings.cloud_backup.is_some()
    };
    let Some(opened) = wanted.then(local).flatten() else {
        return Err(why.to_string());
    };
    let (name, engine) = opened.map_err(|problem| format!("{why}. The model that should carry on did not open: {problem}"))?;
    let mut stats = engine.generate_stream(messages, tools, context, cancel, on_chunk)?;
    if stats.notice.is_none() {
        stats.notice = Some(format!("{why}, so {} carries on", name.trim_end_matches(TAG)));
        stats.model_name = name;
    }
    Ok(stats)
}

fn pause(cancel: &AtomicBool, time: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < time {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(80).min(time));
    }
    true
}

impl InferenceEngine for CloudEngine {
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
        let id = self.id();
        let asked = (messages, tools, context);
        let limit = |until: i64| format!("The limit of {name} is reached until {}", limits::clock(until));
        if let Some(until) = limits::resting(&id) {
            return self.go_local(&limit(until), asked, cancel, on_chunk);
        }
        let mut account = self.account.clone();
        signin::refresh(&mut account, &self.state)?;
        let start = Instant::now();
        let mut all = turns::turns(messages);
        let mut room = self.room(tools, context);
        turns::fit(&mut all, room);
        let known = PLAIN.lock().contains(&id);
        let (mut plain, mut echoes, mut renewed, mut tries, mut waited) = (known, true, false, 0, 0);
        loop {
            let used = std::cell::Cell::new(false);
            let find = |calls: &[Call]| {
                let found = echo(&id, calls).filter(|_| echoes);
                used.set(used.get() || found.is_some());
                found
            };
            let ask = Ask {
                account: &account,
                model: &self.model,
                turns: &all,
                tools: if self.model.tools { tools } else { &[] },
                system: context,
                calls: matches!(self.shape, Shape::Free | Shape::Call),
                effort: self.effort(),
                plain,
                echo: &find,
            };
            let (post, mut decoder): (_, Box<dyn Decoder>) = match account.wire() {
                Wire::Chat => (chat::post(&ask), Box::new(chat::Chat::new(tools))),
                Wire::Claude => (claude::post(&ask), Box::new(claude::Claude::new(tools))),
                Wire::Responses => (responses::post(&ask), Box::new(responses::Responses::new(tools))),
            };
            let mut writer = Writer::default();
            let trouble = match run(&account.id, post, decoder.as_mut(), &mut writer, cancel, &mut *on_chunk) {
                Ok(mut done) => {
                    if plain && !known {
                        PLAIN.lock().insert(id.clone());
                    }
                    if account.service == Service::OpenRouter {
                        limits::spent(&account, self.model.free);
                    }
                    let wrote = done.tokens as u64;
                    self.state.write().spend(&account.id, &self.model, u64::from(done.used).saturating_sub(wrote), wrote);
                    if done.used > 0 {
                        llm::note_context(done.used, self.model.context);
                    }
                    if done.refused && !writer.said {
                        return Err(format!("{name} declined to answer this. Say it in another way, or choose another model"));
                    }
                    keep_echo(&id, &mut done);
                    let seconds = start.elapsed().as_secs_f32().max(0.05);
                    return Ok(GenerationStats {
                        model_name: self.label.clone(),
                        tokens: done.tokens,
                        tok_per_sec: done.tokens as f32 / seconds,
                        truncated: done.truncated,
                        ..GenerationStats::default()
                    });
                }
                Err(trouble) => trouble,
            };
            let (status, code, words, wait) = match trouble {
                Trouble::Stopped => return Ok(GenerationStats { model_name: self.label.clone(), ..GenerationStats::default() }),
                Trouble::Said(words) => return Err(format!("{name}: {words}")),
                Trouble::Lost(words) if writer.said => return Err(format!("{words} while {name} was answering. Try again")),
                Trouble::Lost(words) => {
                    if tries < TRIES {
                        tries += 1;
                        if !pause(cancel, Duration::from_millis(700 * u64::from(tries))) {
                            return Ok(GenerationStats::default());
                        }
                        continue;
                    }
                    return self.go_local(&format!("{name} could not be reached. {words}"), asked, cancel, on_chunk);
                }
                Trouble::Refused { status, code, words, wait } => (status, code, words, wait),
            };
            if writer.said {
                return Err(explain(name, status, &code, &words));
            }
            if too_long(status, &code, &words) && room > SMALL {
                let held = all.iter().map(turns::Turn::weight).sum::<usize>();
                room = room.min(held) / 2;
                turns::fit(&mut all, room.max(SMALL));
                continue;
            }
            match status {
                400 | 422 if used.get() => {
                    echoes = false;
                    ECHOES.lock().retain(|echo| echo.model != id);
                }
                400 | 422 if !plain => plain = true,
                401 if account.plan.is_some() && !renewed => {
                    renewed = true;
                    signin::renew(&mut account, &self.state)?;
                }
                402 | 429 => {
                    let now = chrono::Utc::now().timestamp();
                    let soon = wait.map(|at| at - now).filter(|left| status == 429 && *left <= PATIENT);
                    if let Some(left) = soon.filter(|_| waited < TRIES) {
                        waited += 1;
                        if !pause(cancel, Duration::from_secs(left.max(1) as u64)) {
                            return Ok(GenerationStats::default());
                        }
                        continue;
                    }
                    let until = limits::rest(&id, wait);
                    let why = if status == 402 { explain(name, status, &code, "") } else { limit(until) };
                    return self.go_local(&why, asked, cancel, on_chunk);
                }
                408 | 500.. if tries < TRIES => {
                    tries += 1;
                    if !pause(cancel, Duration::from_millis(900 * u64::from(tries))) {
                        return Ok(GenerationStats::default());
                    }
                }
                _ => return Err(explain(name, status, &code, &words)),
            }
        }
    }
}
