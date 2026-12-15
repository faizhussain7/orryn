use std::io::Read;
use std::path::Path;

use roxmltree::{Document as Xml, Node};

const FILE_BYTES: u64 = 60 * 1024 * 1024;
const PART_BYTES: u64 = 32 * 1024 * 1024;

pub fn text(path: &Path, limit: usize) -> Option<Result<(String, bool), String>> {
    let kind = path.extension()?.to_string_lossy().to_lowercase();
    let read: fn(&Path, usize) -> Result<String, String> = match kind.as_str() {
        "pdf" => pdf,
        "docx" | "pptx" | "xlsx" | "odt" | "ods" | "odp" => office,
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
    Ok(text)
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
