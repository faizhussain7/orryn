use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Rgb, RgbImage};

use crate::genui::{Picture, UiBlock};
use crate::llm::Photo;

pub const MOST: usize = 4;
const LONGEST: u32 = 1280;
const LARGE: u32 = 2400;
const FACE: u32 = 720;
const THUMB: u32 = 480;
const QUALITY: u8 = 88;
const APPLE: &[&[u8]] = &[b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1", b"avif"];

fn foreign(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|brand| APPLE.contains(&brand))
}

pub fn is_photo(head: &[u8]) -> bool {
    foreign(head) || image::guess_format(head).is_ok_and(|format| format.reading_enabled())
}

pub fn is_photo_file(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 32];
    std::fs::File::open(path)
        .and_then(|mut file| file.read(&mut head))
        .is_ok_and(|read| is_photo(&head[..read]))
}

pub fn prepare(bytes: &[u8]) -> Result<Arc<[u8]>, String> {
    sized(bytes, LONGEST)
}

pub fn large(bytes: &[u8]) -> Result<Arc<[u8]>, String> {
    sized(bytes, LARGE)
}

pub fn thumb(bytes: &[u8]) -> Result<Arc<[u8]>, String> {
    sized(bytes, THUMB)
}

pub fn portrait(bytes: &[u8]) -> Result<Arc<[u8]>, String> {
    let picture = opened(bytes)?;
    let side = picture.width().min(picture.height());
    let (left, top) = ((picture.width() - side) / 2, (picture.height() - side) / 4);
    let kept = side.min(FACE);
    pressed(picture.crop_imm(left, top, side, side).resize_exact(kept, kept, FilterType::Triangle))
}

fn opened(bytes: &[u8]) -> Result<DynamicImage, String> {
    let converted = foreign(bytes).then(|| crate::platform::to_jpeg(bytes)).transpose()?;
    decode(converted.as_deref().unwrap_or(bytes))
        .map_err(|_| "This picture couldn't be opened. It may be damaged or of a kind Orryn can't read.".into())
}

fn sized(bytes: &[u8], longest: u32) -> Result<Arc<[u8]>, String> {
    let picture = opened(bytes)?;
    let picture = if picture.width().max(picture.height()) > longest {
        picture.resize(longest, longest, FilterType::Triangle)
    } else {
        picture
    };
    pressed(picture)
}

pub fn from_pixels(width: u32, height: u32, pixels: &[u8]) -> Result<Arc<[u8]>, String> {
    let colours = pixels.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect();
    let picture = RgbImage::from_raw(width, height, colours).ok_or("The page could not be drawn")?;
    pressed(DynamicImage::ImageRgb8(picture))
}

fn pressed(picture: DynamicImage) -> Result<Arc<[u8]>, String> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode_image(&on_white(picture))
        .map_err(|e| format!("This picture couldn't be prepared: {e}"))?;
    Ok(out.into())
}

fn decode(bytes: &[u8]) -> image::ImageResult<DynamicImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let turn = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turn);
    Ok(picture)
}

fn on_white(picture: DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.into_rgb8();
    }
    let picture = picture.into_rgba8();
    RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, a] = picture.get_pixel(x, y).0.map(u16::from);
        Rgb([r, g, b].map(|part| ((part * a + 255 * (255 - a)) / 255) as u8))
    })
}

pub fn attached(name: String, bytes: Arc<[u8]>) -> Picture {
    Picture { id: uuid::Uuid::new_v4().to_string(), title: name, page_url: String::new(), bytes }
}

pub fn question(count: usize) -> &'static str {
    if count == 1 { "What is in this photo?" } else { "What is in these photos?" }
}

pub fn block(photos: Vec<Picture>) -> Option<UiBlock> {
    (!photos.is_empty()).then(|| UiBlock::Gallery { title: "Photos".into(), items: photos })
}

pub fn shown(blocks: &[UiBlock]) -> impl Iterator<Item = &Picture> {
    blocks
        .iter()
        .filter_map(|block| match block {
            UiBlock::Gallery { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
}

pub fn for_model(picture: &Picture) -> Photo {
    Photo { id: picture.id.clone(), bytes: picture.bytes.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, alpha])))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn a_photo_is_made_small_and_kept_in_shape() {
        let ready = decode(&prepare(&png(2560, 640, 255)).unwrap()).unwrap();
        assert_eq!((ready.width(), ready.height()), (1280, 320));
        let small = decode(&prepare(&png(40, 30, 255)).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (40, 30));
    }

    #[test]
    fn a_photo_taken_sideways_is_turned_upright() {
        let mut plain = Vec::new();
        JpegEncoder::new(&mut plain).encode_image(&RgbImage::new(40, 20)).unwrap();
        let turned: &[u8] = b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let photo = [&plain[..2], turned, &plain[2..]].concat();
        let ready = decode(&prepare(&photo).unwrap()).unwrap();
        assert_eq!((ready.width(), ready.height()), (20, 40));
    }

    #[test]
    fn see_through_parts_become_white_not_black() {
        let ready = decode(&prepare(&png(16, 16, 0)).unwrap()).unwrap().into_rgb8();
        assert!(ready.get_pixel(8, 8).0.iter().all(|part| *part > 250));
    }

    #[test]
    fn a_photo_is_known_by_what_is_inside_it() {
        assert!(is_photo(&png(2, 2, 255)));
        assert!(is_photo(b"\0\0\0\x18ftypheic\0\0\0\0"));
        assert!(!is_photo(b"\0\0\0\x18ftypisom\0\0\0\0"));
        assert!(!is_photo(b"%PDF-1.7"));
        assert!(!is_photo(b"plain words"));
        assert!(prepare(b"plain words").is_err());
    }
}
