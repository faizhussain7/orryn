use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use roxmltree::{Document as Xml, Node};

use crate::legacy;
use crate::projects::Paper;

const FILE_BYTES: u64 = 60 * 1024 * 1024;
const PART_BYTES: u64 = 32 * 1024 * 1024;

const PLAIN_BYTES: u64 = 20 * 1024 * 1024;
const ATTACHED_CHARS: usize = 1_000_000;
const ARCHIVE_FILES: usize = 400;
const ENTRY_BYTES: u64 = 2 * 1024 * 1024;
const PASSAGE: usize = 700;
const RANK_EASE: f32 = 60.0;
pub const SHARE: usize = if cfg!(target_os = "android") {
    8_000
} else {
    24_000
};
const PICTURES: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tif", "tiff",
];
const SOUNDS: &[&str] = &[
    "mp3", "m4a", "wav", "ogg", "opus", "flac", "aac", "mp4", "mov", "mkv", "webm", "avi", "3gp",
];
const COMMON: &[&str] = &[
    "about", "does", "file", "document", "from", "give", "have", "into", "tell", "that", "the",
    "this", "what", "when", "where", "which", "with", "your", "and", "for", "are", "can", "you",
    "how", "who", "why", "please",
];

static INCOMING: Mutex<()> = Mutex::new(());

pub enum Attached {
    Text(String),
    Photo(Arc<[u8]>),
}

pub fn receive(name: &str, from: impl Read) -> Result<Attached, String> {
    let _one = INCOMING.lock();
    let dir = crate::paths::data_dir().join("incoming");
    let _ = std::fs::remove_dir_all(&dir);
    let found = copy(&dir, name, from).and_then(|path| attached(&path));
    let _ = std::fs::remove_dir_all(&dir);
    found
}

fn copy(dir: &Path, name: &str, from: impl Read) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| format!("Could not read that file: {e}");
    std::fs::create_dir_all(dir).map_err(failed)?;
    let path = dir.join(crate::models::safe_filename(name));
    let mut file = std::fs::File::create(&path).map_err(failed)?;
    std::io::copy(&mut from.take(FILE_BYTES + 1), &mut file).map_err(failed)?;
    Ok(path)
}

pub fn attached(path: &Path) -> Result<Attached, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Could not read that file: {e}"))?;
    if !meta.is_file() {
        return Err("Attach a file, not a folder".into());
    }
    if crate::photo::is_photo_file(path) {
        if meta.len() > FILE_BYTES {
            return Err("Photos up to 60 MB can be attached".into());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Could not read that file: {e}"))?;
        return crate::photo::prepare(&bytes).map(Attached::Photo);
    }
    if let Some(found) = text(path, ATTACHED_CHARS) {
        return found.map(|(body, _)| Attached::Text(body));
    }
    let kind = path
        .extension()
        .map(|kind| kind.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if PICTURES.contains(&kind.as_str()) {
        return Err("Orryn can't open this kind of picture. Save it as JPEG or PNG and attach that".into());
    }
    if SOUNDS.contains(&kind.as_str()) {
        return Err(
            "Orryn can't listen to audio or video yet. Attach a document or text file".into(),
        );
    }
    if meta.len() > PLAIN_BYTES {
        return Err("Text files up to 20 MB and documents up to 60 MB can be attached".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read that file: {e}"))?;
    let body: String = decode(&bytes)
        .ok_or("This file has no text to read. Attach a PDF, Word, Excel, PowerPoint or text file")?
        .trim()
        .chars()
        .take(ATTACHED_CHARS)
        .collect();
    if body.is_empty() {
        return Err("That file is empty".into());
    }
    Ok(Attached::Text(body))
}

fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return Some(wide(u16::from_le_bytes));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return Some(wide(u16::from_be_bytes));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    (!bytes.contains(&0)).then(|| String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
pub fn relevant(text: &str, question: &str) -> (String, bool) {
    relevant_by(text, question, |_| None)
}

pub fn relevant_by(
    text: &str,
    question: &str,
    closeness: impl FnOnce(&[String]) -> Option<Vec<f32>>,
) -> (String, bool) {
    relevant_within(text, question, SHARE, closeness)
}

pub fn relevant_within(
    text: &str,
    question: &str,
    share: usize,
    closeness: impl FnOnce(&[String]) -> Option<Vec<f32>>,
) -> (String, bool) {
    if text.chars().count() <= share {
        return (text.to_string(), false);
    }
    let passages = passages(text);
    let titles: Vec<String> = passages.iter().map(|passage| headings(&passage.to_lowercase())).collect();
    let ranked = ranked(&passages, &titles, question, closeness);
    let room = share / PASSAGE;
    let mut chosen = BTreeSet::from([0]);
    chosen.extend(ranked.into_iter().take(room * 2 / 3));
    let left = room.saturating_sub(chosen.len()).max(1);
    chosen.extend((1..=left).map(|step| step * (passages.len() - 1) / left));
    (picked(&passages, chosen), true)
}

pub struct Gathered {
    pub text: String,
    pub used: Vec<String>,
    pub unused: Vec<String>,
    pub part: bool,
}

pub fn among(
    files: &[Paper],
    question: &str,
    share: usize,
    closeness: impl FnOnce(&[String]) -> Option<Vec<f32>>,
) -> Gathered {
    let whole = files.iter().map(|(_, text)| text.chars().count()).sum::<usize>() <= share;
    let mut all = Vec::new();
    let mut titles = Vec::new();
    let mut spans = Vec::new();
    for (name, text) in files {
        let from = all.len();
        let pieces = if whole { vec![text.to_string()] } else { passages(text) };
        let name = name.to_lowercase();
        titles.extend(pieces.iter().map(|piece| format!("{name} {}", headings(&piece.to_lowercase()))));
        all.extend(pieces);
        spans.push(from..all.len());
    }
    let chosen: BTreeSet<usize> = if whole {
        (0..all.len()).collect()
    } else {
        let room = (share / PASSAGE).max(1);
        let ranked: Vec<usize> = ranked(&all, &titles, question, closeness).into_iter().take(room).collect();
        if ranked.is_empty() { spans.iter().filter(|span| !span.is_empty()).map(|span| span.start).take(room).collect() } else { ranked.into_iter().collect() }
    };
    let mut found = Gathered { text: String::new(), used: Vec::new(), unused: Vec::new(), part: !whole };
    for ((name, _), span) in files.iter().zip(spans) {
        let mine: BTreeSet<usize> = chosen.range(span.clone()).map(|at| at - span.start).collect();
        if mine.is_empty() {
            found.unused.push(name.clone());
            continue;
        }
        let gap = if found.text.is_empty() { "" } else { "\n\n" };
        found.text.push_str(&format!("{gap}File \"{name}\":\n{}", picked(&all[span], mine)));
        found.used.push(name.clone());
    }
    found
}

fn ranked(
    passages: &[String],
    titles: &[String],
    question: &str,
    closeness: impl FnOnce(&[String]) -> Option<Vec<f32>>,
) -> Vec<usize> {
    let close = closeness(passages);
    let question = question.to_lowercase();
    let words: HashSet<&str> = question
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 2 && !COMMON.contains(word))
        .collect();
    let lowered: Vec<String> = passages.iter().map(|p| p.to_lowercase()).collect();
    let mut scores = vec![0.0f32; passages.len()];
    for word in words {
        let holding: Vec<usize> = (0..lowered.len())
            .filter(|&at| lowered[at].contains(word) || titles[at].contains(word))
            .collect();
        let weight = (1.0 + passages.len() as f32 / (1 + holding.len()) as f32).ln();
        for at in holding {
            scores[at] += weight;
            if titles[at].contains(word) {
                scores[at] += weight;
            }
        }
    }
    merged(&[&scores, close.as_deref().unwrap_or_default()])
}

fn picked(passages: &[String], chosen: BTreeSet<usize>) -> String {
    let mut picked = String::new();
    let mut last = None;
    for at in chosen {
        if last.is_some_and(|last| last + 1 != at) {
            picked.push_str("\n[…]\n");
        }
        picked.push_str(&passages[at]);
        last = Some(at);
    }
    picked
}

fn merged(lists: &[&[f32]]) -> Vec<usize> {
    let mut points: HashMap<usize, f32> = HashMap::new();
    for scores in lists {
        let mut order: Vec<usize> = (0..scores.len()).filter(|&at| scores[at] > 0.0).collect();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        for (place, at) in order.into_iter().enumerate() {
            *points.entry(at).or_default() += 1.0 / (RANK_EASE + place as f32);
        }
    }
    let mut best: Vec<usize> = points.keys().copied().collect();
    best.sort_by(|a, b| points[b].total_cmp(&points[a]).then(a.cmp(b)));
    best
}

fn headings(passage: &str) -> String {
    passage
        .lines()
        .filter(|line| {
            let line = line.trim();
            line.starts_with('#') || line.starts_with('|') && line.matches('|').count() > 2
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn passages(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut length = 0;
    for c in text.chars() {
        current.push(c);
        length += 1;
        if length >= PASSAGE || length >= PASSAGE * 2 / 3 && c == '\n' {
            found.push(std::mem::take(&mut current));
            length = 0;
        }
    }
    if !current.is_empty() {
        found.push(current);
    }
    found
}

pub fn paper(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        "pdf", "docx", "docm", "dotx", "pptx", "pptm", "ppsx", "xlsx", "xlsm", "odt", "ods", "odp", "doc", "dot",
        "ppt", "pps", "xls", "xlsb", "rtf", "epub",
    ];
    path.extension().is_some_and(|kind| KINDS.contains(&kind.to_string_lossy().to_lowercase().as_str()))
}

pub fn text(path: &Path, limit: usize) -> Option<Result<(String, bool), String>> {
    let kind = path.extension()?.to_string_lossy().to_lowercase();
    let read: fn(&Path, usize) -> Result<String, String> = match kind.as_str() {
        "pdf" => pdf,
        "docx" | "docm" | "dotx" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "odt" | "ods"
        | "odp" => office,
        "doc" | "dot" => legacy::word,
        "ppt" | "pps" => legacy::slides,
        "xls" | "xlsb" => legacy::sheets,
        "rtf" => legacy::rich,
        "epub" => book,
        "html" | "htm" | "xhtml" => page,
        "ipynb" => crate::files::notebook,
        "zip" => bundle,
        _ => return None,
    };
    if std::fs::metadata(path).is_ok_and(|m| m.len() > FILE_BYTES) {
        return Some(Err("That document is too large to read".into()));
    }
    let found = std::panic::catch_unwind(|| read(path, limit))
        .unwrap_or_else(|_| Err("That document is damaged and could not be read".into()));
    Some(found.and_then(|text| {
        let text = text.trim();
        if text.is_empty() {
            return Err(
                "That document has no text to read. It may be a scan or only pictures".into(),
            );
        }
        let body: String = text.chars().take(limit).collect();
        let cut = body.len() < text.len();
        Ok((body, cut))
    }))
}

fn pdf(path: &Path, limit: usize) -> Result<String, String> {
    let options = lopdf::LoadOptions::with_max_decompressed_size(PART_BYTES as usize);
    let document = lopdf::Document::load_with_options(path, options)
        .map_err(|e| format!("That PDF could not be opened: {e}"))?;
    Ok(typed(&document, limit))
}

pub fn pdf_text(bytes: &[u8], limit: usize) -> Result<String, String> {
    let options = lopdf::LoadOptions::with_max_decompressed_size(PART_BYTES as usize);
    let document = lopdf::Document::load_mem_with_options(bytes, options)
        .map_err(|e| format!("That PDF could not be opened: {e}"))?;
    Ok(typed(&document, limit))
}

fn typed(document: &lopdf::Document, limit: usize) -> String {
    let mut text = String::new();
    for page in document.get_pages().into_keys() {
        if let Ok(found) = document.extract_text_with_limit(&[page], PART_BYTES as usize) {
            text.push_str(&found);
            text.push('\n');
        }
        if text.chars().count() > limit {
            break;
        }
    }
    text
}

type Archive = zip::ZipArchive<std::fs::File>;

fn part(archive: &mut Archive, name: &str) -> Result<String, String> {
    let mut text = String::new();
    archive
        .by_name(name)
        .map_err(|e| e.to_string())?
        .take(PART_BYTES)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

fn page(path: &Path, _: usize) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read that file: {e}"))?;
    Ok(crate::reader::plain(&decode(&bytes).unwrap_or_default()))
}

fn book(path: &Path, limit: usize) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive =
        Archive::new(file).map_err(|e| format!("That book could not be opened: {e}"))?;
    let container = part(&mut archive, "META-INF/container.xml")?;
    let index = Xml::parse(&container)
        .map_err(|e| e.to_string())?
        .descendants()
        .find(|n| named(n, &["rootfile"]))
        .and_then(|n| n.attribute("full-path"))
        .ok_or("That book has no contents")?
        .to_string();
    let folder = index
        .rsplit_once('/')
        .map_or(String::new(), |(folder, _)| format!("{folder}/"));
    let index = part(&mut archive, &index)?;
    let index = Xml::parse(&index).map_err(|e| e.to_string())?;
    let files: HashMap<&str, &str> = index
        .descendants()
        .filter(|n| named(n, &["item"]))
        .filter_map(|n| Some((n.attribute("id")?, n.attribute("href")?)))
        .collect();
    let mut text = String::new();
    let mut length = 0;
    for chapter in index.descendants().filter(|n| named(n, &["itemref"])) {
        let Some(name) = chapter.attribute("idref").and_then(|id| files.get(id)) else {
            continue;
        };
        let name = format!("{folder}{}", name.replace("%20", " "));
        if let Ok(html) = part(&mut archive, &name) {
            let found = crate::reader::plain(&html);
            length += found.chars().count();
            text.push_str(&found);
            text.push_str("\n\n");
        }
        if length > limit {
            break;
        }
    }
    Ok(text)
}

fn bundle(path: &Path, limit: usize) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive =
        Archive::new(file).map_err(|e| format!("That archive could not be opened: {e}"))?;
    let mut names = String::from("Files in this archive:\n");
    let mut text = String::new();
    for at in 0..archive.len().min(ARCHIVE_FILES) {
        let Ok(entry) = archive.by_index(at) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let Ok(name) = entry.name().map(|name| name.to_string()) else {
            continue;
        };
        names.push_str(&format!("{name}\n"));
        if text.len() > limit * 2 {
            continue;
        }
        let mut bytes = Vec::new();
        if entry.take(ENTRY_BYTES).read_to_end(&mut bytes).is_ok()
            && let Some(found) = decode(&bytes)
            && !found.trim().is_empty()
        {
            text.push_str(&format!("\n--- {name} ---\n{found}\n"));
        }
    }
    Ok(names + &text)
}

fn numbered(archive: &Archive, start: &str) -> Vec<String> {
    let mut names: Vec<(u32, String)> = archive
        .file_names()
        .filter_map(|name| {
            let name = name.ok()?;
            let number = name.strip_prefix(start)?.strip_suffix(".xml")?;
            Some((number.parse().ok()?, name.to_string()))
        })
        .collect();
    names.sort_unstable();
    names.into_iter().map(|(_, name)| name).collect()
}

fn office(path: &Path, limit: usize) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive =
        Archive::new(file).map_err(|e| format!("That document could not be opened: {e}"))?;
    let sheets = numbered(&archive, "xl/worksheets/sheet");
    let shared = if sheets.is_empty() {
        Vec::new()
    } else {
        part(&mut archive, "xl/sharedStrings.xml").map_or_else(|_| Vec::new(), |xml| strings(&xml))
    };
    let mut parts = numbered(&archive, "ppt/slides/slide");
    for name in ["word/document.xml", "content.xml"] {
        if archive.index_for_name(name).is_some() {
            parts.push(name.to_string());
        }
    }
    let mut text = String::new();
    for name in sheets.iter().chain(&parts) {
        let xml = part(&mut archive, name)?;
        let xml = Xml::parse(&xml).map_err(|e| e.to_string())?;
        if sheets.contains(name) {
            rows(&xml, &shared, &mut text);
        } else {
            paragraphs(&xml, &mut text);
        }
        text.push_str("\n\n");
        if text.chars().count() > limit {
            break;
        }
    }
    Ok(text)
}

fn named(node: &Node, names: &[&str]) -> bool {
    node.is_element() && names.contains(&node.tag_name().name())
}

fn inner(node: Node) -> String {
    node.descendants()
        .filter(|n| named(n, &["t"]))
        .filter_map(|n| n.text())
        .collect()
}

fn strings(xml: &str) -> Vec<String> {
    Xml::parse(xml).map_or_else(
        |_| Vec::new(),
        |xml| {
            xml.descendants()
                .filter(|n| named(n, &["si"]))
                .map(inner)
                .collect()
        },
    )
}

fn rows(xml: &Xml, shared: &[String], text: &mut String) {
    for row in xml.descendants().filter(|n| named(n, &["row"])) {
        let cells: Vec<String> = row
            .children()
            .filter(|n| named(n, &["c"]))
            .map(|cell| {
                let value = cell
                    .children()
                    .find(|n| named(n, &["v"]))
                    .and_then(|n| n.text())
                    .unwrap_or_default();
                match cell.attribute("t") {
                    Some("s") => value
                        .parse::<usize>()
                        .ok()
                        .and_then(|at| shared.get(at).cloned())
                        .unwrap_or_default(),
                    Some("inlineStr") => inner(cell),
                    _ => value.to_string(),
                }
            })
            .collect();
        text.push_str(&cells.join(" | "));
        text.push('\n');
    }
}

fn paragraphs(xml: &Xml, text: &mut String) {
    for node in xml.descendants() {
        if named(&node, &["p", "h", "br", "line-break"]) {
            text.push('\n');
        } else if named(&node, &["tab"]) {
            text.push('\t');
        } else if node.is_text()
            && node
                .ancestors()
                .skip(1)
                .find(|n| named(n, &["t", "p", "h", "instrText", "delText"]))
                .is_some_and(|n| !named(&n, &["instrText", "delText"]))
            && let Some(found) = node.text()
            && !(found.trim().is_empty() && found.contains('\n'))
        {
            text.push_str(found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SHARE, among, relevant};

    #[test]
    fn a_matching_heading_beats_a_passing_mention() {
        let filler = "plain words about other things. ".repeat(40);
        let mut text = String::new();
        for at in 0..30 {
            if at == 20 {
                text.push_str("\n## Refund policy\nRefunds take five days.\n");
            }
            text.push_str(&filler);
            text.push('\n');
        }
        let (picked, part) = relevant(&text, "refund policy");
        assert!(part && picked.contains("Refunds take five days"));
    }

    #[test]
    fn the_files_of_a_project_give_the_parts_that_fit_the_question() {
        let paper = |name: &str, text: String| (name.to_string(), text.into());
        let filler = "plain words about other things.\n".repeat(900);
        let files = [
            paper("lease.pdf", format!("{filler}The deposit is two months of rent.\n{filler}")),
            paper("menu.txt", filler.clone()),
            paper("Rahmen Vertrag.docx", format!("Erste Seite.\n{filler}")),
        ];
        let found = among(&files, "How much is the deposit?", 8_000, |_| None);
        assert!(found.part && found.text.contains("two months of rent") && found.text.chars().count() < 9_000);
        assert_eq!((found.used, found.unused.len()), (vec!["lease.pdf".to_string()], 2));
        let named = among(&files, "Was steht im Vertrag?", 8_000, |_| None);
        assert!(named.used.contains(&"Rahmen Vertrag.docx".to_string()));
        let vague = among(&files, "ok", 8_000, |_| None);
        assert_eq!(vague.used.len(), 3);
        let small = among(&[paper("a.txt", "One.".into()), paper("b.txt", "Two.".into())], "ok", SHARE, |_| None);
        assert!(!small.part && small.text == "File \"a.txt\":\nOne.\n\nFile \"b.txt\":\nTwo.");
    }
}
