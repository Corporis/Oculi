//! Text recognition, offline.
//!
//! The operating system's engine reads without a download. Once the person
//! has downloaded PP-OCRv6 small (31 MB) it reads instead: on real pages it
//! got more of the text exactly right, above all in Chinese and Japanese
//! (`spec/ocr.md`).

mod paddle;

use oculi_plugin::{Action, Error, Line, Models, Output, Plugin, RgbaImage, Text, image};

/// The operating system's engine, given by the app: calling it is `unsafe`,
/// which only the app's platform layer does.
pub struct System {
    pub name: &'static str,
    pub read: fn(&RgbaImage) -> Result<Vec<Line>, String>,
}

pub struct Ocr {
    /// `None` where the system has no engine.
    pub system: Option<System>,
}

const OCR: &str = "ocr";
/// A line of Chinese and one of English, for [`Plugin::warm`].
const SAMPLE: &[u8] = include_bytes!("sample.png");

impl Plugin for Ocr {
    fn id(&self) -> &'static str {
        "ocr"
    }

    fn actions(&self) -> &'static [Action] {
        &[Action { id: OCR, label: "Read text", on_enter: true, model: Some(&paddle::MODEL) }]
    }

    fn run(&self, action: &str, image: &RgbaImage, models: &Models) -> Result<Output, Error> {
        if action != OCR {
            return Err(Error::UnknownAction(action.into()));
        }
        let (engine, lines) = match (models.installed(&paddle::MODEL), &self.system) {
            (Some(dir), _) => ("PP-OCRv6", paddle::read(&dir, image)?),
            (None, Some(system)) => (system.name, (system.read)(image).map_err(Error::Failed)?),
            (None, None) => {
                return Err(Error::Failed("Download the model in Settings first".into()));
            }
        };
        Ok(Output::Text(Text::new(engine, lines)))
    }

    /// macOS compiles its recogniser the first time an app uses it, which
    /// takes up to a minute, and keeps the result. PP-OCRv6 has no such step.
    fn warm(&self) -> Result<(), Error> {
        let Some(system) = &self.system else { return Ok(()) };
        let sample = image::load_from_memory(SAMPLE).map_err(|e| Error::Failed(e.to_string()))?;
        (system.read)(&sample.into_rgba8()).map(|_| ()).map_err(Error::Failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(_: &RgbaImage) -> Result<Vec<Line>, String> {
        Ok(vec![Line::new("hello", [0.0, 0.0, 10.0, 10.0], vec![])])
    }

    fn run(ocr: Ocr, action: &str) -> Result<Output, Error> {
        ocr.run(action, &RgbaImage::new(4, 4), &Models::new("/nonexistent"))
    }

    #[test]
    fn without_a_model_the_system_reads() {
        let ocr = Ocr { system: Some(System { name: "System", read: hello }) };
        let Output::Text(text) = run(ocr, OCR).unwrap();
        assert_eq!((text.engine.as_str(), text.joined().as_str()), ("System", "hello"));
    }

    #[test]
    fn without_either_it_says_so() {
        assert!(matches!(run(Ocr { system: None }, OCR), Err(Error::Failed(_))));
    }

    #[test]
    fn warming_reads_the_sample() {
        let sees = |image: &RgbaImage| {
            assert!(image.width() > 100);
            Ok(vec![])
        };
        Ocr { system: Some(System { name: "System", read: sees }) }.warm().unwrap();
        Ocr { system: None }.warm().unwrap();
    }

    #[test]
    fn another_action_is_refused() {
        assert!(matches!(run(Ocr { system: None }, "qr"), Err(Error::UnknownAction(_))));
    }
}
