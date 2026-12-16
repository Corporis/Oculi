//! Text recognition by Apple's Vision framework: on the Mac already, nothing
//! to download.

#![allow(unsafe_code)]

use std::io::Cursor;

use image::{ImageFormat, RgbaImage};
use objc2::{AnyThread, msg_send, rc::Retained};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRecognizedTextObservation,
    VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel,
};
use oculi_plugin::Line;

/// In order of preference. Chinese first: that recogniser reads English too,
/// the English one reads nothing else. Left to detect the language, Vision
/// takes icons for other scripts and compiles a model for each, 20 s a time.
const LANGUAGES: [&str; 4] = ["zh-Hans", "zh-Hant", "ja-JP", "en-US"];

pub fn read_text(image: &RgbaImage) -> Result<Vec<Line>, String> {
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).map_err(|e| e.to_string())?;

    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    let languages = LANGUAGES.map(NSString::from_str);
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&languages));
    request.setAutomaticallyDetectsLanguage(false);
    // Correction rewrites code, names and paths into words.
    request.setUsesLanguageCorrection(false);

    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &NSData::with_bytes(png.get_ref()),
        &NSDictionary::new(),
    );
    let requests: Retained<NSArray<VNRequest>> =
        NSArray::from_retained_slice(&[request.clone().into_super().into_super()]);
    handler.performRequests_error(&requests).map_err(|e| e.localizedDescription().to_string())?;

    let (w, h) = (image.width() as f32, image.height() as f32);
    let found = request.results().map(|r| r.to_vec()).unwrap_or_default();
    Ok(found.iter().filter_map(|f| line(f, w, h)).collect())
}

/// Vision measures in fractions of the image, up from its bottom left.
fn line(found: &VNRecognizedTextObservation, w: f32, h: f32) -> Option<Line> {
    let read = found.topCandidates(1).firstObject()?;
    let text = read.string().to_string();
    // SAFETY: reads a stored rectangle; `found` is alive.
    let b = unsafe { found.boundingBox() };
    let height = b.size.height as f32 * h;
    let y = h - b.origin.y as f32 * h - height;
    let place = [b.origin.x as f32 * w, y, b.size.width as f32 * w, height];
    let starts = starts(&read, &text, w);
    Some(Line::new(text, place, starts))
}

/// Where each character starts. Vision has no place for a space: it starts
/// where the character before it ends.
fn starts(read: &VNRecognizedText, text: &str, w: f32) -> Vec<f32> {
    let mut at = 0;
    let mut end = 0.0;
    let mut starts = Vec::new();
    for c in text.chars() {
        let units = c.len_utf16();
        let Some((x, width)) = place(read, NSRange::new(at, units)) else { return Vec::new() };
        let x = if width > 0.0 { x } else { end };
        starts.push(x * w);
        end = x + width;
        at += units;
    }
    starts
}

/// The left edge and width of `range`, in UTF-16 units of the text.
fn place(read: &VNRecognizedText, range: NSRange) -> Option<(f32, f32)> {
    // objc2-vision leaves this method out.
    // SAFETY: the signature is Apple's, `- (nullable VNRectangleObservation *)
    // boundingBoxForRange:(NSRange)range error:(NSError **)error`.
    let found: Result<Retained<VNRectangleObservation>, Retained<NSError>> =
        unsafe { msg_send![read, boundingBoxForRange: range, error: _] };
    // SAFETY: reads a stored rectangle; the observation is alive.
    let b = unsafe { found.ok()?.boundingBox() };
    Some((b.origin.x as f32, b.size.width as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Hello world" over "截屏文字识别", from 16 px in, about 28 px a
    /// Chinese character.
    const SAMPLE: &[u8] = include_bytes!("../../../plugins/ocr/src/sample.png");

    #[test]
    fn every_character_is_where_it_is_drawn() {
        let sample = image::load_from_memory(SAMPLE).unwrap().into_rgba8();
        let lines = read_text(&sample).unwrap();
        let texts: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["Hello world", "截屏文字识别"]);
        for line in &lines {
            assert!((line.x - 16.0).abs() < 8.0, "{line:?}");
        }
        assert!(lines[0].y < lines[1].y);
        for i in 0..6 {
            assert!((lines[1].edge(i) - (16.0 + 28.0 * i as f32)).abs() < 10.0, "{:?}", lines[1]);
        }
        // As drawn: "o" from 70 px, the space from 85, "w" from 92.
        for (i, x) in [(4, 70.0), (5, 87.0), (6, 92.0)] {
            assert!((lines[0].edge(i) - x).abs() < 6.0, "{i}: {:?}", lines[0]);
        }
    }
}
