//! Colours and sizes for the overlay, from Cordis's tokens so Oculi's bars
//! read as the same family as Cordis's panels.

use cordis_ui::{Chrome, ink::Ink};
use gpui::{Hsla, Rgba};

/// eSearch's default mask, `#0008`: black at 8/15.
pub const MASK_ALPHA: f32 = 0x88 as f32 / 255.0;
/// The bars' height, from the Figma Capture frame.
pub const BAR: f32 = 28.0;
/// Gap between the selection and a bar.
pub const GAP: f32 = Chrome::SPACE_GROUP;
pub const TOOL: f32 = 32.0;
pub const HANDLE: f32 = 8.0;
/// The loupe: eSearch shows 15×15 pixels.
pub const LOUPE_CELLS: i32 = 15;
pub const LOUPE_CELL: f32 = 8.0;
pub const RADIUS: f32 = Chrome::POPOVER_RADIUS;
pub const CONTROL_RADIUS: f32 = Chrome::CONTROL_RADIUS;

pub fn hex(rgb: u32, alpha: f32) -> Hsla {
    Rgba {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a: alpha,
    }
    .into()
}

/// The roles the overlay paints with.
#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: Hsla,
    pub text: Hsla,
    pub subtle: Hsla,
    pub separator: Hsla,
    pub accent: Hsla,
    pub hover: Hsla,
    pub mask: Hsla,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        let ink = Ink::for_dark(dark);
        Self {
            surface: hex(ink.surface, 0.94),
            text: hex(ink.text, ink.text_alpha),
            subtle: hex(ink.subtle, ink.subtle_alpha),
            separator: hex(ink.separator, ink.separator_alpha),
            accent: hex(ink.accent, 1.0),
            hover: hex(ink.text, 0.08),
            mask: hex(0, MASK_ALPHA),
        }
    }
}
