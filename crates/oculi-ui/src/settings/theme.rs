//! Settings' colours: Nervi's, so the two windows read as one family. An
//! opaque detail, and a tinted material under the sidebar.

use gpui::Rgba;

/// How much of the sidebar's colour lies over the material, light and dark.
const SIDEBAR_TINT: [f32; 2] = [0.91, 0.88];
/// Under this, white text on the accent gives way to near-black.
const MIN_ON_ACCENT_CONTRAST: f32 = 3.0;

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub window: Rgba,
    pub sidebar: Rgba,
    pub card: Rgba,
    pub separator: Rgba,
    pub text: Rgba,
    pub secondary: Rgba,
    /// A push button's fill, at rest and held down.
    pub control: Rgba,
    pub pressed: Rgba,
    /// The chosen sidebar row.
    pub selection: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub danger: Rgba,
}

impl Theme {
    /// `accent` is macOS's `AppleAccentColor`; `opaque` when the person asks
    /// for less transparency.
    pub fn new(dark: bool, accent: Option<isize>, opaque: bool) -> Self {
        let ink = |alpha| rgba(if dark { 0xffffff } else { 0x000000 }, alpha);
        let pick = |light, dark_value| rgba(if dark { dark_value } else { light }, 1.0);
        let tint = if opaque { 1.0 } else { SIDEBAR_TINT[usize::from(dark)] };
        let accent = accent_color(accent, dark);
        let white = rgba(0xffffff, 1.0);
        Self {
            window: pick(0xf7f8fa, 0x191e27),
            sidebar: Rgba { a: tint, ..pick(0xe9edf3, 0x121720) },
            card: pick(0xffffff, 0x232a36),
            separator: pick(0xe0e5ec, 0x374151),
            text: ink(if dark { 0.88 } else { 0.85 }),
            secondary: ink(if dark { 0.68 } else { 0.62 }),
            control: pick(0xeef1f5, 0x394251),
            pressed: pick(0xcbd3df, 0x505c6e),
            selection: ink(if dark { 0.12 } else { 0.08 }),
            accent,
            on_accent: if contrast(white, accent) >= MIN_ON_ACCENT_CONTRAST {
                white
            } else {
                rgba(0x000000, 0.85)
            },
            danger: pick(0xff3b30, 0xff453a),
        }
    }
}

/// Graphite is -1, then red, orange, yellow, green, blue, purple and pink
/// from 0. Absent is blue.
fn accent_color(code: Option<isize>, dark: bool) -> Rgba {
    let [light, dark_value] = match code {
        Some(-1) => [0x8c8c8c, 0x989898],
        Some(0) => [0xff3b30, 0xff453a],
        Some(1) => [0xff9500, 0xff9f0a],
        Some(2) => [0xffcc00, 0xffd60a],
        Some(3) => [0x28cd41, 0x32d74b],
        Some(5) => [0xaf52de, 0xbf5af2],
        Some(6) => [0xff2d55, 0xff375f],
        _ => [0x007aff, 0x0a84ff],
    };
    rgba(if dark { dark_value } else { light }, 1.0)
}

fn rgba(hex: u32, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..gpui::rgb(hex) }
}

/// WCAG contrast of two opaque colours.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminance(color: Rgba) -> f32 {
    let linear = |channel: f32| {
        if channel <= 0.040_45 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebar_is_solid_when_transparency_is_reduced() {
        assert!(Theme::new(true, None, false).sidebar.a < 1.0);
        assert_eq!(Theme::new(true, None, true).sidebar.a, 1.0);
    }

    #[test]
    fn text_on_a_light_accent_is_dark() {
        assert_eq!(Theme::new(false, Some(2), true).on_accent.r, 0.0);
        assert_eq!(Theme::new(false, None, true).on_accent.r, 1.0);
    }
}
