use super::template::Thoughts;

const OPEN: &str = "<think>\n";
const CLOSE: &str = "\n</think>\n\n";

#[derive(PartialEq)]
enum At {
    Start,
    Thought,
    Answer,
}

pub struct Follow<'a> {
    marks: &'a Thoughts,
    at: At,
    held: String,
    strays: Vec<String>,
}

impl<'a> Follow<'a> {
    pub fn new(marks: &'a Thoughts, strays: Vec<String>) -> Self {
        Self {
            marks,
            at: At::Start,
            held: String::new(),
            strays,
        }
    }

    fn plain(&self, text: &str) -> String {
        self.strays
            .iter()
            .fold(text.to_string(), |text, stray| text.replace(stray, ""))
    }

    pub fn begin_thinking(&mut self) -> &'static str {
        self.at = At::Thought;
        OPEN
    }

    pub fn thinking(&self) -> bool {
        self.at == At::Thought
    }

    pub fn push(&mut self, text: &str) -> String {
        self.held.push_str(text);
        let mut out = String::new();
        loop {
            let (mark, shown, next) = match self.at {
                At::Start => {
                    let start = self.held.trim_start();
                    if start.is_empty() || self.marks.open.starts_with(start) && start != self.marks.open {
                        return out;
                    }
                    if !start.starts_with(&self.marks.open) {
                        self.held = start.to_string();
                        self.at = At::Answer;
                        continue;
                    }
                    (&self.marks.open, OPEN, At::Thought)
                }
                At::Thought => (&self.marks.close, CLOSE, At::Answer),
                At::Answer => {
                    let close = self.held.find(&self.marks.close);
                    match self.held.find(&self.marks.open) {
                        Some(open) if close.is_none_or(|close| open < close) => {
                            (&self.marks.open, OPEN, At::Thought)
                        }
                        _ => (&self.marks.close, CLOSE, At::Answer),
                    }
                }
            };
            let Some(at) = self.held.find(mark.as_str()) else {
                let keep = [&self.marks.open, &self.marks.close]
                    .map(|mark| unfinished(&self.held, mark))
                    .into_iter()
                    .max()
                    .unwrap_or(0);
                let rest = self.held.split_off(self.held.len() - keep);
                let ready = std::mem::replace(&mut self.held, rest);
                out.push_str(&self.plain(&ready));
                return out;
            };
            if self.at != At::Start {
                out.push_str(&self.plain(&self.held[..at]));
            }
            out.push_str(shown);
            let rest = self.held[at + mark.len()..].trim_start_matches('\n').to_string();
            self.held = rest;
            self.at = next;
        }
    }

    pub fn finish(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        self.plain(&held)
    }
}

fn unfinished(text: &str, mark: &str) -> usize {
    (1..mark.len())
        .rev()
        .filter(|len| mark.is_char_boundary(*len))
        .find(|len| text.ends_with(&mark[..*len]))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reasoning::split;

    fn channel() -> Thoughts {
        Thoughts {
            open: "<|channel>thought".into(),
            close: "<channel|>".into(),
            leave: "\n<channel|>".into(),
        }
    }

    fn told(marks: &Thoughts, opened: bool, pieces: &[&str]) -> String {
        let strays = ["<|channel>", "<channel|>"].map(String::from).into();
        let mut follow = Follow::new(marks, strays);
        let mut out = String::new();
        if opened {
            out.push_str(follow.begin_thinking());
        }
        for piece in pieces {
            out.push_str(&follow.push(piece));
        }
        out.push_str(&follow.finish());
        out
    }

    #[test]
    fn marks_split_over_many_pieces_are_found() {
        let whole = "<|channel>thought\nAdd them.\n<channel|>Four.";
        let pieces: Vec<String> = whole.chars().map(String::from).collect();
        let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
        let text = told(&channel(), false, &pieces);
        assert_eq!(split(&text).thought, "Add them.");
        assert_eq!(split(&text).answer, "Four.");
    }

    #[test]
    fn a_thought_opened_by_the_prompt_never_leaks_its_closing_mark() {
        let text = told(&channel(), true, &["Look it", " up.", "<channel|>", "It is noon."]);
        assert_eq!(split(&text).thought, "Look it up.");
        assert_eq!(split(&text).answer, "It is noon.");
        assert!(!text.contains("channel"));
    }

    #[test]
    fn a_stray_closing_mark_is_never_shown() {
        let text = told(&channel(), false, &["I will look.", "<channel|>", "Noon."]);
        assert_eq!(split(&text).answer, "Noon.");
    }

    #[test]
    fn a_mark_that_opens_no_thought_is_never_shown() {
        for pieces in [
            &["<|channel>", "bash", "\nls -a"][..],
            &["Sure. ", "<|channel>", "bash", "\nls -a"],
            &["<|channel>"],
        ] {
            let text = told(&channel(), false, pieces);
            assert!(!text.contains("channel"), "{text}");
        }
    }

    #[test]
    fn a_plain_answer_is_left_alone() {
        let marks = Thoughts::default();
        assert_eq!(told(&marks, false, &["\n", "a < b", " and ", "<th", "> done"]), "a < b and <th> done");
    }

    #[test]
    fn an_unfinished_thought_is_still_a_thought() {
        let marks = Thoughts::default();
        let mut follow = Follow::new(&marks, Vec::new());
        let text = follow.push("<think>") + &follow.push("\nstill going");
        assert!(follow.thinking());
        assert!(split(&text).thinking);
    }
}
