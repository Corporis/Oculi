//! PP-OCRv6 small, through oar-ocr and ONNX Runtime, on the CPU: find the
//! lines, cut each out, read it.
//!
//! oar-ocr's own pipeline does the same, but that crate and GPUI pin
//! versions of `unicode-properties` that exclude each other; its core crate
//! does not.

use std::path::Path;

use image::DynamicImage;
use oar_ocr_core::{
    core::traits::{
        adapter::{AdapterBuilder, ModelAdapter},
        task::ImageTaskInput,
    },
    domain::{adapters::TextRecognitionAdapterBuilder, tasks::text_detection::TextDetectionConfig},
    predictors::TextDetectionPredictor,
    processors::LimitType,
    utils::get_rotate_crop_image,
};
use oculi_plugin::{Error, Line, Model, ModelFile, RgbaImage, image};

macro_rules! file {
    ($name:literal, $bytes:literal, $sha256:literal) => {
        ModelFile {
            name: $name,
            bytes: $bytes,
            sha256: $sha256,
            urls: &[
                concat!("https://www.modelscope.cn/models/greatv/oar-ocr/resolve/master/", $name),
                concat!("https://github.com/GreatV/oar-ocr/releases/download/v0.7.0/", $name),
            ],
        }
    };
}

const DETECTION: &str = "pp-ocrv6_small_det.onnx";
const RECOGNITION: &str = "pp-ocrv6_small_rec.onnx";
const CHARACTERS: &str = "ppocrv6_dict.txt";

pub const MODEL: Model = Model {
    id: "pp-ocrv6-small",
    label: "PP-OCRv6",
    note: "More accurate than the recognition in macOS, most of all for Chinese and Japanese. Without it, Oculi uses the one in macOS.",
    files: &[
        file!(
            "pp-ocrv6_small_det.onnx",
            9_880_512,
            "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e"
        ),
        file!(
            "pp-ocrv6_small_rec.onnx",
            21_159_378,
            "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634"
        ),
        file!(
            "ppocrv6_dict.txt",
            74_947,
            "b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d"
        ),
    ],
};

/// oar-ocr's settings for ordinary pages, which the accuracy in
/// `spec/ocr.md` was measured with.
const FINDING: TextDetectionConfig = TextDetectionConfig {
    score_threshold: 0.3,
    box_threshold: 0.6,
    unclip_ratio: 2.0,
    max_candidates: 1000,
    limit_side_len: Some(960),
    limit_type: Some(LimitType::Max),
    max_side_len: Some(4000),
};

/// Read `image` with the model in `dir`.
pub fn read(dir: &Path, image: &RgbaImage) -> Result<Vec<Line>, Error> {
    let failed = |error: &dyn std::fmt::Display| Error::Failed(error.to_string());
    let finder = TextDetectionPredictor::builder()
        .with_config(FINDING)
        .build(dir.join(DETECTION))
        .map_err(|e| failed(&e))?;
    let characters = std::fs::read_to_string(dir.join(CHARACTERS)).map_err(|e| failed(&e))?;
    let reader = TextRecognitionAdapterBuilder::new()
        .character_dict(characters.lines().map(str::to_string).collect())
        .return_word_box(true)
        .build(dir.join(RECOGNITION))
        .map_err(|e| failed(&e))?;

    let page = DynamicImage::ImageRgba8(image.clone()).into_rgb8();
    let found = finder.predict(vec![page.clone()]).map_err(|e| failed(&e))?;
    let mut lines = Vec::new();
    for b in found.detections.into_iter().flatten().map(|d| d.bbox) {
        // A box with no pixels in it has no text either.
        let Ok(line) = get_rotate_crop_image(&page, &b.points) else { continue };
        // One line at a time: in a batch every line is padded to the longest,
        // which took twice as long on real pages.
        let read = reader.execute(ImageTaskInput::new(vec![line]), None).map_err(|e| failed(&e))?;
        let (x, y) = (b.x_min(), b.y_min());
        let place = [x, y, b.x_max() - x, b.y_max() - y];
        lines.extend(
            read.texts
                .into_iter()
                .zip(read.char_positions)
                .map(|(text, centres)| Line::new(text, place, starts(x, place[2], &centres))),
        );
    }
    Ok(lines)
}

/// Where each character starts: halfway between its centre and the last
/// one's. The model gives centres, as fractions of the line.
fn starts(x: f32, width: f32, centres: &[f32]) -> Vec<f32> {
    let first = (!centres.is_empty()).then_some(x);
    let halfway = centres.windows(2).map(|c| x + width * (c[0] + c[1]) / 2.0);
    first.into_iter().chain(halfway).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_meet_halfway_between_their_centres() {
        assert_eq!(starts(100.0, 10.0, &[0.2, 0.4, 0.8]), [100.0, 103.0, 106.0]);
        assert!(starts(100.0, 10.0, &[]).is_empty());
    }

    #[test]
    fn the_names_read_are_the_names_downloaded() {
        let names: Vec<_> = MODEL.files.iter().map(|f| f.name).collect();
        assert_eq!(names, [DETECTION, RECOGNITION, CHARACTERS]);
    }
}
