use std::path::Path;

const LARGEST: u64 = 2 * 1024 * 1024;
const WEIGHED: usize = 1_000_000;
const NEAR: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Same,
    Gone,
    New,
    Gap,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub mark: Mark,
    pub text: String,
}

fn line(mark: Mark, text: &str) -> Line {
    Line { mark, text: text.trim_end().to_string() }
}

fn middle<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(Mark, &'a str)> {
    let (rows, columns) = (old.len(), new.len());
    if rows * columns > WEIGHED {
        return old.iter().map(|text| (Mark::Gone, *text)).chain(new.iter().map(|text| (Mark::New, *text))).collect();
    }
    let wide = columns + 1;
    let mut best = vec![0u32; (rows + 1) * wide];
    for row in (0..rows).rev() {
        for column in (0..columns).rev() {
            best[row * wide + column] = if old[row] == new[column] {
                best[(row + 1) * wide + column + 1] + 1
            } else {
                best[(row + 1) * wide + column].max(best[row * wide + column + 1])
            };
        }
    }
    let (mut row, mut column, mut all) = (0, 0, Vec::new());
    while row < rows || column < columns {
        if row < rows && column < columns && old[row] == new[column] {
            all.push((Mark::Same, old[row]));
            (row, column) = (row + 1, column + 1);
        } else if column == columns || row < rows && best[(row + 1) * wide + column] >= best[row * wide + column + 1] {
            all.push((Mark::Gone, old[row]));
            row += 1;
        } else {
            all.push((Mark::New, new[column]));
            column += 1;
        }
    }
    all
}

pub fn between(old: &str, new: &str) -> Vec<Line> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let mut all: Vec<(Mark, &str)> = old[..start].iter().map(|text| (Mark::Same, *text)).collect();
    all.extend(middle(&old[start..old.len() - end], &new[start..new.len() - end]));
    all.extend(old[old.len() - end..].iter().map(|text| (Mark::Same, *text)));
    let differs = |at: usize| all[at.saturating_sub(NEAR)..(at + NEAR + 1).min(all.len())].iter().any(|(mark, _)| *mark != Mark::Same);
    let mut shown: Vec<Line> = Vec::new();
    for (at, (mark, text)) in all.iter().enumerate() {
        if differs(at) {
            shown.push(line(*mark, text));
        } else if shown.last().is_some_and(|last| last.mark != Mark::Gap) {
            shown.push(line(Mark::Gap, ""));
        }
    }
    if shown.last().is_some_and(|last| last.mark == Mark::Gap) {
        shown.pop();
    }
    shown
}

fn text(path: &Path) -> Option<String> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Some(String::new());
    };
    let bytes = (meta.is_file() && meta.len() <= LARGEST).then(|| std::fs::read(path).ok()).flatten()?;
    String::from_utf8(bytes).ok().filter(|text| !text.contains('\0'))
}

pub fn files(old: &Path, new: &Path) -> Option<Vec<Line>> {
    Some(between(&text(old)?, &text(new)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(old: &str, new: &str) -> String {
        let sign = |mark| match mark {
            Mark::Same => " ",
            Mark::Gone => "-",
            Mark::New => "+",
            Mark::Gap => "~",
        };
        between(old, new).iter().map(|line| format!("{}{}", sign(line.mark), line.text)).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn only_what_differs_is_shown_with_the_line_beside_it() {
        assert_eq!(told("a\nb\nc\nd\ne\nf\ng", "a\nb\nC\nd\ne\nf\ng\nh"), " b\n-c\n+C\n d\n~\n g\n+h");
        assert_eq!(told("a\nb", "a\nb"), "");
        assert_eq!(told("", "one\ntwo"), "+one\n+two");
        assert_eq!(told("one\ntwo", ""), "-one\n-two");
    }

    #[test]
    fn a_picture_has_no_lines_and_a_missing_file_counts_as_empty() {
        let folder = crate::testutil::TempDir::new();
        let (old, new, picture) = (folder.path().join("old"), folder.path().join("new"), folder.path().join("p"));
        std::fs::write(&new, "hello").unwrap();
        std::fs::write(&picture, [0u8, 159, 146, 150]).unwrap();
        assert_eq!(files(&old, &new).unwrap().len(), 1);
        assert!(files(&picture, &new).is_none());
    }
}
