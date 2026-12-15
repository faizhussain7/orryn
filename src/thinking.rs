use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Thinking {
    #[default]
    Auto,
    On,
    Off,
}

const HARD: &[&str] = &[
    "algorithm",
    "analyse",
    "analyze",
    "argue",
    "bug",
    "calculate",
    "code",
    "compare",
    "cons",
    "debug",
    "decide",
    "derive",
    "diagnose",
    "difference",
    "equation",
    "error",
    "estimate",
    "evaluate",
    "explain",
    "function",
    "integral",
    "logic",
    "math",
    "maths",
    "optimise",
    "optimize",
    "plan",
    "probability",
    "proof",
    "prove",
    "puzzle",
    "python",
    "reason",
    "riddle",
    "rust",
    "javascript",
    "java",
    "kotlin",
    "refactor",
    "schedule",
    "script",
    "solve",
    "sql",
    "strategy",
    "why",
];
const LONG: usize = 60;

impl Thinking {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::On,
            Self::On => Self::Off,
            Self::Off => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::On => "On",
            Self::Off => "Off",
        }
    }

    pub fn wanted(self, prompt: &str, page: bool, attachment: bool) -> bool {
        match self {
            Self::On => true,
            Self::Off => false,
            Self::Auto => page || attachment || hard(prompt),
        }
    }
}

fn hard(prompt: &str) -> bool {
    if prompt.contains("```") {
        return true;
    }
    let lower = prompt.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let numbers = words
        .iter()
        .filter(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .count();
    let sum = numbers >= 2
        && (lower.contains(['+', '*', '/', '=', '^', '%', '×', '÷'])
            || lower.contains("how many")
            || lower.contains("how much"));
    sum || words.len() > LONG
        || words.iter().any(|word| HARD.contains(word))
        || lower.contains("step by step")
        || lower.contains("how many") && words.len() > 12
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_saves_thinking_for_hard_questions() {
        let auto = |prompt| Thinking::Auto.wanted(prompt, false, false);
        assert!(!auto("HI"));
        assert!(!auto("what is the capital of France"));
        assert!(auto("what is 17 * 23"));
        assert!(auto("why does this loop never end"));
        assert!(Thinking::Auto.wanted("make a game", true, false));
        assert!(Thinking::On.wanted("hi", false, false));
        assert!(!Thinking::Off.wanted("prove it", true, true));
    }
}
