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
const STEMS: &[&str] = &[
    "analy",
    "calculat",
    "compar",
    "debug",
    "deriv",
    "design",
    "evaluat",
    "examin",
    "explain",
    "implement",
    "investigat",
    "optimi",
    "reason",
    "recommend",
    "research",
    "review",
    "solv",
    "summar",
    "troubleshoot",
];
const CORRECTIONS: &[&str] = &["again", "instead", "not", "dont", "still", "wrong"];
const LONG: usize = 60;
const WORTH: usize = 9;
const PAGE_THOUGHT: usize = 1200;
const BRIEF: usize = if cfg!(target_os = "android") {
    160
} else {
    600
};

/// The most a hard question gets when the user set no limit of their own.
const DEEP: usize = if cfg!(target_os = "android") {
    1024
} else {
    4096
};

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

    pub fn effort(self, prompt: &str, page: bool, attachment: bool, limit: usize) -> Option<usize> {
        match self {
            Self::On => Some(limit),
            Self::Off => None,
            Self::Auto if page => Some(match limit {
                0 => PAGE_THOUGHT,
                limit => limit.min(PAGE_THOUGHT),
            }),
            Self::Auto if attachment || hard(prompt) => Some(match limit {
                0 => DEEP,
                limit => limit,
            }),
            Self::Auto if worth(prompt) => Some(match limit {
                0 => BRIEF,
                limit => limit.min(BRIEF),
            }),
            Self::Auto => None,
        }
    }
}

fn worth(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    words.len() >= WORTH
        || words.first() == Some(&"how") && words.len() > 3
        || words.len() > 2 && words.iter().any(|word| CORRECTIONS.contains(word))
        || crate::tools::about_device(prompt)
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
        || words
            .iter()
            .any(|word| HARD.contains(word) || STEMS.iter().any(|stem| word.starts_with(stem)))
        || lower.contains("break down")
        || lower.contains("step by step")
        || lower.contains("how many") && words.len() > 12
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_saves_thinking_for_hard_questions() {
        let auto = |prompt| Thinking::Auto.effort(prompt, false, false, 0);
        assert_eq!(auto("HI"), None);
        assert_eq!(auto("what is the capital of France"), None);
        assert_eq!(auto("what is 17 * 23"), Some(DEEP));
        assert_eq!(auto("why does this loop never end"), Some(DEEP));
        assert_eq!(
            auto("tell me what files are in my downloads folder"),
            Some(BRIEF)
        );
        assert_eq!(
            Thinking::Auto.effort("make a game", true, false, 512),
            Some(512)
        );
        assert_eq!(Thinking::On.effort("hi", false, false, 0), Some(0));
        assert_eq!(Thinking::Off.effort("prove it", true, true, 0), None);
    }
}
