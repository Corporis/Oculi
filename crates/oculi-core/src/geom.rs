//! Integer pixel geometry.

/// A pixel position on the frozen image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// The image's size in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}

/// A rectangle with its origin at the top left. Width and height are never
/// negative once [`Rect::from_corners`] or [`Rect::clamped`] made it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    pub const fn of_size(size: Size) -> Self {
        Self::new(0, 0, size.width, size.height)
    }

    /// The rectangle between two corners, whichever order they come in.
    pub fn from_corners(a: Point, b: Point) -> Self {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub const fn right(&self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub const fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    /// The same rectangle moved by `(dx, dy)`.
    pub const fn offset(&self, dx: i32, dy: i32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    /// The part of `self` inside `bounds`. A rectangle wholly outside is
    /// empty, at the nearest edge.
    pub fn clamped(&self, bounds: Size) -> Self {
        let x0 = self.x.clamp(0, bounds.width);
        let y0 = self.y.clamp(0, bounds.height);
        let x1 = self.right().clamp(0, bounds.width);
        let y1 = self.bottom().clamp(0, bounds.height);
        Self::from_corners(Point::new(x0, y0), Point::new(x1, y1))
    }

    /// Moved, not resized, so it lies inside `bounds` (as far as it fits).
    pub fn kept_inside(&self, bounds: Size) -> Self {
        let width = self.width.min(bounds.width);
        let height = self.height.min(bounds.height);
        let x = self.x.clamp(0, bounds.width - width);
        let y = self.y.clamp(0, bounds.height - height);
        Self::new(x, y, width, height)
    }

    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_in_any_order_make_the_same_rect() {
        let a = Point::new(10, 40);
        let b = Point::new(30, 20);
        assert_eq!(Rect::from_corners(a, b), Rect::new(10, 20, 20, 20));
        assert_eq!(Rect::from_corners(b, a), Rect::new(10, 20, 20, 20));
    }

    #[test]
    fn clamping_cuts_off_what_is_outside() {
        let r = Rect::new(-10, 5, 50, 100).clamped(Size::new(30, 60));
        assert_eq!(r, Rect::new(0, 5, 30, 55));
    }

    #[test]
    fn keeping_inside_moves_without_resizing() {
        let r = Rect::new(90, -5, 20, 10).kept_inside(Size::new(100, 100));
        assert_eq!(r, Rect::new(80, 0, 20, 10));
    }

    #[test]
    fn contains_is_half_open() {
        let r = Rect::new(0, 0, 10, 10);
        assert!(r.contains(Point::new(0, 0)));
        assert!(r.contains(Point::new(9, 9)));
        assert!(!r.contains(Point::new(10, 5)));
    }
}
