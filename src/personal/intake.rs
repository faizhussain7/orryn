use std::io::Read;

use super::papers::LARGEST;
use super::scan::{self, Scan};
use super::Copy;

pub struct Taken {
    pub copy: Copy,
    pub scan: Scan,
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF")
}

fn stem(name: &str) -> &str {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub fn copy(name: &str, from: impl Read) -> Result<Copy, String> {
    let mut bytes = Vec::new();
    from.take(LARGEST + 1).read_to_end(&mut bytes).map_err(|e| format!("Could not read that file: {e}"))?;
    if bytes.len() as u64 > LARGEST {
        return Err("Documents up to 20 MB can be kept here".into());
    }
    if is_pdf(&bytes) {
        return Ok(Copy::new(&format!("{}.pdf", stem(name)), bytes.into()));
    }
    if !crate::photo::is_photo(&bytes) {
        return Err("Choose a photo or a PDF of the document".into());
    }
    Ok(Copy::new(&format!("{}.jpg", stem(name)), crate::photo::large(&bytes)?))
}

pub fn take(name: &str, from: impl Read, known: &[String]) -> Result<Taken, String> {
    let copy = copy(name, from)?;
    if is_pdf(&copy.bytes) {
        crate::platform::scans::pages(&copy.bytes, 1)?;
    }
    let scan = scan::read(&copy.bytes, known);
    Ok(Taken { copy, scan })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_photos_and_pdfs_are_kept() {
        let pdf = copy("folder/lease.scan.PDF", &b"%PDF-1.7 small"[..]).unwrap();
        assert_eq!((pdf.name.as_str(), &pdf.bytes[..4]), ("lease.scan.pdf", &b"%PDF"[..]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(40, 20).write_to(&mut png, image::ImageFormat::Png).unwrap();
        assert_eq!(copy("id.png", &png.into_inner()[..]).unwrap().name, "id.jpg");
        assert!(copy("notes.txt", &b"plain words"[..]).is_err());
        assert!(copy("large.pdf", std::io::repeat(b'%')).unwrap_err().contains("20 MB"));
    }
}
