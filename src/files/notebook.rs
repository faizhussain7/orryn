use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use serde_json::{Map, Value, json};

const BYTES: u64 = 40 << 20;
const OUTPUT: usize = 2_000;
const LONGEST: usize = 20_000;
const DAMAGED: &str = "That notebook is damaged and could not be read";
const OLD: &str = "That notebook is in an old format. Open it once in Jupyter and save it, then try again";
const SHAPE: &str = "Write a notebook as text: before each cell a line \"=== cell: code ===\" or \"=== cell: markdown ===\", then what the cell says";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Code,
    Markdown,
    Raw,
}

impl Kind {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "code" => Self::Code,
            "markdown" | "text" => Self::Markdown,
            "raw" => Self::Raw,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Markdown => "markdown",
            Self::Raw => "raw",
        }
    }
}

#[derive(Clone)]
pub enum Piece {
    Text(String),
    Code { language: String, source: String },
    Output(String),
    Picture(Arc<[u8]>),
}

enum Head {
    Cell(Option<usize>, Kind),
    Output,
}

pub fn is(path: &Path) -> bool {
    path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("ipynb"))
}

fn whole(text: &Value) -> String {
    match text {
        Value::String(text) => text.clone(),
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

fn parsed(text: &str) -> Result<Value, String> {
    let book: Value = serde_json::from_str(text).map_err(|_| DAMAGED.to_string())?;
    match (book.get("cells").is_some_and(Value::is_array), book.get("worksheets")) {
        (true, _) => Ok(book),
        (false, Some(_)) => Err(OLD.into()),
        (false, None) => Err(DAMAGED.into()),
    }
}

pub(super) fn load(path: &Path) -> Result<Value, String> {
    let failed = |e: std::io::Error| format!("Could not read that file: {e}");
    if std::fs::metadata(path).map_err(failed)?.len() > BYTES {
        return Err("That notebook is too large to read".into());
    }
    parsed(&std::fs::read_to_string(path).map_err(failed)?)
}

fn cells(book: &Value) -> impl Iterator<Item = (Kind, &Value)> {
    book["cells"].as_array().into_iter().flatten().map(|cell| {
        let kind = cell["cell_type"].as_str().and_then(Kind::named).unwrap_or(Kind::Raw);
        (kind, cell)
    })
}

fn head(line: &str) -> Option<Head> {
    let inner = line.trim_end().strip_prefix("===")?.strip_suffix("===")?.trim().to_lowercase();
    if inner.starts_with("output") {
        return Some(Head::Output);
    }
    let (number, kind) = inner.strip_prefix("cell")?.split_once(':')?;
    let number = number.trim();
    let number = if number.is_empty() { None } else { Some(number.parse().ok()?) };
    Some(Head::Cell(number, Kind::named(kind.trim())?))
}

fn marked(line: &str) -> bool {
    head(line.trim_start_matches('\\')).is_some()
}

fn guarded(source: &str) -> String {
    source.split_inclusive('\n').map(|line| if marked(line) { format!("\\{line}") } else { line.to_string() }).collect()
}

fn unguarded(source: &str) -> String {
    let plain = |line: &str| if line.starts_with('\\') && marked(line) { line[1..].to_string() } else { line.to_string() };
    source.split_inclusive('\n').map(plain).collect()
}

fn uncoloured(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            plain.push(c);
        } else if chars.next_if_eq(&'[').is_some() {
            while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {}
        }
    }
    plain
}

fn clipped(text: &str, most: usize) -> String {
    let text = uncoloured(text);
    let text = text.trim_matches('\n').trim_end();
    let start: String = text.chars().take(most).collect();
    if start.len() < text.len() { format!("{start}…") } else { start }
}

fn picture(data: &Value) -> Option<Arc<[u8]>> {
    ["image/png", "image/jpeg", "image/gif"].iter().find_map(|kind| {
        let text: String = whole(&data[*kind]).split_whitespace().collect();
        let bytes = base64::engine::general_purpose::STANDARD.decode(text).ok()?;
        (!bytes.is_empty()).then(|| bytes.into())
    })
}

fn outputs(cell: &Value, most: usize) -> Vec<Piece> {
    let mut found = Vec::new();
    for output in cell["outputs"].as_array().into_iter().flatten() {
        let said = match output["output_type"].as_str() {
            Some("stream") => whole(&output["text"]),
            Some("error") => {
                let part = |name: &str| output[name].as_str().unwrap_or_default();
                format!("{}: {}", part("ename"), part("evalue"))
            }
            _ => {
                let data = &output["data"];
                if let Some(bytes) = picture(data) {
                    found.push(Piece::Picture(bytes));
                    continue;
                }
                let words = ["text/markdown", "text/plain"].map(|kind| whole(&data[kind]));
                words.into_iter().find(|text| !text.is_empty()).unwrap_or_default()
            }
        };
        let said = clipped(&said, most);
        match found.last_mut() {
            _ if said.is_empty() => {}
            Some(Piece::Output(before)) => {
                before.push('\n');
                before.push_str(&said);
            }
            _ => found.push(Piece::Output(said)),
        }
    }
    found
}

fn written(book: &Value, with_outputs: bool) -> String {
    let mut text = String::new();
    for (at, (kind, cell)) in cells(book).enumerate() {
        let number = at + 1;
        text.push_str(&format!("=== cell {number}: {} ===\n{}\n", kind.name(), guarded(&whole(&cell["source"]))));
        let said: Vec<String> = if with_outputs { outputs(cell, OUTPUT) } else { Vec::new() }
            .into_iter()
            .map(|piece| match piece {
                Piece::Output(text) => guarded(&text),
                _ => "[a picture]".into(),
            })
            .collect();
        if !said.is_empty() {
            text.push_str(&format!("=== output of cell {number} ===\n{}\n", said.join("\n")));
        }
    }
    text
}

pub(super) fn text(book: &Value) -> String {
    written(book, false)
}

pub fn read(path: &Path, limit: usize) -> Result<String, String> {
    let text = written(&load(path)?, true);
    Ok(text.chars().take(limit).collect())
}

fn language(book: &Value) -> String {
    let about = &book["metadata"];
    let name = [&about["language_info"]["name"], &about["kernelspec"]["language"]];
    name.into_iter().find_map(Value::as_str).unwrap_or("python").to_string()
}

pub fn pieces(path: &Path) -> Result<Vec<Piece>, String> {
    let book = load(path)?;
    let language = language(&book);
    let mut found = Vec::new();
    for (kind, cell) in cells(&book) {
        let source = whole(&cell["source"]);
        if !source.trim().is_empty() {
            found.push(match kind {
                Kind::Markdown => Piece::Text(source),
                Kind::Code => Piece::Code { language: language.clone(), source },
                Kind::Raw => Piece::Output(source),
            });
        }
        found.extend(outputs(cell, LONGEST));
    }
    Ok(found)
}

pub fn neat(text: &str) -> String {
    let mut page = String::new();
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let Some(head) = head(line) else {
            page.push_str(line);
            continue;
        };
        if std::mem::take(&mut fenced) {
            page.push_str("~~~\n\n");
        }
        let fence = match head {
            Head::Cell(_, Kind::Markdown) => "\n",
            Head::Cell(_, Kind::Code) => "\n~~~\n",
            Head::Cell(..) | Head::Output => "\n~~~text\n",
        };
        fenced = fence != "\n";
        page.push_str(fence);
    }
    if fenced {
        page.push_str("\n~~~");
    }
    page
}

fn split(text: &str) -> Option<Vec<(Option<usize>, Kind, String)>> {
    let mut found: Vec<(Option<usize>, Kind, String)> = Vec::new();
    let mut inside = None;
    for line in text.split_inclusive('\n') {
        match head(line) {
            Some(Head::Cell(number, kind)) => {
                found.push((number, kind, String::new()));
                inside = Some(());
            }
            Some(Head::Output) => inside = None,
            None if inside.is_some() => found.last_mut()?.2.push_str(line),
            None if found.is_empty() && !line.trim().is_empty() => return None,
            None => {}
        }
    }
    (!found.is_empty()).then_some(found)
}

fn lines(source: &str) -> Value {
    source.split_inclusive('\n').map(Value::from).collect()
}

fn made(kind: Kind, source: &str, named: bool) -> Value {
    let mut cell = Map::new();
    cell.insert("cell_type".into(), kind.name().into());
    if kind == Kind::Code {
        cell.insert("execution_count".into(), Value::Null);
    }
    if named {
        cell.insert("id".into(), uuid::Uuid::new_v4().simple().to_string()[..8].into());
    }
    cell.insert("metadata".into(), json!({}));
    if kind == Kind::Code {
        cell.insert("outputs".into(), json!([]));
    }
    cell.insert("source".into(), lines(source));
    Value::Object(cell)
}

fn turned(old: &Value, kind: Kind, source: &str, named: bool) -> Value {
    let mut cell = made(kind, source, false);
    if named && let Some(id) = old.get("id") {
        cell["id"] = id.clone();
    }
    if let Some(about) = old.get("metadata") {
        cell["metadata"] = about.clone();
    }
    cell
}

fn rebuilt(mut book: Value, text: &str) -> Result<Value, String> {
    let wanted = split(text).ok_or(SHAPE)?;
    let version = (book["nbformat"].as_u64().unwrap_or(4), book["nbformat_minor"].as_u64().unwrap_or(0));
    let named = version >= (4, 5);
    let mut old: HashMap<usize, (Kind, Value)> = cells(&book).enumerate().map(|(at, (kind, cell))| (at + 1, (kind, cell.clone()))).collect();
    let cells = wanted.into_iter().map(|(number, kind, source)| {
        let source = unguarded(source.strip_suffix('\n').unwrap_or(&source));
        let Some((before, cell)) = number.and_then(|number| old.remove(&number)) else {
            return made(kind, source.trim_end_matches('\n'), named);
        };
        let was = whole(&cell["source"]);
        if before == kind && was.trim_end_matches('\n') == source.trim_end_matches('\n') {
            return cell;
        }
        turned(&cell, kind, source.trim_end_matches('\n'), named)
    });
    book["cells"] = cells.collect();
    Ok(book)
}

fn saved(book: &Value) -> Result<String, String> {
    let mut bytes = Vec::new();
    let shape = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut to = serde_json::Serializer::with_formatter(&mut bytes, shape);
    serde::Serialize::serialize(book, &mut to).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

pub(super) fn with(book: Value, text: &str) -> Result<String, String> {
    saved(&rebuilt(book, text)?)
}

pub(super) fn from_text(path: &Path, text: &str) -> Result<String, String> {
    if text.trim_start().starts_with('{') {
        return parsed(text).map(|_| text.to_string());
    }
    let book = match load(path) {
        Ok(book) => book,
        Err(_) => json!({ "cells": [], "metadata": {}, "nbformat": 4, "nbformat_minor": 5 }),
    };
    with(book, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Value {
        json!({
            "cells": [
                { "cell_type": "markdown", "id": "aa", "metadata": {}, "source": ["# Rain\n", "In June"] },
                {
                    "cell_type": "code", "execution_count": 3, "id": "bb", "metadata": { "tags": ["keep"] },
                    "outputs": [
                        { "name": "stdout", "output_type": "stream", "text": ["\u{1b}[31m12\u{1b}[0m\n"] },
                        { "data": { "image/png": "iVBORw0KGgo=" }, "metadata": {}, "output_type": "display_data" }
                    ],
                    "source": "print(sum(days))\n=== cell 9: code ==="
                },
                { "cell_type": "code", "execution_count": 4, "id": "cc", "metadata": {}, "outputs": [], "source": [] }
            ],
            "metadata": { "language_info": { "name": "julia" } }, "nbformat": 4, "nbformat_minor": 5
        })
    }

    #[test]
    fn a_notebook_reads_as_cells_with_what_they_gave() {
        let text = written(&book(), true);
        assert_eq!(
            text,
            "=== cell 1: markdown ===\n# Rain\nIn June\n=== cell 2: code ===\nprint(sum(days))\n\\=== cell 9: code ===\n\
             === output of cell 2 ===\n12\n[a picture]\n=== cell 3: code ===\n\n"
        );
    }

    #[test]
    fn nothing_is_lost_when_the_text_comes_back_unchanged() {
        assert_eq!(rebuilt(book(), &written(&book(), true)).unwrap(), book());
        assert_eq!(rebuilt(book(), &text(&book())).unwrap(), book());
    }

    #[test]
    fn a_changed_cell_loses_only_its_old_output() {
        let changed = text(&book()).replace("sum(days)", "max(days)");
        let new = rebuilt(book(), &changed).unwrap();
        assert_eq!(new["cells"][0], book()["cells"][0]);
        let cell = &new["cells"][1];
        assert_eq!((&cell["id"], &cell["metadata"]["tags"][0], &cell["outputs"]), (&json!("bb"), &json!("keep"), &json!([])));
        assert_eq!(cell["source"], json!(["print(max(days))\n", "=== cell 9: code ==="]));
    }

    #[test]
    fn cells_can_be_added_moved_and_removed() {
        let text = "=== cell 2: code ===\nprint(sum(days))\n\\=== cell 9: code ===\n\n=== cell: markdown ===\nDone\n\n=== cell 1: markdown ===\n# Rain\nIn June";
        let new = rebuilt(book(), text).unwrap();
        let cells = new["cells"].as_array().unwrap();
        assert_eq!((cells.len(), &cells[0], &cells[2]), (3, &book()["cells"][1], &book()["cells"][0]));
        assert_eq!(cells[1]["source"], json!(["Done"]));
        assert_eq!(cells[1]["id"].as_str().unwrap().len(), 8);
    }

    #[test]
    fn a_new_notebook_can_be_written_as_text_and_anything_else_is_refused() {
        let none = Path::new("no-such-notebook-93.ipynb");
        let new = parsed(&from_text(none, "=== cell: code ===\nprint(1)\n").unwrap()).unwrap();
        assert_eq!((new["nbformat"].as_u64(), &new["cells"][0]["source"]), (Some(4), &json!(["print(1)"])));
        assert_eq!(from_text(none, "print(1)"), Err(SHAPE.into()));
        assert_eq!(from_text(none, "{\"a\": 1}"), Err(DAMAGED.into()));
        assert_eq!(from_text(none, "{\"worksheets\": []}"), Err(OLD.into()));
    }

    #[test]
    fn it_is_saved_the_way_jupyter_saves_it() {
        let text = saved(&json!({ "cells": [], "metadata": { "name": "é" }, "nbformat": 4 })).unwrap();
        assert_eq!(text, "{\n \"cells\": [],\n \"metadata\": {\n  \"name\": \"é\"\n },\n \"nbformat\": 4\n}\n");
    }
}
