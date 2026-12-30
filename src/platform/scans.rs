use std::sync::Arc;

use serde::Deserialize;

#[cfg(target_os = "macos")]
use super::macos_scans as device;
#[cfg(target_os = "windows")]
use super::windows_scans as device;

pub const LONGEST: f64 = 2000.0;
const LOCKED: &str = "This PDF is locked with a password. Save a copy without the password and add that";

#[derive(Debug, Clone, Deserialize)]
pub struct Word {
    pub text: String,
    pub left: f64,
    pub top: f64,
    pub high: f64,
}

pub enum Fault {
    Locked,
    Broken,
}

impl From<Fault> for String {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Locked => LOCKED.into(),
            Fault::Broken => "This PDF could not be opened. It may be damaged".into(),
        }
    }
}

pub fn pages(pdf: &[u8], most: usize) -> Result<Vec<Arc<[u8]>>, String> {
    let pages = device::pages(pdf, most)?;
    if pages.is_empty() { Err(Fault::Broken.into()) } else { Ok(pages) }
}

pub fn words(picture: &[u8]) -> Result<String, String> {
    device::words(picture).map(rows)
}

fn rows(mut words: Vec<Word>) -> String {
    words.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut rows: Vec<Vec<Word>> = Vec::new();
    for word in words {
        let middle = word.top + word.high / 2.0;
        let beside = rows.last_mut().filter(|row| row.first().is_some_and(|first| middle < first.top + first.high));
        match beside {
            Some(row) => row.push(word),
            None => rows.push(vec![word]),
        }
    }
    let lines = rows.into_iter().map(|mut row| {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
        row.iter().map(|word| word.text.trim()).collect::<Vec<_>>().join("  ")
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(target_os = "android")]
mod device {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::json;

    use super::*;

    pub fn pages(pdf: &[u8], most: usize) -> Result<Vec<Arc<[u8]>>, String> {
        let args = json!({ "pdf": STANDARD.encode(pdf), "most": most, "longest": LONGEST as u32 });
        let pages: Vec<String> = super::super::call("scanPages", args).map_err(|problem| match problem.as_str() {
            "locked" => String::from(Fault::Locked),
            _ => Fault::Broken.into(),
        })?;
        pages.iter().map(|page| STANDARD.decode(page).map(Into::into).map_err(|_| Fault::Broken.into())).collect()
    }

    pub fn words(picture: &[u8]) -> Result<Vec<Word>, String> {
        super::super::call("scanWords", json!({ "picture": STANDARD.encode(picture) }))
    }
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
mod device {
    use super::*;

    pub fn pages(_: &[u8], _: usize) -> Result<Vec<Arc<[u8]>>, String> {
        Err("PDF pages can't be shown on this device".into())
    }

    pub fn words(_: &[u8]) -> Result<Vec<Word>, String> {
        Err("Text in pictures can't be read on this device".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_on_one_height_become_one_line() {
        let word = |text: &str, left: f64, top: f64| Word { text: text.into(), left, top, high: 10.0 };
        let read = rows(vec![word("Khan", 60.0, 31.0), word("Name", 0.0, 30.0), word("ID card", 0.0, 0.0), word("2031", 0.0, 48.0)]);
        assert_eq!(read, "ID card\nName  Khan\n2031");
        assert_eq!(rows(Vec::new()), "");
    }

    #[cfg(target_os = "macos")]
    pub fn pdf(lines: &[&str]) -> Vec<u8> {
        let drawn: String = lines.iter().map(|line| format!("({line}) Tj 0 -40 Td ")).collect();
        let text = format!("BT /F1 22 Tf 40 340 Td {drawn}ET");
        let parts = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 400] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ];
        let mut file = String::from("%PDF-1.4\n");
        let mut starts = Vec::new();
        for (at, part) in parts.iter().enumerate() {
            starts.push(file.len());
            file += &format!("{} 0 obj\n{part}\nendobj\n", at + 1);
        }
        let table = file.len();
        file += "xref\n0 6\n0000000000 65535 f \n";
        for start in starts {
            file += &format!("{start:010} 00000 n \n");
        }
        file += &format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
        file.into_bytes()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_pdf_page_is_drawn_and_its_words_are_read() {
        let pages = pages(&pdf(&["PASSPORT", "Surname KHAN", "Date of expiry 14 MAR 2031"]), 8).unwrap();
        assert_eq!(pages.len(), 1);
        let size = image::load_from_memory(&pages[0]).unwrap();
        assert_eq!((size.width(), size.height()), (2000, 1333));
        let read = words(&pages[0]).unwrap();
        for expected in ["PASSPORT", "KHAN", "14 MAR 2031"] {
            assert!(read.contains(expected), "{read}");
        }
        assert!(super::pages(b"%PDF-1.4 nothing here", 8).unwrap_err().contains("damaged"));
    }
}
