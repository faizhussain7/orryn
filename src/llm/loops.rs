const LONGEST_UNIT: usize = 240;
const FEWEST_TURNS: usize = 6;
const LONG_ENOUGH: usize = 600;
const LONG_ENOUGH_IN_A_PAGE: usize = 2400;

pub fn wandering(thought: &str) -> bool {
    if thought.len() < 1200 {
        return false;
    }
    let from = (thought.len() - 100..thought.len())
        .find(|at| thought.is_char_boundary(*at))
        .unwrap_or(0);
    thought.matches(&thought[from..]).count() >= 4
}

fn tail(text: &str, enough: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    (1..=LONGEST_UNIT.min(bytes.len() / FEWEST_TURNS)).find_map(|unit| {
        let same = bytes
            .iter()
            .rev()
            .zip(bytes[..bytes.len() - unit].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let run = same + unit;
        (run >= enough.max(unit * FEWEST_TURNS)).then_some((run, unit))
    })
}

pub fn stuck(answer: &str, page: bool) -> bool {
    let enough = if page { LONG_ENOUGH_IN_A_PAGE } else { LONG_ENOUGH };
    answer.len() >= enough && tail(answer, enough).is_some()
}

pub fn trim(answer: &mut String) {
    let Some((run, unit)) = tail(answer, LONG_ENOUGH) else {
        return;
    };
    let end = (answer.len() - run + unit..answer.len())
        .find(|at| answer.is_char_boundary(*at))
        .unwrap_or(answer.len());
    answer.truncate(end);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thought_that_repeats_itself_is_caught() {
        let said =
            "We will also need to handle the case when the user clicks reset: we'll set left=0.\n";
        assert!(wandering(&said.repeat(30)));
        let varied: String = (0..60)
            .map(|n| format!("Step {n} does something different here.\n"))
            .collect();
        assert!(!wandering(&varied));
    }

    #[test]
    fn an_answer_stuck_on_a_phrase_is_stopped_and_cut_back() {
        for unit in ["-p-is-thumb-2-220-24-12-12", "ha ", "नमस्ते दुनिया। ", "The answer is yes.\n"] {
            let mut answer = format!("Here are the sizes: {}", unit.repeat(400));
            assert!(stuck(&answer, false), "{unit}");
            trim(&mut answer);
            assert!(answer.starts_with("Here are the sizes: "), "{unit}");
            assert!(answer.len() <= 20 + unit.len() * 2, "{unit}: {}", answer.len());
        }
    }

    #[test]
    fn ordinary_long_answers_are_never_stopped() {
        let table: String = (0..80)
            .map(|n| format!("| Row {n} | {} | yes |\n", n * 7))
            .collect();
        let code: String = (0..80).map(|n| format!("    values[{n}] = 0;\n")).collect();
        let rule = format!("Title\n{}\nBody", "-".repeat(120));
        for answer in [table, code, rule] {
            assert!(!stuck(&answer, false));
        }
        assert!(!stuck(&"0, ".repeat(300), true), "a page may hold a short run of zeros");
    }
}
