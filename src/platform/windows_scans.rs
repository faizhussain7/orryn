use std::sync::Arc;

use windows::Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::ERROR_WRONG_PASSWORD;
use windows::core::Result as Outcome;

use super::scans::{Fault, LONGEST, Word};

const LANGUAGES: usize = 3;

pub fn pages(pdf: &[u8], most: usize) -> Result<Vec<Arc<[u8]>>, String> {
    let document = opened(pdf).map_err(|e| if e.code() == ERROR_WRONG_PASSWORD.to_hresult() { Fault::Locked } else { Fault::Broken })?;
    let count = document.PageCount().map_err(|_| Fault::Broken)?.min(most as u32);
    (0..count)
        .map(|at| {
            let picture = document.GetPage(at).and_then(|page| drawn(&page)).map_err(|_| Fault::Broken)?;
            crate::photo::large(&picture)
        })
        .collect()
}

fn opened(pdf: &[u8]) -> Outcome<PdfDocument> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(pdf)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

fn drawn(page: &PdfPage) -> Outcome<Vec<u8>> {
    let size = page.Size()?;
    let options = PdfPageRenderOptions::new()?;
    if size.Width >= size.Height {
        options.SetDestinationWidth(LONGEST as u32)?;
    } else {
        options.SetDestinationHeight(LONGEST as u32)?;
    }
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &options)?.join()?;
    let length = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(length)?.join()?;
    let mut bytes = vec![0; length as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

pub fn words(picture: &[u8]) -> Result<Vec<Word>, String> {
    let grey = image::load_from_memory(picture).map_err(|e| format!("The scan could not be opened: {e}"))?.to_luma8();
    read(&grey).map_err(|e| format!("The text on this scan could not be read: {}", e.message()))
}

fn read(grey: &image::GrayImage) -> Outcome<Vec<Word>> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(grey.as_raw())?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Gray8, grey.width() as i32, grey.height() as i32)?;
    let mut all = Vec::new();
    for language in OcrEngine::AvailableRecognizerLanguages()?.into_iter().take(LANGUAGES) {
        let below = all.len() as f64 * f64::from(grey.height());
        for line in OcrEngine::TryCreateFromLanguage(&language)?.RecognizeAsync(&bitmap)?.join()?.Lines()? {
            let areas = line.Words()?.into_iter().map(|word| word.BoundingRect()).collect::<Outcome<Vec<_>>>()?;
            let edge = |pick: fn(&windows::Foundation::Rect) -> f32| areas.iter().map(pick).fold(f32::MAX, f32::min);
            all.push(Word {
                text: line.Text()?.to_string(),
                left: edge(|area| area.X).into(),
                top: below + f64::from(edge(|area| area.Y)),
                high: areas.iter().map(|area| area.Height).fold(0.0, f32::max).into(),
            });
        }
    }
    Ok(all)
}
