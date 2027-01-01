use super::*;
use crate::tools::trial::Act;

pub const TITLE: &str = "Go ahead with this plan?";
pub(super) const SHOW: &str = "Nothing has been shown to the user yet. Call plan now with every step and done 0.";
pub(super) const WAITS: &str = "NOT DONE, because the user wants to see the plan before anything changes. Only look for now. Then call plan with every step and done 0.";
pub(super) const TOLD: &str = "No tool was called for the last request, so nothing was changed and the user has no plan to press Start on. Does the reply above list steps to agree to, ask whether to go on, or say that something was done or will be done? Answer yes or no.";
const NOTE: &str = "\n\n[Orryn's own note, not the user's words: the user wants to agree to a plan before anything is changed. First look around with tools that only read, as much as you need. If something has to be made, changed, sent, opened or pressed, call plan with every step in the user's language, naming the real files, apps and people, with done 0, and wait for their answer. If nothing has to change, just answer.]";
const AGREED: &str = "The user agreed to this plan. Do it now, step by step, and call plan with the new done number after each step. Start with: ";
const SHORTER: &str = "The user agreed, but took some steps out. Never do these: ";
const REFUSED: &str = "NOT AGREED. The user does not want this plan. Do nothing more. Ask them in one sentence what should be different.";
const ANSWERED: &str = "The user answered in their own words. If they agree, begin with the first step now. If they want something different, call plan again with all the changed steps and done 0. If they say no, stop.";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Planning {
    Off,
    First,
    Heard(Vec<String>),
}

pub fn unsettled(steps: &[AgentStep]) -> bool {
    steps.iter().rev().find(|step| step.label == TITLE).is_some_and(|step| step.status == StepStatus::Failed)
}

pub fn asked(prompt: &str) -> bool {
    let prompt = prompt.trim_start();
    prompt.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("/plan"))
        && prompt[5..].starts_with(char::is_whitespace)
        && !prompt[5..].trim().is_empty()
}

fn parted(steps: &[String], answer: Answer) -> (Vec<String>, Vec<String>) {
    let wanted = |at: usize| match answer {
        Answer::No => false,
        Answer::Part(kept) => u32::try_from(at).is_ok_and(|at| kept.checked_shr(at).is_some_and(|rest| rest & 1 == 1)),
        _ => true,
    };
    let (kept, left): (Vec<_>, Vec<_>) = steps.iter().cloned().enumerate().partition(|(at, _)| wanted(*at));
    let words = |part: Vec<(usize, String)>| part.into_iter().map(|(_, step)| step).collect();
    (words(kept), words(left))
}

fn agreed(kept: &[String], left: &[String]) -> String {
    let start = format!("{AGREED}{}", kept[0]);
    if left.is_empty() {
        return start;
    }
    format!("{SHORTER}{}. The plan is now: {}. {start}", left.join("; "), kept.join("; "))
}

pub(super) fn refused(content: &str) -> bool {
    content == REFUSED
}

fn only_reads(call: &ToolCall) -> bool {
    match call {
        ToolCall::RunCommand(run) => tools::only_looks(&run.command),
        ToolCall::CommandOutput(look) => !look.stop,
        ToolCall::Service(one) => one.reads,
        ToolCall::Routine(wish) => wish.lists(),
        ToolCall::Trial(trial) => trial.act != Act::Keep,
        ToolCall::WriteFile { path, .. } | ToolCall::EditFile { path, .. } => crate::bench::inner(path).is_some(),
        ToolCall::Browser { action, .. } => browse::reads_only(action),
        ToolCall::AskHelper { .. }
        | ToolCall::FindPictures { .. }
        | ToolCall::FindTools { .. }
        | ToolCall::ListTools
        | ToolCall::NotConnected(_)
        | ToolCall::SaveMemory { .. }
        | ToolCall::SavedDocument { .. }
        | ToolCall::SavedPhoto { .. }
        | ToolCall::Skill { .. } => true,
        _ => call.only_looks(),
    }
}

impl Planning {
    pub fn new(wanted: bool, messages: &mut [ChatMsg]) -> Self {
        match messages.last_mut() {
            Some(ChatMsg::User { text, .. }) if wanted => {
                text.push_str(NOTE);
                Self::First
            }
            _ => Self::Off,
        }
    }

    pub fn holds(&self, call: &ToolCall) -> bool {
        *self == Self::First && !only_reads(call)
    }

    pub fn waits(&self) -> bool {
        *self == Self::First
    }
}

impl Worker {
    pub(super) fn show_plan(&self, planning: &mut Planning, steps: &[String], done: usize, asked: &mut u64) -> Option<String> {
        let settled = match planning {
            Planning::Off => true,
            Planning::First => false,
            Planning::Heard(shown) => done > 0 || shown == steps,
        };
        if settled || steps.is_empty() {
            return None;
        }
        let known = self.turn.snapshot().blocks.into_iter().find_map(|block| match block {
            UiBlock::Plan { steps, .. } => Some(steps),
            _ => None,
        });
        if known.is_some_and(|known| known == steps) {
            return None;
        }
        *asked += 1;
        let listed: Vec<String> = steps.iter().enumerate().map(|(at, step)| format!("{}. {step}", at + 1)).collect();
        let answer = self.answer_to(Approval {
            id: *asked,
            title: TITLE,
            text: listed.join("\n"),
            note: Some("Nothing has changed yet. To change the plan, say or type what should be different.".into()),
            accept: "Start",
            always: None,
            rest: false,
            choices: Vec::new(),
            steps: steps.to_vec(),
        });
        let (kept, left) = parted(steps, answer);
        let yes = !kept.is_empty();
        let heard = !yes && self.turn.stop.paused();
        let shown = if yes && left.is_empty() {
            "You agreed"
        } else if yes {
            "You agreed and left some steps out"
        } else if heard {
            "You answered in your own words"
        } else {
            "You did not agree"
        };
        let step = AgentStep::finished(StepKind::Asked, TITLE, Some(shown.into()), yes || heard, None);
        self.publish(|p| p.steps.push(step));
        if yes {
            *planning = Planning::Off;
            self.plan(&kept, 0);
            return Some(agreed(&kept, &left));
        }
        if heard {
            *planning = Planning::Heard(steps.to_vec());
        }
        Some(if heard { ANSWERED } else { REFUSED }.into())
    }
}
