const MARKS: [(&str, &str); 3] = [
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

pub fn split(text: &str) -> Reply<'_> {
    let start = text.trim_start();
    for (open, close) in MARKS {
        if let Some(inner) = start.strip_prefix(open) {
            return match inner.split_once(close) {
                Some((thought, answer)) => Reply {
                    thought: thought.trim(),
                    answer: answer.trim_start(),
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
    fn an_unfinished_thought_is_not_an_answer() {
        let mut text = String::from("<think>still going");
        assert!(split(&text).thinking);
        assert_eq!(split(&text).answer, "");
        close(&mut text);
        assert!(!split(&text).thinking);
    }
}
