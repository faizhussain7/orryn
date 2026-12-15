use std::io::Read;
use std::path::Path;

use calamine::Reader;

const STREAM_BYTES: u64 = 60 * 1024 * 1024;
const HIGH: [char; 32] = [
    '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
];
const HIDDEN: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "header",
    "footer",
    "themedata",
    "listtable",
    "listoverridetable",
    "datastore",
    "latentstyles",
];
const DAMAGED: &str = "That document is damaged and could not be read";

type Compound = cfb::CompoundFile<std::fs::File>;

fn western(byte: u8) -> char {
    match byte {
        0x80..=0x9F => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn stream(file: &mut Compound, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    file.open_stream(name)
        .and_then(|from| from.take(STREAM_BYTES).read_to_end(&mut bytes))
        .map_err(|_| DAMAGED.to_string())?;
    Ok(bytes)
}

fn compound(path: &Path) -> Result<Compound, String> {
    cfb::open(path).map_err(|e| format!("That document could not be opened: {e}"))
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(pair.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?) as usize)
}

fn wide(bytes: &[u8]) -> String {
    let units: Vec<u16> = (0..bytes.len() / 2)
        .filter_map(|at| short(bytes, at * 2))
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn word(path: &Path, _: usize) -> Result<String, String> {
    let mut file = compound(path)?;
    let body = stream(&mut file, "/WordDocument")?;
    let flags = short(&body, 0x0A).ok_or(DAMAGED)?;
    if flags & 0x0100 != 0 {
        return Err("That document has a password. Remove it and attach the file again".into());
    }
    let table = if flags & 0x0200 != 0 {
        "/1Table"
    } else {
        "/0Table"
    };
    let table = stream(&mut file, table)?;
    let raw = pieces(&body, &table).ok_or(DAMAGED)?;
    let mut text = String::with_capacity(raw.len());
    let mut codes = 0usize;
    for c in raw.chars() {
        match c {
            '\u{13}' => codes += 1,
            '\u{14}' | '\u{15}' => codes = codes.saturating_sub(1),
            _ if codes > 0 => {}
            '\r' | '\u{0B}' | '\u{0C}' => text.push('\n'),
            '\u{07}' => text.push_str(" | "),
            '\t' => text.push('\t'),
            c if c.is_control() => {}
            c => text.push(c),
        }
    }
    Ok(text)
}

fn pieces(body: &[u8], table: &[u8]) -> Option<String> {
    let start = long(body, 0x01A2)?;
    let size = long(body, 0x01A6)?;
    let list = table.get(start..start.checked_add(size)?)?;
    let mut at = 0;
    while *list.get(at)? == 1 {
        at += 3 + usize::from(short(list, at + 1)?);
    }
    if *list.get(at)? != 2 {
        return None;
    }
    let size = long(list, at + 1)?;
    let list = list.get(at + 5..(at + 5).checked_add(size)?)?;
    let count = size.checked_sub(4)? / 12;
    let mut text = String::new();
    for piece in 0..count {
        let length = long(list, (piece + 1) * 4)?.checked_sub(long(list, piece * 4)?)?;
        let place = long(list, (count + 1) * 4 + piece * 8 + 2)?;
        let offset = place & 0x3FFF_FFFF;
        if place & 0x4000_0000 != 0 {
            let offset = offset / 2;
            let bytes = body.get(offset..offset.checked_add(length)?)?;
            text.extend(bytes.iter().map(|&b| western(b)));
        } else {
            let end = offset.checked_add(length.checked_mul(2)?)?;
            text.push_str(&wide(body.get(offset..end)?));
        }
    }
    Some(text)
}

pub fn slides(path: &Path, _: usize) -> Result<String, String> {
    let bytes = stream(&mut compound(path)?, "/PowerPoint Document")?;
    let mut text = String::new();
    let mut at = 0;
    while let (Some(version), Some(kind), Some(length)) = (
        short(&bytes, at),
        short(&bytes, at + 2),
        long(&bytes, at + 4),
    ) {
        at += 8;
        if version & 0x0F == 0x0F {
            continue;
        }
        let end = at.saturating_add(length).min(bytes.len());
        let found = match kind {
            4000 => wide(&bytes[at..end]),
            4008 => bytes[at..end].iter().map(|&b| western(b)).collect(),
            _ => String::new(),
        };
        if !found.is_empty() {
            text.push_str(&found.replace(['\r', '\u{0B}'], "\n"));
            text.push('\n');
        }
        at = end;
    }
    Ok(text)
}

pub fn sheets(path: &Path, limit: usize) -> Result<String, String> {
    let mut book = calamine::open_workbook_auto(path)
        .map_err(|e| format!("That spreadsheet could not be opened: {e}"))?;
    let mut text = String::new();
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else {
            continue;
        };
        text.push_str(&format!("{name}\n"));
        for row in range.rows() {
            let cells: Vec<String> = row.iter().map(ToString::to_string).collect();
            text.push_str(cells.join(" | ").trim_end_matches([' ', '|']));
            text.push('\n');
            if text.len() > limit * 4 {
                return Ok(text);
            }
        }
        text.push('\n');
    }
    Ok(text)
}

pub fn rich(path: &Path, _: usize) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read that file: {e}"))?;
    let mut text = String::new();
    let mut groups = vec![(false, 1usize)];
    let mut pass = 0usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        at += 1;
        let (hidden, width) = *groups.last().unwrap_or(&(false, 1));
        match byte {
            b'{' => groups.push((hidden, width)),
            b'}' => {
                if groups.len() > 1 {
                    groups.pop();
                }
                pass = 0;
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&next) = bytes.get(at) else {
                    break;
                };
                if !next.is_ascii_alphabetic() {
                    at += 1;
                    let found = match next {
                        b'\'' => {
                            let code = bytes
                                .get(at..at + 2)
                                .and_then(|hex| std::str::from_utf8(hex).ok())
                                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                            at += 2;
                            code.map(western)
                        }
                        b'*' => {
                            if let Some(group) = groups.last_mut() {
                                group.0 = true;
                            }
                            None
                        }
                        b'~' => Some(' '),
                        b'_' => Some('-'),
                        b'\\' | b'{' | b'}' => Some(char::from(next)),
                        b'\r' | b'\n' => Some('\n'),
                        _ => None,
                    };
                    if pass > 0 && found.is_some() {
                        pass -= 1;
                    } else if !hidden {
                        text.extend(found);
                    }
                    continue;
                }
                let word = run(&bytes, &mut at, |b| b.is_ascii_alphabetic());
                let minus = bytes.get(at) == Some(&b'-');
                at += usize::from(minus);
                let digits = run(&bytes, &mut at, |b| b.is_ascii_digit());
                let number = digits
                    .parse::<i64>()
                    .ok()
                    .map(|n| if minus { -n } else { n });
                at += usize::from(bytes.get(at) == Some(&b' '));
                if HIDDEN.contains(&word.as_str()) {
                    if let Some(group) = groups.last_mut() {
                        group.0 = true;
                    }
                    continue;
                }
                match (word.as_str(), number) {
                    ("bin", Some(count)) => at += usize::try_from(count).unwrap_or(0),
                    ("uc", Some(count)) => {
                        if let Some(group) = groups.last_mut() {
                            group.1 = usize::try_from(count).unwrap_or(1);
                        }
                    }
                    ("u", Some(code)) => {
                        pass = width;
                        let code = u32::try_from(code.rem_euclid(0x1_0000)).unwrap_or(0);
                        if !hidden {
                            text.extend(char::from_u32(code));
                        }
                    }
                    _ if hidden => {}
                    ("par" | "line" | "row" | "page" | "sect", _) => text.push('\n'),
                    ("tab", _) => text.push('\t'),
                    ("cell", _) => text.push_str(" | "),
                    ("lquote", _) => text.push('‘'),
                    ("rquote", _) => text.push('’'),
                    ("ldblquote", _) => text.push('“'),
                    ("rdblquote", _) => text.push('”'),
                    ("bullet", _) => text.push('•'),
                    ("endash", _) => text.push('–'),
                    ("emdash", _) => text.push('—'),
                    _ => {}
                }
            }
            _ if pass > 0 => pass -= 1,
            _ if hidden => {}
            _ => text.push(western(byte)),
        }
    }
    Ok(text)
}

fn run(bytes: &[u8], at: &mut usize, wanted: fn(&u8) -> bool) -> String {
    let rest = bytes.get(*at..).unwrap_or_default();
    let found: String = rest
        .iter()
        .take_while(|b| wanted(b))
        .map(|&b| char::from(b))
        .collect();
    *at += found.len();
    found
}
