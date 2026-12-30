use std::collections::BTreeSet;

fn plain(c: char) -> Option<char> {
    match c {
        'أ' | 'إ' | 'آ' | 'ٱ' => Some('ا'),
        'ة' => Some('ه'),
        'ى' | 'ی' => Some('ي'),
        'ک' => Some('ك'),
        'ـ' | '\u{64b}'..='\u{652}' | '\u{670}' => None,
        _ => Some(c),
    }
}

pub fn parts(text: &str) -> BTreeSet<String> {
    let lower: String = text.to_lowercase().chars().filter_map(plain).collect();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|part| part.chars().count() > 1).map(str::to_string).collect()
}

pub fn on(text: &str, known: &[String]) -> Option<String> {
    let there = parts(text);
    known
        .iter()
        .map(|name| (parts(name), name))
        .filter(|(name, _)| name.len() > 1 && name.is_subset(&there))
        .max_by_key(|(name, _)| name.len())
        .map(|(_, name)| name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_name_is_found_however_it_is_written() {
        let known = ["Sara Khan", "Sara Lina Khan", "أحمد عبد الله", "Omar"].map(String::from);
        for (text, found) in [
            ("Name: KHAN, SARA", Some("Sara Khan")),
            ("SARA  LINA\nKHAN", Some("Sara Lina Khan")),
            ("الاسم احمد عبد اللّٰه", Some("أحمد عبد الله")),
            ("Omar", None),
            ("Sarah Khan", None),
            ("", None),
        ] {
            assert_eq!(on(text, &known).as_deref(), found, "{text}");
        }
    }
}
