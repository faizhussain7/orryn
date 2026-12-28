use super::*;

pub(super) const NEW_WORDS: &str = "NOT DONE, because the user said something new before this step. Read what they said, then decide what to do next.";
const STEER: &str = "\n\n[Orryn's own note, not the user's words: the user said this while you were working, so it comes before what you had planned. What is done stays done unless they want it changed. Go on with the task the way they want it now, or stop if they ask for that, and say at the end what was done.]";

#[derive(Clone, Debug, Default)]
pub struct Stop {
    over: Arc<AtomicBool>,
    now: Arc<AtomicBool>,
}

impl Stop {
    pub fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
        self.now.store(true, Ordering::SeqCst);
    }

    pub fn over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    pub fn now(&self) -> bool {
        self.now.load(Ordering::SeqCst)
    }

    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.over, &other.over)
    }

    pub(super) fn paused(&self) -> bool {
        self.now() && !self.over()
    }

    pub(super) fn moment(&self) -> &AtomicBool {
        &self.now
    }

    pub(super) fn whole(&self) -> &AtomicBool {
        &self.over
    }

    fn pause(&self) {
        self.now.store(true, Ordering::SeqCst);
    }

    fn go_on(&self) {
        self.now.store(false, Ordering::SeqCst);
        if self.over() {
            self.now.store(true, Ordering::SeqCst);
        }
    }
}

#[derive(Default)]
pub(super) struct Ears {
    waiting: Vec<String>,
    open: bool,
    shut: bool,
}

fn waits(step: &AgentStep) -> bool {
    step.kind == StepKind::Said && step.status == StepStatus::Running
}

pub fn said(steps: &[AgentStep]) -> Vec<&str> {
    steps.iter().filter(|step| step.kind == StepKind::Said).map(|step| step.label.as_str()).collect()
}

pub(super) fn steering(words: &str) -> String {
    format!("{words}{STEER}")
}

impl Turn {
    pub fn shown(&self) -> bool {
        screen::show::works(&self.stop)
    }

    pub fn tell(&self, words: &str) -> bool {
        let words = words.trim();
        {
            let mut ears = self.ears.lock();
            if words.is_empty() || ears.shut || self.cancelled() {
                return false;
            }
            ears.waiting.push(words.to_string());
            self.progress.lock().steps.push(AgentStep::running(StepKind::Said, words, None));
            if ears.open {
                self.stop.pause();
            }
        }
        self.answer.changed.notify_all();
        screen::show::told(&self.stop, words);
        true
    }
}

impl Worker {
    pub(super) fn listen(&self) {
        let mut ears = self.turn.ears.lock();
        ears.open = true;
        if !ears.waiting.is_empty() {
            self.turn.stop.pause();
        }
    }

    pub(super) fn hear(&self) -> Option<String> {
        let words = {
            let mut ears = self.turn.ears.lock();
            if !ears.open || ears.waiting.is_empty() {
                return None;
            }
            self.turn.stop.go_on();
            self.publish(|p| {
                p.steps.iter_mut().filter(|step| waits(step)).for_each(|step| step.status = StepStatus::Done);
            });
            std::mem::take(&mut ears.waiting)
        };
        self.checkpoint();
        Some(words.join("\n"))
    }

    pub(super) fn end(&self, result: Option<Result<GenerationStats, String>>) {
        let mut ears = self.turn.ears.lock();
        ears.shut = true;
        let unheard = std::mem::take(&mut ears.waiting);
        self.publish(|p| {
            p.steps.retain(|step| !waits(step));
            p.unheard = unheard;
            p.finished = Some(result);
        });
    }

    pub(super) fn skipped(&self) -> ToolOutput {
        if self.turn.stop.paused() {
            return ToolOutput {
                llm_context: NEW_WORDS.into(),
                ..tools::plain_output(tools::SKIPPED, false, "You said something new first.".into())
            };
        }
        tools::skipped()
    }

    pub(super) fn no(&self, reason: &'static str) -> &'static str {
        if self.turn.stop.paused() { NEW_WORDS } else { reason }
    }
}
