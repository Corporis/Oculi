//! A pin: an image floating above every window.
//!
//! [`Pin`] is everything about a pin but its pixels and its window: how it is
//! cropped, turned, flipped, zoomed and filtered, and how a point in its
//! window maps back to the source image, where annotations live.

use crate::annot::Pt;
use crate::geom::{Rect, Size};

/// Quarter turns clockwise and flips, applied flip first, then turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    pub quarter: u8,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl Orientation {
    pub fn rotate_right(&mut self) {
        self.quarter = (self.quarter + 1) % 4;
    }

    pub fn rotate_left(&mut self) {
        self.quarter = (self.quarter + 3) % 4;
    }

    /// Mirror left to right as the pin is seen now, whatever its turn.
    pub fn flip_horizontal(&mut self) {
        if self.quarter % 2 == 1 { self.flip_v = !self.flip_v } else { self.flip_h = !self.flip_h }
    }

    pub fn flip_vertical(&mut self) {
        if self.quarter % 2 == 1 { self.flip_h = !self.flip_h } else { self.flip_v = !self.flip_v }
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// The size of a `w × h` image once turned.
    pub fn size(&self, w: f32, h: f32) -> (f32, f32) {
        if self.quarter % 2 == 1 { (h, w) } else { (w, h) }
    }

    /// A point of the `w × h` image to where it shows.
    pub fn forward(&self, p: Pt, w: f32, h: f32) -> Pt {
        let mut q = Pt::new(
            if self.flip_h { w - p.x } else { p.x },
            if self.flip_v { h - p.y } else { p.y },
        );
        let (mut cw, mut ch) = (w, h);
        for _ in 0..self.quarter {
            q = Pt::new(ch - q.y, q.x);
            (cw, ch) = (ch, cw);
        }
        let _ = cw;
        q
    }

    /// Where a shown point is on the `w × h` image.
    pub fn inverse(&self, p: Pt, w: f32, h: f32) -> Pt {
        let (mut cw, mut ch) = self.size(w, h);
        let mut q = p;
        for _ in 0..self.quarter {
            // Undo one clockwise turn of an image now `cw × ch`.
            q = Pt::new(q.y, cw - q.x);
            (cw, ch) = (ch, cw);
        }
        let _ = ch;
        Pt::new(if self.flip_h { w - q.x } else { q.x }, if self.flip_v { h - q.y } else { q.y })
    }
}

/// Colour filters; they change what is shown and exported, never the source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub invert: bool,
    pub gray: bool,
}

/// The frame around the image: rounded corners, a border, a shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub radius: f32,
    pub border: f32,
    pub border_color: [u8; 4],
    pub shadow: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { radius: 0.0, border: 0.0, border_color: [0x00, 0x7a, 0xff, 0xff], shadow: true }
    }
}

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 10.0;
pub const ZOOM_STEP: f32 = 1.1;
pub const MIN_OPACITY: f32 = 0.1;
pub const OPACITY_STEP: f32 = 0.1;
/// A minimised pin's side, in points.
pub const THUMBNAIL: f32 = 48.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    /// The source image's size, in pixels.
    pub source: Size,
    /// Pixels per point of the display the pin came from: a 2× capture
    /// pins at the size it had on screen.
    pub scale: f32,
    /// The kept part of the source; `None` is all of it.
    pub crop: Option<Rect>,
    pub orientation: Orientation,
    pub zoom: f32,
    pub opacity: f32,
    pub thumbnail: bool,
    /// Clicks go through to the windows below.
    pub passthrough: bool,
    pub filter: Filter,
    pub look: Look,
}

impl Pin {
    pub fn new(source: Size, scale: f32) -> Self {
        Self {
            source,
            scale: if scale > 0.0 { scale } else { 1.0 },
            crop: None,
            orientation: Orientation::default(),
            zoom: 1.0,
            opacity: 1.0,
            thumbnail: false,
            passthrough: false,
            filter: Filter::default(),
            look: Look::default(),
        }
    }

    /// The part of the source shown, in source pixels.
    pub fn content(&self) -> Rect {
        self.crop.unwrap_or(Rect::of_size(self.source))
    }

    /// The window's content size in points.
    pub fn size(&self) -> (f32, f32) {
        if self.thumbnail {
            return (THUMBNAIL, THUMBNAIL);
        }
        let c = self.content();
        let (w, h) = self.orientation.size(c.width as f32, c.height as f32);
        (w / self.scale * self.zoom, h / self.scale * self.zoom)
    }

    /// Zoom by `steps` wheel notches about `cursor` (points, from the
    /// window's top left). Returns how far the window's origin moves so the
    /// point under the cursor stays put.
    pub fn zoom_about(&mut self, steps: i32, cursor: (f32, f32)) -> (f32, f32) {
        let before = self.zoom;
        self.zoom = (self.zoom * ZOOM_STEP.powi(steps)).clamp(MIN_ZOOM, MAX_ZOOM);
        let ratio = self.zoom / before;
        (cursor.0 * (1.0 - ratio), cursor.1 * (1.0 - ratio))
    }

    /// Back to the size it was captured at, about `cursor`.
    pub fn reset_zoom(&mut self, cursor: (f32, f32)) -> (f32, f32) {
        let ratio = 1.0 / self.zoom;
        self.zoom = 1.0;
        (cursor.0 * (1.0 - ratio), cursor.1 * (1.0 - ratio))
    }

    pub fn change_opacity(&mut self, steps: i32) {
        let v = self.opacity + steps as f32 * OPACITY_STEP;
        self.opacity = (v * 10.0).round() / 10.0;
        self.opacity = self.opacity.clamp(MIN_OPACITY, 1.0);
    }

    /// A window point (points from its top left) on the source image.
    pub fn to_source(&self, p: (f32, f32)) -> Pt {
        let c = self.content();
        let shown = Pt::new(p.0 / self.zoom * self.scale, p.1 / self.zoom * self.scale);
        let q = self.orientation.inverse(shown, c.width as f32, c.height as f32);
        Pt::new(q.x + c.x as f32, q.y + c.y as f32)
    }

    /// A source point in the window, in points.
    pub fn from_source(&self, p: Pt) -> (f32, f32) {
        let c = self.content();
        let local = Pt::new(p.x - c.x as f32, p.y - c.y as f32);
        let q = self.orientation.forward(local, c.width as f32, c.height as f32);
        (q.x / self.scale * self.zoom, q.y / self.scale * self.zoom)
    }

    /// Keep `r` (source pixels) of what is shown. Returns the new content.
    pub fn crop_to(&mut self, r: Rect) -> Rect {
        let r = r.clamped(self.source);
        if !r.is_empty() {
            self.crop = (r != Rect::of_size(self.source)).then_some(r);
        }
        self.content()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Pt, b: Pt) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    #[test]
    fn four_turns_are_no_turn() {
        let mut o = Orientation::default();
        for _ in 0..4 {
            o.rotate_right();
        }
        assert!(o.is_identity());
        o.rotate_left();
        o.rotate_right();
        assert!(o.is_identity());
    }

    #[test]
    fn a_right_turn_moves_the_top_left_to_the_top_right() {
        let mut o = Orientation::default();
        o.rotate_right();
        assert_eq!(o.size(200.0, 100.0), (100.0, 200.0));
        assert!(close(o.forward(Pt::new(0.0, 0.0), 200.0, 100.0), Pt::new(100.0, 0.0)));
        assert!(close(o.forward(Pt::new(200.0, 0.0), 200.0, 100.0), Pt::new(100.0, 200.0)));
    }

    #[test]
    fn every_orientation_inverts() {
        let p = Pt::new(37.0, 11.0);
        for quarter in 0..4 {
            for flip_h in [false, true] {
                for flip_v in [false, true] {
                    let o = Orientation { quarter, flip_h, flip_v };
                    let q = o.forward(p, 200.0, 100.0);
                    assert!(close(o.inverse(q, 200.0, 100.0), p), "{o:?}");
                }
            }
        }
    }

    #[test]
    fn flips_follow_what_is_seen_after_a_turn() {
        let mut o = Orientation::default();
        o.rotate_right();
        let before = o.forward(Pt::new(0.0, 0.0), 200.0, 100.0);
        o.flip_horizontal();
        let after = o.forward(Pt::new(0.0, 0.0), 200.0, 100.0);
        // Same row, mirrored column of the 100 × 200 shown image.
        assert!(close(after, Pt::new(100.0 - before.x, before.y)));
    }

    #[test]
    fn a_retina_capture_pins_at_its_on_screen_size() {
        let pin = Pin::new(Size::new(800, 400), 2.0);
        assert_eq!(pin.size(), (400.0, 200.0));
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let mut pin = Pin::new(Size::new(800, 400), 2.0);
        let cursor = (100.0, 50.0);
        let under = pin.to_source(cursor);
        let (dx, dy) = pin.zoom_about(3, cursor);
        // The same screen point is now at cursor - origin shift in the window.
        let again = pin.to_source((cursor.0 - dx, cursor.1 - dy));
        assert!(close(under, again));
        assert!(pin.zoom > 1.3);
        pin.zoom_about(-1000, cursor);
        assert_eq!(pin.zoom, MIN_ZOOM);
    }

    #[test]
    fn opacity_moves_in_tenths_and_never_vanishes() {
        let mut pin = Pin::new(Size::new(10, 10), 1.0);
        pin.change_opacity(-3);
        assert_eq!(pin.opacity, 0.7);
        pin.change_opacity(-100);
        assert_eq!(pin.opacity, MIN_OPACITY);
        pin.change_opacity(100);
        assert_eq!(pin.opacity, 1.0);
    }

    #[test]
    fn window_points_map_to_source_through_crop_turn_and_zoom() {
        let mut pin = Pin::new(Size::new(1000, 600), 2.0);
        pin.crop_to(Rect::new(100, 50, 400, 200));
        pin.orientation.rotate_right();
        pin.zoom = 2.0;
        assert_eq!(pin.size(), (200.0, 400.0));
        for src in [Pt::new(100.0, 50.0), Pt::new(300.0, 120.0), Pt::new(499.0, 249.0)] {
            let w = pin.from_source(src);
            assert!(close(pin.to_source(w), src));
        }
    }

    #[test]
    fn cropping_to_everything_is_no_crop() {
        let mut pin = Pin::new(Size::new(100, 100), 1.0);
        pin.crop_to(Rect::new(-10, -10, 500, 500));
        assert_eq!(pin.crop, None);
        pin.crop_to(Rect::new(10, 10, 20, 20));
        assert_eq!(pin.content(), Rect::new(10, 10, 20, 20));
    }

    #[test]
    fn a_thumbnail_is_small_whatever_the_image() {
        let mut pin = Pin::new(Size::new(4000, 3000), 1.0);
        pin.thumbnail = true;
        assert_eq!(pin.size(), (THUMBNAIL, THUMBNAIL));
    }
}
