use chrono::{Datelike, NaiveDate};

use super::Sort;
use super::scan::Scan;

const SHORTEST: usize = 28;
const LIVES: i32 = 40;

struct Shape {
    number: (usize, usize),
    expires: (usize, usize),
}

const CARD: Shape = Shape { number: (0, 5), expires: (1, 8) };
const BOOK: Shape = Shape { number: (1, 0), expires: (1, 21) };

fn cleaned(line: &str) -> Option<String> {
    let line: String = line
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| if matches!(c, '«' | '≪') { vec!['<', '<'] } else { vec![c] })
        .map(|c| if matches!(c, '‹' | '＜' | 'く') { '<' } else { c.to_ascii_uppercase() })
        .collect();
    let fits = line.len() >= SHORTEST && line.contains('<') && line.chars().all(|c| c == '<' || c.is_ascii_uppercase() || c.is_ascii_digit());
    fits.then_some(line)
}

fn worth(c: char) -> u32 {
    match c {
        '0'..='9' => c as u32 - '0' as u32,
        'A'..='Z' => c as u32 - 'A' as u32 + 10,
        _ => 0,
    }
}

fn digit(c: char) -> char {
    match c {
        'O' | 'Q' | 'D' => '0',
        'I' | 'L' => '1',
        'Z' => '2',
        'S' => '5',
        'G' => '6',
        'B' => '8',
        _ => c,
    }
}

fn checked(text: &str, mark: char) -> bool {
    let sum: u32 = text.chars().zip([7, 3, 1].into_iter().cycle()).map(|(c, weight)| worth(c) * weight).sum();
    let mark = if mark == '<' { '0' } else { digit(mark) };
    mark.to_digit(10) == Some(sum % 10)
}

fn part(lines: &[String], (line, from): (usize, usize), long: usize) -> Option<(String, char)> {
    let line = lines.get(line)?;
    Some((line.get(from..from + long)?.to_string(), line[from + long..].chars().next()?))
}

fn number(lines: &[String], shape: &Shape) -> Option<(String, bool)> {
    let (text, mark) = part(lines, shape.number, 9)?;
    let sure = checked(&text, mark);
    let kept = text.trim_end_matches('<').replace('<', " ");
    (!kept.is_empty()).then_some((kept, sure))
}

fn expires(lines: &[String], shape: &Shape, today: NaiveDate) -> Option<NaiveDate> {
    let (text, mark) = part(lines, shape.expires, 6)?;
    let text: String = text.chars().map(digit).collect();
    if !checked(&text, mark) {
        return None;
    }
    let part = |at: usize| text.get(at..at + 2)?.parse::<u32>().ok();
    let year = today.year() / 100 * 100 + part(0)? as i32;
    let year = if year > today.year() + LIVES { year - 100 } else { year };
    NaiveDate::from_ymd_opt(year, part(2)?, part(4)?)
}

fn name(line: &str) -> String {
    let (last, first) = line.split_once("<<").unwrap_or((line, ""));
    let words = |text: &str| text.split('<').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let first = first.split("<<").next().unwrap_or_default();
    [words(first), words(last)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn read(text: &str, today: NaiveDate) -> Option<Scan> {
    let lines: Vec<String> = text.lines().filter_map(cleaned).collect();
    let start = lines.iter().position(|line| line.starts_with(['P', 'V', 'I', 'A', 'C']))?;
    let lines = &lines[start..];
    let kind = lines[0].chars().next()?;
    let card = matches!(kind, 'I' | 'A' | 'C') && lines.len() > 2 && lines[1].starts_with(|c: char| digit(c).is_ascii_digit());
    let (shape, named) = if card { (CARD, lines[2].as_str()) } else { (BOOK, lines[0].get(5..)?) };
    let number = number(lines, &shape);
    let expires = expires(lines, &shape, today);
    if number.is_none() && expires.is_none() {
        return None;
    }
    Some(Scan {
        sort: match kind {
            'P' => Some(Sort::Passport),
            'V' => Some(Sort::Visa),
            _ => None,
        },
        name: name(named),
        unsure: expires.is_none() || number.as_ref().is_none_or(|(_, sure)| !sure),
        number: number.map(|(text, _)| text).unwrap_or_default(),
        expires,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn sealed(text: &str) -> String {
        let mark = ('0'..='9').find(|mark| checked(text, *mark)).unwrap();
        format!("{text}{mark}")
    }

    fn book() -> (String, String) {
        let top = format!("{:<<44}", "P<UTOKHAN<<SARA<LINA");
        let low = format!("{}UTO{}F{}{:<<16}", sealed("X00000001"), sealed("900102"), sealed("310314"), "");
        (top, low)
    }

    #[test]
    fn the_check_digit_follows_the_rule() {
        assert!(checked("520727", '3'));
        assert!(checked("AB2134<<<", '5'));
        assert!(!checked("520727", '4'));
    }

    #[test]
    fn a_passport_is_read() {
        let (top, low) = book();
        let read = read(&format!("PASSPORT\nUtopia\n{top}\n{low}"), day(2026, 12, 30)).unwrap();
        assert_eq!((read.sort, read.name.as_str(), read.number.as_str()), (Some(Sort::Passport), "SARA LINA KHAN", "X00000001"));
        assert_eq!((read.expires, read.unsure), (Some(day(2031, 3, 14)), false));
    }

    #[test]
    fn a_card_is_read_with_spaces_and_letters_taken_for_digits() {
        let first = format!("{:<<30}", format!("I<UTO{}", sealed("D23145890")));
        let dates = format!("{}M{}UTO", sealed("740812"), sealed("300415").replace('0', "O"));
        let second = format!("{dates:<<30}");
        let third = format!("{:<<30}", "KHAN<<OMAR").replacen("<<", "«", 1);
        let read = read(&format!("{first}\n{} {}\n{third}", &second[..12], &second[12..]), day(2026, 12, 30)).unwrap();
        assert_eq!((read.sort, read.name.as_str(), read.number.as_str()), (None, "OMAR KHAN", "D23145890"));
        assert_eq!((read.expires, read.unsure), (Some(day(2030, 4, 15)), false));
    }

    #[test]
    fn a_misread_date_is_left_out_and_said() {
        let (top, low) = book();
        let wrong = low.replace("310314", "310374");
        let read = read(&format!("{top}\n{wrong}"), day(2026, 12, 30)).unwrap();
        assert_eq!((read.expires, read.unsure, read.number.as_str()), (None, true, "X00000001"));
        assert!(super::read("Just a letter\nwith < one sign", day(2026, 12, 30)).is_none());
    }
}
