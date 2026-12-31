pub struct Page {
    pub path: String,
    pub body: String,
    pub part: usize,
    pub parts: usize,
    pub cut: bool,
}

pub fn parts(text: &str, most: usize) -> Vec<&str> {
    let mut rest = text;
    let mut parts = Vec::new();
    while let Some((end, _)) = rest.char_indices().nth(most.max(1)) {
        let line = rest[..end].rfind('\n').map(|at| at + 1).filter(|at| at * 3 > end * 2);
        let (part, left) = rest.split_at(line.unwrap_or(end));
        parts.push(part);
        rest = left;
    }
    parts.push(rest);
    parts
}

pub fn chosen(text: &str, part: usize, most: usize) -> Result<(String, usize, usize), String> {
    let all = parts(text, most);
    let part = part.max(1);
    match all.get(part - 1) {
        Some(body) => Ok((body.to_string(), part, all.len())),
        None => Err(format!("There is no part {part}. The last one is part {}", all.len())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_comes_in_parts_that_end_with_a_line_and_lose_nothing() {
        let text: String = (0..900).map(|n| format!("Line {n} of the lease\n")).collect();
        let all = parts(&text, 1_000);
        assert!(all.len() > 10);
        assert_eq!(all.concat(), text);
        assert!(all.iter().all(|part| part.chars().count() <= 1_000 && part.ends_with('\n')));
        let (last, at, of) = chosen(&text, all.len(), 1_000).unwrap();
        assert!(last.contains("Line 899") && at == of);
        assert!(chosen(&text, all.len() + 1, 1_000).unwrap_err().contains(&all.len().to_string()));
    }

    #[test]
    fn a_text_without_lines_or_with_other_letters_is_cut_between_letters() {
        let text = "नमस्ते दुनिया ".repeat(200);
        let all = parts(&text, 150);
        assert_eq!(all.concat(), text);
        assert!(all.iter().all(|part| part.chars().count() <= 150));
        assert_eq!(parts("", 10), [""]);
        assert_eq!(chosen("short", 0, 10).unwrap(), ("short".into(), 1, 1));
    }
}
