use super::{at, known, notebook};
use crate::bench;

const BYTES: u64 = 4 * 1024 * 1024;
const AROUND: usize = 2;
const SHOWN: usize = 900;
const ONLY_TEXT: &str = "Only plain text files can be changed in place. For another kind, make a new file or use the app it belongs to";

pub struct Change {
    pub path: String,
    pub text: String,
    pub around: String,
    pub times: usize,
    pub moved: bool,
}

fn clipped(text: &str, most: usize) -> String {
    let mut start: String = text.chars().take(most).collect();
    if start.len() < text.len() {
        start.push('…');
    }
    start
}

fn like_the_file(text: &str, part: &str) -> String {
    let plain = part.replace("\r\n", "\n");
    if text.contains("\r\n") { plain.replace('\n', "\r\n") } else { plain }
}

fn words(line: &str) -> Vec<String> {
    line.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn closest(text: &str, old: &str) -> Option<String> {
    let asked = old.lines().max_by_key(|line| words(line).len())?;
    let before = old.lines().position(|line| line == asked)?;
    let asked = words(asked);
    let lines: Vec<&str> = text.lines().collect();
    let score = |line: &str| {
        let held = words(line);
        asked.iter().filter(|word| held.contains(word)).count() * 100 / asked.len().max(held.len()).max(1)
    };
    let (at, best) = lines.iter().map(|line| score(line)).enumerate().rev().max_by_key(|(_, score)| *score)?;
    let from = at.saturating_sub(before);
    let until = (from + old.lines().count()).min(lines.len());
    (best >= 40).then(|| clipped(&lines[from..until].join("\n"), SHOWN))
}

pub fn swap(text: &str, old: &str, new: &str, all: bool) -> Result<(String, usize, usize), String> {
    let (old, new) = (like_the_file(text, old), like_the_file(text, new));
    if old.is_empty() {
        return Err("Give the exact text to replace in old".into());
    }
    if old == new {
        return Err("The old and the new text are the same, so there is nothing to change".into());
    }
    let Some(first) = text.find(&old) else {
        return Err(match closest(text, &old) {
            Some(near) => format!("That text is not in the file exactly like that. The closest place is:\n{near}\nSend old again exactly as it is in the file"),
            None => "That text is not in the file. Read the file first, then send old exactly as it is there".into(),
        });
    };
    let times = text.matches(&old).count();
    if times > 1 && !all {
        return Err(format!("That text is in the file {times} times. Send more of the text around the right one, or set all to change every one"));
    }
    let changed = if all { text.replace(&old, &new) } else { text.replacen(&old, &new, 1) };
    Ok((changed, first, times))
}

fn around(text: &str, at: usize, size: usize) -> String {
    let line = |at: usize| text[..at].matches('\n').count();
    let (first, last) = (line(at).saturating_sub(AROUND), line(at + size) + AROUND);
    let lines: Vec<&str> = text.lines().skip(first).take(last - first + 1).collect();
    clipped(&lines.join("\n"), SHOWN)
}

fn changed(path: String, text: &str, old: &str, new: &str, all: bool) -> Result<Change, String> {
    let (changed, at, times) = swap(text, old, new, all)?;
    let size = like_the_file(text, new).len();
    Ok(Change { path, around: around(&changed, at, size), text: changed, times, moved: false })
}

pub fn change(asked: &str, old: &str, new: &str, all: bool) -> Result<Change, String> {
    if let Some(paper) = bench::paper(asked) {
        let (path, text) = paper?;
        return changed(path, &text, old, new, all);
    }
    let (root, path) = at(asked, Some(false))?;
    let meta = std::fs::metadata(&path).map_err(|e| format!("Could not open that file: {e}"))?;
    if !meta.is_file() {
        return Err("That is a folder".into());
    }
    let shown = root.shown(&path);
    let moved = known::moved(&shown, &path);
    if notebook::is(&path) {
        let book = notebook::load(&path)?;
        let cells = changed(shown, &notebook::text(&book), old, new, all)?;
        return Ok(Change { text: notebook::with(book, &cells.text)?, moved, ..cells });
    }
    if meta.len() > BYTES {
        return Err("That file is too large to change in place".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read that file: {e}"))?;
    if bytes.contains(&0) || bytes.starts_with(b"%PDF") || bytes.starts_with(b"{\\rtf") {
        return Err(ONLY_TEXT.into());
    }
    let text = String::from_utf8(bytes).map_err(|_| ONLY_TEXT.to_string())?;
    changed(shown, &text, old, new, all).map(|change| Change { moved, ..change })
}

pub fn preview(old: &str, new: &str) -> String {
    const MOST: usize = 700;
    let side = |sign: &str, text: &str| -> String {
        clipped(text, MOST).lines().map(|line| format!("{sign} {line}\n")).collect()
    };
    format!("{}{}", side("-", old), side("+", new)).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "# Trip\n\nHotel: Artemide\nNights: 3\n\n# Food\n\nNights: 3\n";

    #[test]
    fn only_the_asked_part_changes() {
        let (text, at, times) = swap(NOTES, "Hotel: Artemide", "Hotel: Quirinale", false).unwrap();
        assert_eq!(text, NOTES.replace("Artemide", "Quirinale"));
        assert_eq!((at, times), (8, 1));
        assert!(around(&text, at, 16).contains("# Trip") && around(&text, at, 16).contains("Nights: 3"));
        let (text, _, times) = swap(NOTES, "Nights: 3", "Nights: 4", true).unwrap();
        assert_eq!((text.matches("Nights: 4").count(), times), (2, 2));
    }

    #[test]
    fn a_text_that_is_there_twice_or_not_at_all_is_told_and_nothing_changes() {
        assert!(swap(NOTES, "Nights: 3", "Nights: 4", false).unwrap_err().contains("2 times"));
        let near = swap(NOTES, "hotel - artemide", "x", false).unwrap_err();
        assert!(near.contains("Hotel: Artemide"), "{near}");
        assert!(swap(NOTES, "flight to Oslo", "x", false).unwrap_err().contains("not in the file"));
        assert!(swap(NOTES, "", "x", false).is_err());
        assert!(swap(NOTES, "# Trip", "# Trip", false).is_err());
    }

    #[test]
    fn a_file_from_windows_keeps_its_line_ends() {
        let text = "one\r\ntwo\r\nthree\r\n";
        let (changed, ..) = swap(text, "one\ntwo", "1\n2", false).unwrap();
        assert_eq!(changed, "1\r\n2\r\nthree\r\n");
        let (changed, ..) = swap("one\ntwo\n", "one\r\ntwo", "1\r\n2", false).unwrap();
        assert_eq!(changed, "1\n2\n");
    }

    #[test]
    fn the_question_shows_what_goes_and_what_comes() {
        assert_eq!(preview("a\nb", "c"), "- a\n- b\n+ c");
        assert_eq!(preview("a", ""), "- a");
    }
}
