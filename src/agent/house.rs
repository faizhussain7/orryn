use super::*;
use crate::house::House;

impl Worker {
    pub(super) fn house(&self) -> House {
        self.state.read().settings.house.clone()
    }

    pub(super) fn barred(&self, call: &ToolCall) -> bool {
        let barred = self.house().on(call) == Some(false);
        if barred {
            let about = call.step_label().trim_end_matches('…').to_string();
            let step = AgentStep::finished(StepKind::Tool, "Not done, because of your rule", Some(about), false, None);
            self.publish(|p| p.steps.push(step));
        }
        barred
    }
}
