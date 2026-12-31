use super::*;
use crate::skills::limits::{Limits, Power, needs};

impl Worker {
    pub(super) fn heed(&self, skill: &str) {
        self.following.lock().insert(skill.to_string());
    }

    fn limits(&self, coming: Option<&str>) -> Vec<(String, Limits)> {
        let following = self.following.lock();
        let state = self.state.read();
        let all = &state.settings.skill_limits;
        let names = following.iter().map(String::as_str).chain(coming);
        names.filter_map(|name| Some((name.to_string(), all.get(name)?.clone()))).collect()
    }

    pub(super) fn closed(&self, power: Power) -> bool {
        self.limits(None).iter().any(|(_, limits)| power.off(limits))
    }

    pub(super) fn within(&self, call: &ToolCall, on_web: bool, coming: Option<&str>) -> bool {
        self.limits(coming).iter().all(|(_, limits)| !needs(call, on_web).iter().any(|power| power.off(limits)))
    }

    pub(super) fn beyond(&self, call: &ToolCall, on_web: bool) -> Option<String> {
        let needed = needs(call, on_web);
        let (skill, power, chosen) = self.limits(None).into_iter().find_map(|(skill, limits)| {
            let power = needed.iter().copied().find(|power| power.off(&limits))?;
            Some((skill, power, limits.contains(&power)))
        })?;
        let title = power.title();
        let step = AgentStep::finished(
            StepKind::Tool,
            format!("Not done. The skill {skill} may not do this"),
            Some(if chosen { format!("\"{title}\" is off for it") } else { "It could do what is off for this skill".into() }),
            false,
            None,
        );
        self.publish(|p| p.steps.push(step));
        let why = if chosen { format!("the user turned off \"{title}\" for it") } else { "it could do something that the user turned off for this skill".into() };
        Some(format!(
            "NOT DONE. This is not allowed while the skill \"{skill}\" is in use: {why}, in Settings, Skills. Do not look for another way to it. Go on without it, or say what the skill would need."
        ))
    }

    pub(super) fn forbids(&self, call: &ToolCall, on_web: bool) -> Option<String> {
        if self.barred(call) { Some(crate::house::BARRED.into()) } else { self.beyond(call, on_web) }
    }
}
