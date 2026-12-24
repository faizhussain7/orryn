use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::agent::Wake;
use crate::llm::{self, ChatMsg, InferenceEngine};
use crate::models::{ModelId, ModelInfo};
use crate::reasoning;
use crate::state::SharedState;

const REDRAW: Duration = Duration::from_millis(80);
const LONGEST: usize = 24_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Waiting,
    Loading,
    Writing,
    Done,
    Stopped,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Side {
    pub model: ModelInfo,
    pub stage: Stage,
    pub text: String,
    pub speed: f32,
    pub first_word: Option<Duration>,
}

impl Side {
    pub fn new(model: ModelInfo) -> Self {
        Self {
            model,
            stage: Stage::Waiting,
            text: String::new(),
            speed: 0.0,
            first_word: None,
        }
    }

    pub fn answer(&self) -> &str {
        reasoning::answer(&self.text)
    }
}

#[derive(Default)]
struct Job {
    sides: Mutex<Vec<Side>>,
    stop: AtomicBool,
    done: AtomicBool,
    changed: AtomicBool,
}

impl Job {
    fn edit(&self, at: usize, wake: &Wake, change: impl FnOnce(&mut Side)) {
        change(&mut self.sides.lock()[at]);
        self.changed.store(true, Ordering::Release);
        wake();
    }
}

#[derive(Default)]
pub struct Compare {
    pub open: bool,
    pub asked: String,
    pub picks: [Option<ModelId>; 2],
    job: Option<Arc<Job>>,
}

impl Compare {
    pub fn pair(&self, mine: &[ModelInfo], active: Option<&ModelId>) -> Option<[ModelInfo; 2]> {
        let find = |id: Option<&ModelId>| id.and_then(|id| mine.iter().find(|model| &model.id == id));
        let one = find(self.picks[0].as_ref()).or_else(|| find(active)).or(mine.first())?;
        let two = find(self.picks[1].as_ref())
            .filter(|two| two.id != one.id)
            .or_else(|| mine.iter().find(|model| model.id != one.id))?;
        Some([one.clone(), two.clone()])
    }

    pub fn choose(&mut self, at: usize, id: ModelId, pair: &[ModelInfo; 2]) {
        self.picks = [Some(pair[0].id.clone()), Some(pair[1].id.clone())];
        if self.picks[1 - at].as_ref() == Some(&id) {
            self.picks.swap(0, 1);
        } else {
            self.picks[at] = Some(id);
        }
        self.clear();
    }

    pub fn sides(&self) -> Vec<Side> {
        self.job.as_ref().map(|job| job.sides.lock().clone()).unwrap_or_default()
    }

    pub fn running(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.done.load(Ordering::Acquire))
    }

    pub fn changed(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.changed.swap(false, Ordering::AcqRel))
    }

    pub fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear(&mut self) {
        self.stop();
        self.job = None;
        self.asked.clear();
    }

    pub fn show(&mut self, question: &str, sides: Vec<Side>) {
        self.asked = question.to_string();
        self.job = Some(Arc::new(Job {
            sides: Mutex::new(sides),
            done: AtomicBool::new(true),
            ..Job::default()
        }));
    }

    pub fn start(&mut self, question: &str, pair: [ModelInfo; 2], state: &SharedState, wake: Wake) {
        self.stop();
        self.picks = [Some(pair[0].id.clone()), Some(pair[1].id.clone())];
        self.asked = question.trim().to_string();
        let job = Arc::new(Job {
            sides: Mutex::new(pair.map(Side::new).to_vec()),
            ..Job::default()
        });
        self.job = Some(job.clone());
        let (question, state) = (self.asked.clone(), state.clone());
        let _ = std::thread::Builder::new().name("orryn-compare".into()).spawn(move || {
            let asking = llm::Demand::new();
            for at in 0..2 {
                answer(&job, at, &question, &state, &wake);
            }
            job.done.store(true, Ordering::Release);
            job.changed.store(true, Ordering::Release);
            drop(asking);
            wake();
            crate::agent::prepare(&state);
        });
    }
}

fn answer(job: &Job, at: usize, question: &str, state: &SharedState, wake: &Wake) {
    if job.stop.load(Ordering::Relaxed) {
        return job.edit(at, wake, |side| side.stage = Stage::Stopped);
    }
    job.edit(at, wake, |side| side.stage = Stage::Loading);
    let model = job.sides.lock()[at].model.clone();
    let engine = match llm::open_engine(state, &model) {
        Ok(engine) => engine,
        Err(problem) => return job.edit(at, wake, |side| side.stage = Stage::Failed(problem)),
    };
    write(job, at, question, engine.as_ref(), wake);
}

fn write(job: &Job, at: usize, question: &str, engine: &dyn InferenceEngine, wake: &Wake) {
    let started = Instant::now();
    let mut drawn = started;
    let mut text = String::new();
    let messages = [ChatMsg::User(question.to_string())];
    let result = engine.generate_stream(&messages, &[], "", &job.stop, &mut |chunk| {
        let first = text.is_empty();
        text.push_str(chunk);
        if first || drawn.elapsed() > REDRAW {
            drawn = Instant::now();
            job.edit(at, wake, |side| {
                side.stage = Stage::Writing;
                side.first_word.get_or_insert(started.elapsed());
                side.text.clone_from(&text);
            });
        }
        text.len() < LONGEST
    });
    let stopped = job.stop.load(Ordering::Relaxed);
    job.edit(at, wake, |side| {
        side.text = text;
        side.stage = match result {
            Err(problem) => Stage::Failed(problem),
            Ok(stats) => {
                side.speed = stats.tok_per_sec;
                if stopped { Stage::Stopped } else { Stage::Done }
            }
        };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::OrrynState;
    use parking_lot::RwLock;

    fn shelf() -> Vec<ModelInfo> {
        let state = OrrynState::ephemeral();
        state.catalog.iter().take(3).cloned().collect()
    }

    fn wait(compare: &Compare) {
        let started = Instant::now();
        while compare.running() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!compare.running());
    }

    #[test]
    fn two_different_models_are_always_put_side_by_side() {
        let mine = shelf();
        let mut compare = Compare::default();
        assert!(compare.pair(&mine[..1], None).is_none());
        let pair = compare.pair(&mine, Some(&mine[1].id)).unwrap();
        assert_eq!((&pair[0].id, &pair[1].id), (&mine[1].id, &mine[0].id));
        compare.choose(1, mine[1].id.clone(), &pair);
        let pair = compare.pair(&mine, None).unwrap();
        assert_eq!((&pair[0].id, &pair[1].id), (&mine[0].id, &mine[1].id));
    }

    #[test]
    fn both_models_get_the_same_question_and_nothing_else() {
        let state: SharedState = Arc::new(RwLock::new(OrrynState::ephemeral()));
        let script = llm::scripted::install(&state, &["<think>hm</think>One answer.", "Another answer."]);
        let mine = shelf();
        let mut compare = Compare::default();
        compare.start("  Why is the sky blue? ", [mine[0].clone(), mine[1].clone()], &state, Arc::new(|| {}));
        wait(&compare);
        let sides = compare.sides();
        assert_eq!(sides[0].answer(), "One answer.");
        assert_eq!(sides[1].answer(), "Another answer.");
        assert!(sides.iter().all(|side| side.stage == Stage::Done && side.first_word.is_some()));
        for at in 0..2 {
            let seen = script.script.seen(at);
            assert_eq!(seen.last_user(), "Why is the sky blue?");
            assert!(seen.tools.is_empty() && seen.context.is_empty());
        }
    }
}
