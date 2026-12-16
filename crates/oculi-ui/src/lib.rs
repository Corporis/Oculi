//! The capture overlay, drawn with GPUI in the Corporis design language.
//!
//! One [`Overlay`] covers one display with that display's frozen image. It
//! owns the selection and every bar around it, and hands what the user
//! chose — copy, save, close — to the app as an [`Outcome`]. What plugins
//! add, it asks the app for through [`Host`], and draws.

mod annotate;
mod host;
mod ops;
mod overlay;
mod pin;
mod reading;
mod theme;
mod toolbar;

use std::borrow::Cow;

pub use annotate::Annotator;
pub use host::{Host, ModelState, PluginAction};
pub use ops::{Ops, WindowOps};
pub use overlay::{Outcome, Overlay};
pub use pin::{PinAction, PinEvent, PinView};
pub use toolbar::SLOTS;

/// The tool bar's icons, compiled in. Drawn for Oculi; none come from eSearch.
pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../icons/", $name, ".svg")))),*]
    };
}

const ICONS: &[(&str, &[u8])] = icons!(
    "close",
    "copy",
    "dash",
    "done",
    "fill-half",
    "fill-none",
    "fill-solid",
    "long",
    "ocr",
    "open",
    "pin",
    "pinlive",
    "qr",
    "ratio",
    "record",
    "redo",
    "save",
    "screens",
    "search",
    "t-arrow",
    "t-blur",
    "t-ellipse",
    "t-eraser",
    "t-line",
    "t-magnifier",
    "t-marker",
    "t-mosaic",
    "t-number",
    "t-pen",
    "t-rect",
    "t-select",
    "t-text",
    "translate",
    "undo",
);

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS.iter().find(|(p, _)| *p == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<gpui::SharedString>> {
        Ok(ICONS.iter().filter(|(p, _)| p.starts_with(path)).map(|(p, _)| (*p).into()).collect())
    }
}
