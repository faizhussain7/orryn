pub const MARKS: [(&str, &str); 3] = [
    ("<think>", "</think>"),
    ("<|channel>thought", "<channel|>"),
    (
        "<|channel|>analysis<|message|>",
        "<|channel|>final<|message|>",
    ),
];

pub struct Reply<'a> {
    pub thought: &'a str,
    pub answer: &'a str,
    pub thinking: bool,
}

fn last_close(text: &str) -> Option<(usize, usize)> {
    MARKS
        .iter()
        .filter_map(|(_, close)| text.rfind(close).map(|at| (at, close.len())))
        .max_by_key(|(at, _)| *at)
}

fn bare(thought: &str) -> &str {
    let thought = thought.trim();
    thought
        .strip_prefix("thought")
        .map_or(thought, str::trim_start)
}

pub fn split(text: &str) -> Reply<'_> {
    let start = text.trim_start();
    for (open, _) in MARKS {
        if let Some(inner) = start.strip_prefix(open) {
            return match last_close(inner) {
                Some((at, len)) => Reply {
                    thought: inner[..at].trim(),
                    answer: inner[at + len..].trim_start(),
                    thinking: false,
                },
                None => Reply {
                    thought: inner.trim(),
                    answer: "",
                    thinking: true,
                },
            };
        }
        if start.len() > 1 && open.starts_with(start) {
            return Reply {
                thought: "",
                answer: "",
                thinking: true,
            };
        }
    }
    if let Some((at, len)) = last_close(start) {
        return Reply {
            thought: bare(&start[..at]),
            answer: start[at + len..].trim_start(),
            thinking: false,
        };
    }
    Reply {
        thought: "",
        answer: text,
        thinking: false,
    }
}

pub fn answer(text: &str) -> &str {
    split(text).answer
}

pub fn close(text: &mut String) {
    if !split(text).thinking {
        return;
    }
    let start = text.trim_start();
    if let Some((_, close)) = MARKS.iter().find(|(open, _)| start.starts_with(open)) {
        text.push('\n');
        text.push_str(close);
        text.push_str("\n\n");
    }
}

#[cfg(test)]
mod tests {
    use super::{close, split};

    #[test]
    fn thought_and_answer_are_separated() {
        let reply = split("<think>\nadd them\n</think>\n\nFour.");
        assert_eq!(reply.thought, "add them");
        assert_eq!(reply.answer, "Four.");
        assert!(!reply.thinking);
    }

    #[test]
    fn a_thought_that_lost_its_opening_mark_is_still_a_thought() {
        let reply =
            split("thought\nI will present the links.<channel|>The coordinates are near London.");
        assert_eq!(reply.thought, "I will present the links.");
        assert_eq!(reply.answer, "The coordinates are near London.");
        let reply = split("Plan it first.</think>\n\nDone.");
        assert_eq!(reply.thought, "Plan it first.");
        assert_eq!(reply.answer, "Done.");
    }

    #[test]
    fn a_second_thought_without_its_opening_mark_is_not_shown_as_the_answer() {
        let reply = split(
            "<|channel>thought\nfirst<channel|>Searching.\nSince the user asked, I will present it.<channel|>The coordinates are near London.",
        );
        assert_eq!(reply.answer, "The coordinates are near London.");
        assert!(!reply.answer.contains("channel"));
    }

    #[test]
    fn plain_answers_are_left_alone() {
        let reply = split("Paris is the capital of France.");
        assert_eq!(reply.thought, "");
        assert_eq!(reply.answer, "Paris is the capital of France.");
    }

    #[test]
    fn an_unfinished_thought_is_not_an_answer() {
        let mut text = String::from("<think>still going");
        assert!(split(&text).thinking);
        assert_eq!(split(&text).answer, "");
        close(&mut text);
        assert!(!split(&text).thinking);
    }
}
