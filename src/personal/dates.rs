use chrono::{Datelike, NaiveDate};

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const HIJRI: std::ops::RangeInclusive<i32> = 1350..=1520;
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2120;

pub fn plain_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            '०'..='९' => char::from(b'0' + (c as u32 - '०' as u32) as u8),
            _ => c,
        })
        .collect()
}

pub fn from_hijri(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    if !(1..=12).contains(&month) || !(1..=30).contains(&day) || !HIJRI.contains(&year) {
        return None;
    }
    let (year, month, day) = (i64::from(year), i64::from(month), i64::from(day));
    let months = (59 * (month - 1) + 1) / 2;
    let julian = day + months + (year - 1) * 354 + (3 + 11 * year) / 30 + 1_948_438;
    let from_common_era = julian - 1_721_425;
    NaiveDate::from_num_days_from_ce_opt(i32::try_from(from_common_era).ok()?)
}

fn dated(year: i32, month: u32, day: u32) -> Option<(NaiveDate, bool)> {
    if HIJRI.contains(&year) {
        return from_hijri(year, month, day).map(|date| (date, true));
    }
    YEARS.contains(&year).then(|| NaiveDate::from_ymd_opt(year, month, day))?.map(|date| (date, false))
}

fn month(word: &str) -> Option<u32> {
    let word = word.to_lowercase();
    let short: String = word.chars().take(3).collect();
    MONTHS.iter().position(|name| *name == short).map(|at| at as u32 + 1)
}

fn read(parts: &[&str]) -> Option<(NaiveDate, bool)> {
    let [first, middle, last] = parts else {
        return None;
    };
    let number = |text: &str| text.parse::<u32>().ok();
    if let Some(named) = month(middle).filter(|_| middle.chars().all(char::is_alphabetic)) {
        return dated(number(last)? as i32, named, number(first)?).filter(|_| last.len() == 4);
    }
    if let Some(named) = month(first).filter(|_| first.chars().all(char::is_alphabetic)) {
        return dated(number(last)? as i32, named, number(middle)?).filter(|_| last.len() == 4);
    }
    let (a, b, c) = (number(first)?, number(middle)?, number(last)?);
    match (first.len(), last.len()) {
        (4, 1..=2) => dated(a as i32, b, c),
        (1..=2, 4) if b > 12 => dated(c as i32, a, b),
        (1..=2, 4) => dated(c as i32, b, a),
        _ => None,
    }
}

pub fn found(text: &str) -> Vec<(NaiveDate, bool)> {
    let text = plain_digits(text);
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    let mut all = Vec::new();
    let mut at = 0;
    while at + 3 <= words.len() {
        match read(&words[at..at + 3]) {
            Some(date) => {
                all.push(date);
                at += 3;
            }
            None => at += 1,
        }
    }
    all
}

pub fn typed(text: &str) -> Option<NaiveDate> {
    match &found(text)[..] {
        [(date, _)] => Some(*date),
        _ => None,
    }
}

pub fn coming(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let near = |year: i32| typed(&format!("{} {year}", text.trim())).filter(|date| *date >= today);
    typed(text).or_else(|| near(today.year())).or_else(|| near(today.year() + 1))
}

pub fn shown(date: NaiveDate) -> String {
    format!("{} {}", date.format("%-d %b"), date.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_date_without_a_year_is_the_next_one() {
        let today = day(2026, 12, 30);
        assert_eq!(coming("31 December", today), Some(day(2026, 12, 31)));
        assert_eq!(coming("5 Jan", today), Some(day(2027, 1, 5)));
        assert_eq!(coming("5 Jan 2029", today), Some(day(2029, 1, 5)));
        assert_eq!(coming("5", today), None);
    }

    #[test]
    fn dates_are_read_the_way_people_and_cards_write_them() {
        for (text, wanted) in [
            ("2028-04-09", day(2028, 4, 9)),
            ("2028/4/9", day(2028, 4, 9)),
            ("09/04/2028", day(2028, 4, 9)),
            ("9.4.2028", day(2028, 4, 9)),
            ("04/19/2028", day(2028, 4, 19)),
            ("9 April 2028", day(2028, 4, 9)),
            ("09 APR 2028", day(2028, 4, 9)),
            ("Apr 9, 2028", day(2028, 4, 9)),
            ("٠٩/٠٤/٢٠٢٨", day(2028, 4, 9)),
            ("९/४/२०२८", day(2028, 4, 9)),
        ] {
            assert_eq!(typed(text), Some(wanted), "{text}");
            assert_eq!(typed(&shown(wanted)), Some(wanted));
        }
        for text in ["", "soon", "2028", "31/02/2028", "12345678", "1/2", "99/99/9999"] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn hijri_dates_become_ordinary_ones() {
        assert_eq!(from_hijri(1446, 1, 1), Some(day(2024, 7, 7)));
        assert_eq!(from_hijri(1400, 1, 1), Some(day(1979, 11, 20)));
        assert_eq!(found("الانتهاء ١٤٤٥/٠٩/٠١"), [(day(2024, 3, 10), true)]);
        assert_eq!(from_hijri(1447, 1, 1), Some(day(2025, 6, 26)));
    }

    #[test]
    fn every_date_in_a_text_is_found() {
        let text = "Born 01/02/1990 issued 2020-05-06 expires 6 May 2030";
        let all: Vec<NaiveDate> = found(text).into_iter().map(|(date, _)| date).collect();
        assert_eq!(all, [day(1990, 2, 1), day(2020, 5, 6), day(2030, 5, 6)]);
    }
}
