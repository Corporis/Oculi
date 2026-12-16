//! The colour under the pointer, in every format the mouse bar offers.
//!
//! The formats and their order are eSearch's (`allColorFormat`): HEX, RGB,
//! HSL, HSV, HWB, LAB, LCH, OKLAB, OKLCH, CMYK. Each is written as CSS would
//! write it, so a copied value pastes into a style sheet. LAB and LCH use the
//! CSS white point, D50.

/// An 8-bit sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Text that reads on this colour: black on light, white on dark.
    pub fn is_light(self) -> bool {
        let [r, g, b] = self.linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b > 0.18
    }

    fn unit(self) -> [f64; 3] {
        [self.r as f64 / 255.0, self.g as f64 / 255.0, self.b as f64 / 255.0]
    }

    fn linear(self) -> [f64; 3] {
        self.unit().map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Hex,
    Rgb,
    Hsl,
    Hsv,
    Hwb,
    Lab,
    Lch,
    Oklab,
    Oklch,
    Cmyk,
}

impl Format {
    pub const ALL: [Format; 10] = [
        Format::Hex,
        Format::Rgb,
        Format::Hsl,
        Format::Hsv,
        Format::Hwb,
        Format::Lab,
        Format::Lch,
        Format::Oklab,
        Format::Oklch,
        Format::Cmyk,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Format::Hex => "HEX",
            Format::Rgb => "RGB",
            Format::Hsl => "HSL",
            Format::Hsv => "HSV",
            Format::Hwb => "HWB",
            Format::Lab => "LAB",
            Format::Lch => "LCH",
            Format::Oklab => "OKLAB",
            Format::Oklch => "OKLCH",
            Format::Cmyk => "CMYK",
        }
    }

    /// `c` in this format, as CSS writes it.
    pub fn css(self, c: Rgb) -> String {
        match self {
            Format::Hex => format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b),
            Format::Rgb => format!("rgb({} {} {})", c.r, c.g, c.b),
            Format::Hsl => {
                let (h, s, l) = hsl(c);
                format!("hsl({}deg {}% {}%)", n(h), n(s * 100.0), n(l * 100.0))
            }
            Format::Hsv => {
                let (h, s, v) = hsv(c);
                format!("hsv({} {}% {}%)", n(h), n(s * 100.0), n(v * 100.0))
            }
            Format::Hwb => {
                let (h, s, v) = hsv(c);
                format!("hwb({} {}% {}%)", n(h), n((1.0 - s) * v * 100.0), n((1.0 - v) * 100.0))
            }
            Format::Lab => {
                let [l, a, b] = lab(c);
                format!("lab({}% {} {})", n(l), n(a), n(b))
            }
            Format::Lch => {
                let [l, a, b] = lab(c);
                let (ch, h) = polar(a, b);
                format!("lch({}% {} {}deg)", n(l), n(ch), n(h))
            }
            Format::Oklab => {
                let [l, a, b] = oklab(c);
                format!("oklab({}% {} {})", n(l * 100.0), n4(a), n4(b))
            }
            Format::Oklch => {
                let [l, a, b] = oklab(c);
                let (ch, h) = polar(a, b);
                format!("oklch({}% {} {}deg)", n(l * 100.0), n4(ch), n(h))
            }
            Format::Cmyk => {
                let [r, g, b] = c.unit();
                let k = 1.0 - r.max(g).max(b);
                let part = |x: f64| if k >= 1.0 { 0.0 } else { (1.0 - x - k) / (1.0 - k) * 100.0 };
                format!("cmyk({}% {}% {}% {}%)", n(part(r)), n(part(g)), n(part(b)), n(k * 100.0))
            }
        }
    }

    /// What the mouse bar shows large: the CSS value without its function
    /// name, as eSearch shows it — `58 123 213`, `213° 64% 53%`.
    pub fn short(self, c: Rgb) -> String {
        let css = self.css(c);
        match (css.find('('), css.rfind(')')) {
            (Some(open), Some(close)) => css[open + 1..close].replace("deg", "°"),
            _ => css,
        }
    }
}

/// Two decimals at most, no trailing zeros, no `-0`.
fn n(v: f64) -> String {
    trim(format!("{:.2}", v))
}

fn n4(v: f64) -> String {
    trim(format!("{:.4}", v))
}

fn trim(s: String) -> String {
    let s =
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if s == "-0" { "0".into() } else { s }
}

fn hue(r: f64, g: f64, b: f64, max: f64, d: f64) -> f64 {
    if d == 0.0 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}

fn hsl(c: Rgb) -> (f64, f64, f64) {
    let [r, g, b] = c.unit();
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let l = (max + min) / 2.0;
    let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
    (hue(r, g, b, max, d), s, l)
}

fn hsv(c: Rgb) -> (f64, f64, f64) {
    let [r, g, b] = c.unit();
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let s = if max == 0.0 { 0.0 } else { d / max };
    (hue(r, g, b, max, d), s, max)
}

fn polar(a: f64, b: f64) -> (f64, f64) {
    let chroma = (a * a + b * b).sqrt();
    let h = if chroma < 1e-4 { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
    (chroma, h)
}

/// CIE Lab relative to D50, as CSS `lab()` defines it.
fn lab(c: Rgb) -> [f64; 3] {
    let [r, g, b] = c.linear();
    // sRGB → XYZ (D65), then Bradford to D50 (the CSS Color 4 matrices).
    let x65 = 0.4123907992659595 * r + 0.357584339383878 * g + 0.1804807884018343 * b;
    let y65 = 0.21263900587151036 * r + 0.715168678767756 * g + 0.07219231536073371 * b;
    let z65 = 0.01933081871559185 * r + 0.11919477979462599 * g + 0.9505321522496606 * b;
    let x = 1.0479298208405488 * x65 + 0.022946793341019088 * y65 - 0.05019222954313557 * z65;
    let y = 0.029627815688159344 * x65 + 0.990434484573249 * y65 - 0.01707382502938514 * z65;
    let z = -0.009243058152591178 * x65 + 0.015055144896577895 * y65 + 0.7518742899580008 * z65;
    let (xn, yn, zn) = (0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585);
    let f = |t: f64| {
        let e = 216.0 / 24389.0;
        let k = 24389.0 / 27.0;
        if t > e { t.cbrt() } else { (k * t + 16.0) / 116.0 }
    };
    let (fx, fy, fz) = (f(x / xn), f(y / yn), f(z / zn));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Björn Ottosson's OKLab.
fn oklab(c: Rgb) -> [f64; 3] {
    let [r, g, b] = c.linear();
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb::new(255, 0, 0);
    const WHITE: Rgb = Rgb::new(255, 255, 255);
    const BLUE: Rgb = Rgb::new(0x3a, 0x7b, 0xd5);

    #[test]
    fn simple_formats() {
        assert_eq!(Format::Hex.css(BLUE), "#3a7bd5");
        assert_eq!(Format::Rgb.css(BLUE), "rgb(58 123 213)");
        assert_eq!(Format::Hsl.css(RED), "hsl(0deg 100% 50%)");
        assert_eq!(Format::Hsv.css(RED), "hsv(0 100% 100%)");
        assert_eq!(Format::Hwb.css(RED), "hwb(0 0% 0%)");
        assert_eq!(Format::Cmyk.css(RED), "cmyk(0% 100% 100% 0%)");
        assert_eq!(Format::Cmyk.css(Rgb::new(0, 0, 0)), "cmyk(0% 0% 0% 100%)");
    }

    #[test]
    fn perceptual_formats_match_css_reference_values() {
        // CSS Color 4: red is lab(54.29% 80.8 69.89), oklab(62.8% 0.2249 0.1258).
        assert_eq!(Format::Lab.css(RED), "lab(54.29% 80.8 69.89)");
        assert_eq!(Format::Oklab.css(RED), "oklab(62.8% 0.2249 0.1258)");
        assert_eq!(Format::Lab.css(WHITE), "lab(100% 0 0)");
        assert_eq!(Format::Oklch.css(WHITE), "oklch(100% 0 0deg)");
        assert!(Format::Lch.css(RED).starts_with("lch(54.29% 106.8"));
    }

    #[test]
    fn short_form_drops_the_function_and_uses_degrees() {
        assert_eq!(Format::Rgb.short(BLUE), "58 123 213");
        assert_eq!(Format::Hex.short(BLUE), "#3a7bd5");
        assert!(Format::Hsl.short(BLUE).contains('°'));
    }

    #[test]
    fn every_format_is_offered_in_esearch_order() {
        let labels: Vec<_> = Format::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(
            labels,
            ["HEX", "RGB", "HSL", "HSV", "HWB", "LAB", "LCH", "OKLAB", "OKLCH", "CMYK"]
        );
    }

    #[test]
    fn text_colour_follows_lightness() {
        assert!(WHITE.is_light());
        assert!(!Rgb::new(20, 20, 20).is_light());
    }
}
