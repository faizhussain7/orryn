use super::*;
use crate::tools::trial::Act;

pub const TITLE: &str = "Go ahead with this plan?";
pub(super) const SHOW: &str = "Nothing has been shown to the user yet. Call plan now with every step and done 0.";
pub(super) const WAITS: &str = "NOT DONE, because the user wants to see the plan before anything changes. Only look for now. Then call plan with every step and done 0.";
const NOTE: &str = "\n\n[Orryn's own note, not the user's words: the user wants to agree to a plan before anything is changed. First look around with tools that only read, as much as you need. If something has to be made, changed, sent, opened or pressed, call plan with every step in the user's language, naming the real files, apps and people, with done 0, and wait for their answer. If nothing has to change, just answer.]";
const AGREED: &str = "The user agreed to this plan. Do it now, step by step, and call plan with the new done number after each step. Start with: ";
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
        let yes = self.allowed(Approval {
            id: *asked,
            title: TITLE,
            text: listed.join("\n"),
            note: Some("Nothing has changed yet. To change the plan, say or type what should be different.".into()),
            accept: "Start",
            always: None,
            rest: false,
            choices: Vec::new(),
        });
        let heard = !yes && self.turn.stop.paused();
        let shown = if yes {
            "You agreed"
        } else if heard {
            "You answered in your own words"
        } else {
            "You did not agree"
        };
        let step = AgentStep::finished(StepKind::Asked, TITLE, Some(shown.into()), yes || heard, None);
        self.publish(|p| p.steps.push(step));
        if yes {
            *planning = Planning::Off;
            self.plan(steps, 0);
            return Some(format!("{AGREED}{}", steps[0]));
        }
        if heard {
            *planning = Planning::Heard(steps.to_vec());
        }
        Some(if heard { ANSWERED } else { REFUSED }.into())
    }
}
