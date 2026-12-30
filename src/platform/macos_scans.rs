use std::ffi::c_void;
use std::sync::Arc;

use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImageAlphaInfo, CGImageByteOrderInfo, CGPDFBox, CGPDFDocument, CGPDFPage,
};
use objc2_foundation::{NSArray, NSData, NSDictionary};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};

use super::scans::{Fault, LONGEST, Word};

pub fn pages(pdf: &[u8], most: usize) -> Result<Vec<Arc<[u8]>>, String> {
    let data = CFData::from_bytes(pdf);
    let provider = CGDataProvider::with_cf_data(Some(&data)).ok_or(Fault::Broken)?;
    let document = CGPDFDocument::with_provider(Some(&provider)).ok_or(Fault::Broken)?;
    if !CGPDFDocument::is_unlocked(Some(&document)) {
        return Err(Fault::Locked.into());
    }
    let count = CGPDFDocument::number_of_pages(Some(&document)).min(most);
    (1..=count)
        .map(|number| {
            let page = CGPDFDocument::page(Some(&document), number).ok_or(Fault::Broken)?;
            drawn(&page)
        })
        .collect()
}

fn drawn(page: &CGPDFPage) -> Result<Arc<[u8]>, String> {
    let area = CGPDFPage::box_rect(Some(page), CGPDFBox::CropBox).size;
    let turned = CGPDFPage::rotation_angle(Some(page)) % 180 != 0;
    let size = if turned { CGSize::new(area.height, area.width) } else { area };
    let scale = LONGEST / size.width.max(size.height);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Fault::Broken.into());
    }
    let (width, height) = ((size.width * scale).round().max(1.0) as usize, (size.height * scale).round().max(1.0) as usize);
    let mut pixels = vec![255u8; width * height * 4];
    let colours = CGColorSpace::new_device_rgb();
    let kind = CGImageAlphaInfo::NoneSkipLast.0 | CGImageByteOrderInfo::Order32Big.0;
    let context = unsafe {
        CGBitmapContextCreate(pixels.as_mut_ptr().cast::<c_void>(), width, height, 8, width * 4, colours.as_deref(), kind)
    };
    let context = context.ok_or(Fault::Broken)?;
    let place = CGRect::new(CGPoint::new(0.0, 0.0), size);
    CGContext::scale_ctm(Some(&context), scale, scale);
    CGContext::concat_ctm(Some(&context), CGPDFPage::drawing_transform(Some(page), CGPDFBox::CropBox, place, 0, true));
    CGContext::draw_pdf_page(Some(&context), Some(page));
    drop(context);
    crate::photo::from_pixels(width as u32, height as u32, &pixels)
}

pub fn words(picture: &[u8]) -> Result<Vec<Word>, String> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(false);
        request.setAutomaticallyDetectsLanguage(true);
        let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &NSData::with_bytes(picture), &NSDictionary::new());
        let asked: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[asked]))
            .map_err(|e| format!("The text on this scan could not be read: {}", e.localizedDescription()))?;
        let seen = request.results().map(|seen| seen.to_vec()).unwrap_or_default();
        let words = seen.iter().filter_map(|line| {
            let best = line.topCandidates(1).firstObject()?;
            let area = unsafe { line.boundingBox() };
            Some(Word {
                text: best.string().to_string(),
                left: area.origin.x,
                top: 1.0 - area.origin.y - area.size.height,
                high: area.size.height,
            })
        });
        Ok(words.collect())
    })
}
