use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const STRING: u32 = 8;
const ARRAY: u32 = 9;
const TEMPLATE_KEY: &[u8] = b"tokenizer.chat_template";
const MAX_STRING: u64 = 1 << 20;
const MAX_ENTRIES: u64 = 10_000;
const MAX_ITEMS: u64 = 10_000_000;

pub fn template_calls_tools(template: &str) -> bool {
    template.contains("tools")
}

pub fn supports_tools(path: &Path) -> bool {
    chat_template(path).is_some_and(|template| template_calls_tools(&template))
}

fn chat_template(path: &Path) -> Option<String> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).ok()?;
    if &magic != b"GGUF" || read_u32(&mut file)? < 2 {
        return None;
    }
    read_u64(&mut file)?;
    let entries = read_u64(&mut file)?;
    for _ in 0..entries.min(MAX_ENTRIES) {
        let key = read_string(&mut file)?;
        let kind = read_u32(&mut file)?;
        if key == TEMPLATE_KEY && kind == STRING {
            return String::from_utf8(read_string(&mut file)?).ok();
        }
        skip(&mut file, kind, 0)?;
    }
    None
}

fn read_u32(file: &mut BufReader<File>) -> Option<u32> {
    let mut bytes = [0u8; 4];
    file.read_exact(&mut bytes).ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn read_u64(file: &mut BufReader<File>) -> Option<u64> {
    let mut bytes = [0u8; 8];
    file.read_exact(&mut bytes).ok()?;
    Some(u64::from_le_bytes(bytes))
}

fn read_string(file: &mut BufReader<File>) -> Option<Vec<u8>> {
    let length = read_u64(file)?;
    if length > MAX_STRING {
        return None;
    }
    let mut bytes = vec![0u8; length as usize];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn skip(file: &mut BufReader<File>, kind: u32, depth: u8) -> Option<()> {
    let length = match kind {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        STRING => read_u64(file)?,
        ARRAY => {
            let inner = read_u32(file)?;
            let count = read_u64(file)?;
            if depth > 2 || count > MAX_ITEMS {
                return None;
            }
            for _ in 0..count {
                skip(file, inner, depth + 1)?;
            }
            return Some(());
        }
        _ => return None,
    };
    file.seek_relative(i64::try_from(length).ok()?).ok()
}
