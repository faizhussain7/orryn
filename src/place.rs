use std::path::Path;

use crate::personal::papers::KEPT;

const PHONE: &str = "Phone storage";
const HOME: &str = "Home";
const FOLDERS: usize = 4;
const LONGEST: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub within: String,
    pub folder: bool,
}

fn drive(text: &str) -> Option<(&str, &str)> {
    let (letter, rest) = text.split_once(':')?;
    (letter.len() == 1 && letter.chars().all(|c| c.is_ascii_alphabetic()) && rest.starts_with('\\'))
        .then_some((letter, rest))
}

fn below<'a>(text: &'a str, top: &str) -> Option<&'a str> {
    text.strip_prefix(top).filter(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn after_first(text: &str, mark: char) -> &str {
    text.trim_start_matches(mark).split_once(mark).map_or("", |(_, rest)| rest)
}

fn top(text: &str) -> Option<(String, &str, char)> {
    if let Some((letter, rest)) = drive(text) {
        return Some(match rest.strip_prefix("\\Users\\") {
            Some(inner) => (HOME.into(), after_first(inner, '\\'), '\\'),
            None => (format!("{letter}:"), rest, '\\'),
        });
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return Some((HOME.into(), rest, '/'));
    }
    if let Some(rest) = below(text, "/storage/emulated/0").or_else(|| below(text, "/sdcard")) {
        return Some((PHONE.into(), rest, '/'));
    }
    for (parent, name) in [("/Users/", Some(HOME)), ("/home/", Some(HOME)), ("/storage/", Some("SD card")), ("/Volumes/", None)] {
        if let Some(inner) = text.strip_prefix(parent) {
            let own = inner.split('/').next().unwrap_or(inner);
            return Some((name.unwrap_or(own).into(), after_first(inner, '/'), '/'));
        }
    }
    let rest = text.strip_prefix('/')?;
    let deep = rest.split('/').filter(|part| !part.is_empty()).count() > 1;
    (deep && !rest.starts_with('/')).then(|| (String::new(), rest, '/'))
}

fn told(top: &str, inner: &str, marks: &[char], ends: bool) -> Option<Place> {
    let parts: Vec<&str> = inner.split(marks).filter(|part| !part.is_empty()).collect();
    if parts.iter().any(|part| part.trim() != *part) {
        return None;
    }
    let Some((name, folders)) = parts.split_last() else {
        return (!top.is_empty()).then(|| Place { name: top.into(), within: String::new(), folder: true });
    };
    let mut all: Vec<&str> = Some(top).filter(|top| !top.is_empty()).into_iter().collect();
    all.extend(folders);
    if all.len() > FOLDERS {
        let last = all.split_off(all.len() - 2);
        all.truncate(1);
        all.push("…");
        all.extend(last);
    }
    Some(Place {
        name: (*name).to_string(),
        within: all.join(" › "),
        folder: ends || Path::new(name).extension().is_none(),
    })
}

pub fn of(text: &str) -> Option<Place> {
    let text = text.trim().trim_matches(['"', '`']);
    if text.len() > LONGEST || text.chars().any(char::is_control) {
        return None;
    }
    let (top, inner, mark) = top(text)?;
    told(&top, inner, &[mark], text.ends_with(mark))
}

pub fn named(path: &str) -> Place {
    let path = path.trim();
    if let Some((shelf, name)) = path.strip_prefix(KEPT).map(|name| (KEPT.trim_end_matches('/'), name)) {
        return Place { name: name.into(), within: shelf.into(), folder: false };
    }
    of(path).or_else(|| told("", path, &['/', '\\'], path.ends_with('/'))).unwrap_or_else(|| Place {
        name: path.into(),
        within: String::new(),
        folder: false,
    })
}

pub fn elsewhere(text: &str) -> bool {
    let text = text.trim();
    if drive(text).is_some() {
        return !cfg!(windows);
    }
    text.strip_prefix('/')
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|first| !first.is_empty() && !Path::new("/").join(first).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(text: &str) -> Option<(String, String, bool)> {
        of(text).map(|place| (place.name, place.within, place.folder))
    }

    fn is(name: &str, within: &str, folder: bool) -> Option<(String, String, bool)> {
        Some((name.into(), within.into(), folder))
    }

    #[test]
    fn a_path_is_told_as_a_name_and_a_short_folder() {
        for (path, want) in [
            ("/storage/emulated/0/Documents/Adobe Scan/SCAN_1.pdf", is("SCAN_1.pdf", "Phone storage › Documents › Adobe Scan", false)),
            ("/storage/emulated/0/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Documents/Sent/", is("Sent", "Phone storage › … › Media › WhatsApp Documents", true)),
            ("/sdcard/Download/a.zip", is("a.zip", "Phone storage › Download", false)),
            ("/storage/emulated/0", is("Phone storage", "", true)),
            ("/storage/12AB-34CD/Music/b.mp3", is("b.mp3", "SD card › Music", false)),
            ("/Users/sara/Desktop/trip.pdf", is("trip.pdf", "Home › Desktop", false)),
            ("~/Documents", is("Documents", "Home", true)),
            ("/home/sara/notes.md", is("notes.md", "Home", false)),
            ("C:\\Users\\sara\\Documents\\Bills\\may.xlsx", is("may.xlsx", "Home › Documents › Bills", false)),
            ("D:\\Films\\one.mkv", is("one.mkv", "D: › Films", false)),
            ("/Volumes/Backup/2026/a.txt", is("a.txt", "Backup › 2026", false)),
            ("/etc/hosts", is("hosts", "etc", true)),
        ] {
            assert_eq!(seen(path), want, "{path}");
        }
    }

    #[test]
    fn ordinary_words_are_not_a_path() {
        for text in ["", "/", "/5", "Paris", "and/or", "12 / month", "/ month / year", "//cdn.example.org/a.js", "https://a.org/b/c", "10:30", "a:\nb", "Note: C:"] {
            assert_eq!(of(text), None, "{text}");
        }
    }

    #[test]
    fn a_found_file_always_has_a_name() {
        let place = named("Download/Bills/may.pdf");
        assert_eq!((place.name.as_str(), place.within.as_str(), place.folder), ("may.pdf", "Download › Bills", false));
        assert_eq!(named("may.pdf").name, "may.pdf");
        assert_eq!(named("one / two").name, "one / two");
    }

    #[test]
    fn a_path_of_another_device_is_known() {
        let other = if cfg!(target_os = "android") { "/Users/sara/a.pdf" } else { "/storage/emulated/0/a.pdf" };
        assert!(elsewhere(other));
        assert!(!elsewhere("Documents/a.pdf"));
        assert!(!elsewhere(&std::env::temp_dir().join("a.pdf").to_string_lossy()));
        assert_eq!(elsewhere("C:\\Users\\sara\\a.pdf"), !cfg!(windows));
    }
}
