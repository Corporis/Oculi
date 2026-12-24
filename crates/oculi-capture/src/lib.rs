//! Freeze every display at the moment a capture starts.
//!
//! eSearch takes the screen once and lets the user select on that still
//! image; nothing on screen moves under the selection. Each [`Frame`] is one
//! display: its pixels, where it sits among the displays, and the windows
//! on it, front to back, in its own pixels so the selection can snap to them.

use image::RgbaImage;
use oculi_core::{Point, Rect, Size};

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("no display to capture")]
    NoDisplay,
    #[error("the system refused the capture: {0}")]
    System(#[from] xcap::XCapError),
}

/// A window under the selection, for window detection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowArea {
    /// In the frame's pixels. May reach past the frame's edges.
    pub rect: Rect,
    /// In points among all displays, as the app itself places it.
    pub place: Rect,
    pub app: String,
    pub title: String,
}

/// One display, frozen.
pub struct Frame {
    pub display_id: u32,
    /// Top-left corner among all displays, in points (macOS global space).
    pub origin: (i32, i32),
    /// Size in points.
    pub points: (u32, u32),
    /// Pixels per point.
    pub scale: f32,
    pub image: RgbaImage,
    /// Front to back.
    pub windows: Vec<WindowArea>,
}

impl Frame {
    pub fn size(&self) -> Size {
        Size::new(self.image.width() as i32, self.image.height() as i32)
    }

    /// The frontmost window under `p`.
    pub fn window_at(&self, p: Point) -> Option<&WindowArea> {
        self.windows.iter().find(|w| w.rect.contains(p))
    }

    /// The pixel at `p`, if it is inside the image.
    pub fn pixel(&self, p: Point) -> Option<[u8; 4]> {
        (p.x >= 0
            && p.y >= 0
            && (p.x as u32) < self.image.width()
            && (p.y as u32) < self.image.height())
        .then(|| self.image.get_pixel(p.x as u32, p.y as u32).0)
    }

    /// The selected part of the image.
    pub fn crop(&self, r: Rect) -> RgbaImage {
        let r = r.clamped(self.size());
        image::imageops::crop_imm(
            &self.image,
            r.x as u32,
            r.y as u32,
            r.width as u32,
            r.height as u32,
        )
        .to_image()
    }
}

/// Windows that are never a useful target: our own overlays, the menu bar
/// and Dock, anything minimised or too small to aim at.
const SKIP_APPS: &[&str] = &["Window Server", "Dock", "Control Center", "Notification Center"];
const MIN_SIDE: u32 = 24;

/// Freeze every display. Windows are listed once and given to every display
/// they touch.
pub fn freeze_all() -> Result<Vec<Frame>, CaptureError> {
    let monitors = xcap::Monitor::all()?;
    if monitors.is_empty() {
        return Err(CaptureError::NoDisplay);
    }
    let windows = list_windows();
    let mut frames = Vec::with_capacity(monitors.len());
    for m in monitors {
        let image = m.capture_image()?;
        let origin = (m.x()?, m.y()?);
        let points = (m.width()?, m.height()?);
        let scale = if points.0 == 0 { 1.0 } else { image.width() as f32 / points.0 as f32 };
        let windows = windows
            .iter()
            .filter_map(|(r, app, title)| {
                let rect = to_frame_pixels(*r, origin, scale);
                Rect::of_size(Size::new(image.width() as i32, image.height() as i32))
                    .intersection(&rect)
                    .map(|_| WindowArea { rect, place: *r, app: app.clone(), title: title.clone() })
            })
            .collect();
        frames.push(Frame { display_id: m.id()?, origin, points, scale, image, windows });
    }
    Ok(frames)
}

/// Global points to a frame's pixels.
pub fn to_frame_pixels(r: Rect, origin: (i32, i32), scale: f32) -> Rect {
    let s = |v: i32| (v as f32 * scale).round() as i32;
    Rect::new(s(r.x - origin.0), s(r.y - origin.1), s(r.width), s(r.height))
}

/// On-screen windows in global points, front to back.
fn list_windows() -> Vec<(Rect, String, String)> {
    let own = std::process::id();
    let Ok(all) = xcap::Window::all() else {
        tracing::warn!("cannot list windows; window detection is off for this capture");
        return Vec::new();
    };
    let mut found: Vec<(i32, Rect, String, String)> = all
        .into_iter()
        .filter_map(|w| {
            if w.is_minimized().unwrap_or(true) || w.pid().ok()? == own {
                return None;
            }
            let app = w.app_name().unwrap_or_default();
            if SKIP_APPS.contains(&app.as_str()) {
                return None;
            }
            let (width, height) = (w.width().ok()?, w.height().ok()?);
            if width < MIN_SIDE || height < MIN_SIDE {
                return None;
            }
            let rect = Rect::new(w.x().ok()?, w.y().ok()?, width as i32, height as i32);
            Some((w.z().unwrap_or(i32::MIN), rect, app, w.title().unwrap_or_default()))
        })
        .collect();
    // Higher z is nearer the front.
    found.sort_by_key(|w| std::cmp::Reverse(w.0));
    found.into_iter().map(|(_, r, a, t)| (r, a, t)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_points_become_frame_pixels() {
        // A second display to the right of a 1512-point one, at 2×.
        let r = to_frame_pixels(Rect::new(1612, 50, 300, 200), (1512, 0), 2.0);
        assert_eq!(r, Rect::new(200, 100, 600, 400));
    }

    #[test]
    fn mixed_dpi_uses_each_frames_own_scale() {
        let r = to_frame_pixels(Rect::new(-1920, 0, 1920, 1080), (-1920, 0), 1.0);
        assert_eq!(r, Rect::new(0, 0, 1920, 1080));
    }

    #[test]
    fn frontmost_window_wins() {
        let frame = Frame {
            display_id: 1,
            origin: (0, 0),
            points: (100, 100),
            scale: 1.0,
            image: RgbaImage::new(100, 100),
            windows: vec![
                WindowArea {
                    rect: Rect::new(10, 10, 30, 30),
                    place: Rect::new(10, 10, 30, 30),
                    app: "front".into(),
                    title: String::new(),
                },
                WindowArea {
                    rect: Rect::new(0, 0, 100, 100),
                    place: Rect::new(0, 0, 100, 100),
                    app: "back".into(),
                    title: String::new(),
                },
            ],
        };
        assert_eq!(frame.window_at(Point::new(20, 20)).map(|w| w.app.as_str()), Some("front"));
        assert_eq!(frame.window_at(Point::new(80, 80)).map(|w| w.app.as_str()), Some("back"));
        assert_eq!(frame.crop(Rect::new(90, 90, 50, 50)).dimensions(), (10, 10));
    }
}
