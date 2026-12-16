//! The capture overlay, drawn with GPUI in the Corporis design language.
//!
//! One [`Overlay`] covers one display with that display's frozen image. It
//! owns the selection and every bar around it, and hands what the user
//! chose — copy, save, close — to the app as an [`Outcome`].

mod overlay;
mod theme;

use std::borrow::Cow;

pub use overlay::{Outcome, Overlay};

/// The tool bar's icons, compiled in. Drawn for Oculi; none come from eSearch.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../icons/", $name, ".svg")))),*]
    };
}

const ICONS: &[(&str, &[u8])] = icons!(
    "close",
    "screens",
    "ocr",
    "search",
    "qr",
    "open",
    "pin",
    "pinlive",
    "record",
    "long",
    "translate",
    "copy",
    "save",
);

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(p, _)| *p == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<gpui::SharedString>> {
        Ok(ICONS.iter().filter(|(p, _)| p.starts_with(path)).map(|(p, _)| (*p).into()).collect())
    }
}
