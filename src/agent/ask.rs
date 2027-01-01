use super::*;

const MOST: usize = 3;
const DECIDE: &str = "The user leaves it to you. Pick the best one yourself, say which in your answer, and go on.";
const ENOUGH: &str = "NOT ASKED, because this reply has asked enough questions. Decide yourself from what you know, and say in the answer what you assumed.";
const OWN_WORDS: &str = "The user answered in their own words instead. Read what they said and go on with that.";

impl Worker {
    pub(super) fn ask_user(&self, question: &str, choices: &[String], asked: &mut u64) -> String {
        let done = self.turn.snapshot().steps.iter().filter(|step| step.kind == StepKind::Asked && step.label != first::TITLE).count();
        if done >= MOST {
            return ENOUGH.into();
        }
        *asked += 1;
        let answer = self.answer_to(Approval::question(*asked, question, choices));
        let picked = match answer {
            Answer::Pick(at) => choices.get(usize::from(at)).cloned(),
            _ => None,
        };
        let (shown, told) = match (&picked, answer) {
            (Some(choice), _) => (choice.clone(), format!("The user chose: {choice}")),
            (None, Answer::No) if self.turn.stop.paused() => ("Answered in your own words".into(), OWN_WORDS.into()),
            (None, Answer::No) => ("Not answered".into(), "The user did not answer.".to_string()),
            _ => ("You left it to Orryn".into(), DECIDE.into()),
        };
        let step = AgentStep { choices: choices.to_vec(), ..AgentStep::finished(StepKind::Asked, question, Some(shown), true, None) };
        self.publish(|p| p.steps.push(step));
        told
    }
}
