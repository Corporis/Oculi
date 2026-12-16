//! The capture selection: what a press, a drag, a key and a typed number do.
//!
//! Behaviour follows eSearch's capture window (docs/use/clip.md):
//! - A capture opens with the whole screen selected and window detection on:
//!   hovering a window outlines it, a click selects it.
//! - Dragging where there is no handle draws a new selection; dragging an edge
//!   or corner resizes it, dragging inside moves it.
//! - `S` goes back to the whole screen with window detection; ⌘A selects the
//!   whole screen.
//! - Arrow keys move the edge under the pointer, or the selection when the
//!   pointer is inside it; ⌃ multiplies the step by 5 and ⇧ by 10.
//! - The size bar's numbers set the corners or the size directly.

use crate::geom::{Point, Rect, Size};

/// How far a drag goes before a press stops being a click, in pixels.
const CLICK_SLOP: i32 = 3;

/// Which part of the selection the pointer holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Handle {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
    /// Inside: the whole selection moves.
    Move,
}

impl Handle {
    /// The eight that resize, in the order the overlay draws them.
    pub const RESIZE: [Handle; 8] = [
        Handle::NorthWest,
        Handle::North,
        Handle::NorthEast,
        Handle::West,
        Handle::East,
        Handle::SouthWest,
        Handle::South,
        Handle::SouthEast,
    ];

    /// Where the handle sits on `r`.
    pub fn anchor(self, r: Rect) -> Point {
        let (cx, cy) = (r.x + r.width / 2, r.y + r.height / 2);
        match self {
            Handle::NorthWest => Point::new(r.x, r.y),
            Handle::North => Point::new(cx, r.y),
            Handle::NorthEast => Point::new(r.right(), r.y),
            Handle::West => Point::new(r.x, cy),
            Handle::East => Point::new(r.right(), cy),
            Handle::SouthWest => Point::new(r.x, r.bottom()),
            Handle::South => Point::new(cx, r.bottom()),
            Handle::SouthEast => Point::new(r.right(), r.bottom()),
            Handle::Move => Point::new(cx, cy),
        }
    }

    fn moves_left(self) -> bool {
        matches!(self, Handle::West | Handle::NorthWest | Handle::SouthWest)
    }
    fn moves_right(self) -> bool {
        matches!(self, Handle::East | Handle::NorthEast | Handle::SouthEast)
    }
    fn moves_top(self) -> bool {
        matches!(self, Handle::North | Handle::NorthWest | Handle::NorthEast)
    }
    fn moves_bottom(self) -> bool {
        matches!(self, Handle::South | Handle::SouthWest | Handle::SouthEast)
    }
}

/// An arrow key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// One of the size bar's six numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Left,
    Top,
    Right,
    Bottom,
    Width,
    Height,
}

impl Field {
    pub const ALL: [Field; 6] =
        [Field::Left, Field::Top, Field::Right, Field::Bottom, Field::Width, Field::Height];

    /// The value `r` shows in this field.
    pub fn value(self, r: Rect) -> i32 {
        match self {
            Field::Left => r.x,
            Field::Top => r.y,
            Field::Right => r.right(),
            Field::Bottom => r.bottom(),
            Field::Width => r.width,
            Field::Height => r.height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Idle,
    /// Pressed, not yet dragged far enough to be anything but a click.
    Pressed {
        origin: Point,
    },
    Drawing {
        anchor: Point,
    },
    Adjusting {
        handle: Handle,
        start: Rect,
        origin: Point,
    },
}

/// What a released press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// A click with window detection on, over a window: it is now selected.
    SelectedWindow,
    /// A click that changed nothing.
    Click,
    /// A drag drew, moved or resized the selection.
    Changed,
}

/// The selection on one display's frozen image.
#[derive(Clone, Debug)]
pub struct Selection {
    bounds: Size,
    rect: Rect,
    /// Window detection: on while the whole screen is the selection and
    /// nothing has been drawn yet.
    detecting: bool,
    gesture: Gesture,
    /// A locked width : height, kept while drawing and resizing.
    ratio: Option<(u32, u32)>,
}

impl Selection {
    /// The whole image selected, window detection on.
    pub fn new(bounds: Size) -> Self {
        Self {
            bounds,
            rect: Rect::of_size(bounds),
            detecting: true,
            gesture: Gesture::Idle,
            ratio: None,
        }
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn ratio(&self) -> Option<(u32, u32)> {
        self.ratio
    }

    /// Lock width : height, or unlock with `None`. A locked ratio reshapes
    /// the current selection at once, keeping its top left and width.
    pub fn set_ratio(&mut self, ratio: Option<(u32, u32)>) {
        self.ratio = ratio.filter(|(w, h)| *w > 0 && *h > 0);
        if let Some((rw, rh)) = self.ratio
            && !self.detecting
        {
            let r = self.rect;
            let h = (r.width as i64 * rh as i64 / rw as i64) as i32;
            self.rect = Rect::new(r.x, r.y, r.width, h).clamped(self.bounds);
        }
    }

    /// The corner `p` pulled from the fixed `anchor`, kept to the ratio:
    /// the width leads and the height follows, on the side `p` is on.
    fn ratio_corner(&self, anchor: Point, p: Point) -> Point {
        let Some((rw, rh)) = self.ratio else { return p };
        let w = (p.x - anchor.x).abs();
        let h = (w as i64 * rh as i64 / rw as i64) as i32;
        let dir = if p.y < anchor.y { -1 } else { 1 };
        Point::new(p.x, anchor.y + dir * h)
    }

    fn with_ratio(&self, handle: Handle, start: Rect, r: Rect) -> Rect {
        let Some((rw, rh)) = self.ratio else { return r };
        let corner = |anchor: Point, moved: Point| {
            Rect::from_corners(anchor, self.ratio_corner(anchor, moved))
        };
        let fitted = match handle {
            Handle::Move => return r,
            Handle::SouthEast => {
                corner(Point::new(start.x, start.y), Point::new(r.right(), r.bottom()))
            }
            Handle::NorthWest => {
                corner(Point::new(start.right(), start.bottom()), Point::new(r.x, r.y))
            }
            Handle::NorthEast => {
                corner(Point::new(start.x, start.bottom()), Point::new(r.right(), r.y))
            }
            Handle::SouthWest => {
                corner(Point::new(start.right(), start.y), Point::new(r.x, r.bottom()))
            }
            Handle::East | Handle::West => {
                Rect::new(r.x, r.y, r.width, (r.width as i64 * rh as i64 / rw as i64) as i32)
            }
            Handle::North | Handle::South => {
                Rect::new(r.x, r.y, (r.height as i64 * rw as i64 / rh as i64) as i32, r.height)
            }
        };
        fitted.clamped(self.bounds)
    }

    pub fn bounds(&self) -> Size {
        self.bounds
    }

    /// Whether hovering a window outlines it and a click selects it.
    pub fn is_detecting(&self) -> bool {
        self.detecting
    }

    /// Whether the whole image is the selection, so nothing is dimmed.
    pub fn is_whole(&self) -> bool {
        self.rect == Rect::of_size(self.bounds)
    }

    /// Whether a press is being dragged.
    pub fn is_dragging(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle | Gesture::Pressed { .. })
    }

    /// The handle under `p`, if a press there would resize or move. Within
    /// `tolerance` pixels of an edge counts as on it. While detecting there
    /// are no handles: a press anywhere draws.
    pub fn handle_at(&self, p: Point, tolerance: i32) -> Option<Handle> {
        if self.detecting {
            return None;
        }
        let r = self.rect;
        let near = |a: i32, b: i32| (a - b).abs() <= tolerance;
        let within_x = p.x >= r.x - tolerance && p.x <= r.right() + tolerance;
        let within_y = p.y >= r.y - tolerance && p.y <= r.bottom() + tolerance;
        if !(within_x && within_y) {
            return None;
        }
        let (l, rt, t, b) =
            (near(p.x, r.x), near(p.x, r.right()), near(p.y, r.y), near(p.y, r.bottom()));
        Some(match (l, rt, t, b) {
            (true, _, true, _) => Handle::NorthWest,
            (_, true, true, _) => Handle::NorthEast,
            (true, _, _, true) => Handle::SouthWest,
            (_, true, _, true) => Handle::SouthEast,
            (true, _, _, _) => Handle::West,
            (_, true, _, _) => Handle::East,
            (_, _, true, _) => Handle::North,
            (_, _, _, true) => Handle::South,
            _ if r.contains(p) => Handle::Move,
            _ => return None,
        })
    }

    pub fn pointer_down(&mut self, p: Point, tolerance: i32) {
        let p = self.clamp_point(p);
        self.gesture = match self.handle_at(p, tolerance) {
            Some(handle) => Gesture::Adjusting { handle, start: self.rect, origin: p },
            None => Gesture::Pressed { origin: p },
        };
    }

    pub fn pointer_move(&mut self, p: Point) {
        let p = self.clamp_point(p);
        match self.gesture {
            Gesture::Idle => {}
            Gesture::Pressed { origin } => {
                if (p.x - origin.x).abs() > CLICK_SLOP || (p.y - origin.y).abs() > CLICK_SLOP {
                    self.gesture = Gesture::Drawing { anchor: origin };
                    self.detecting = false;
                    self.rect = Rect::from_corners(origin, self.ratio_corner(origin, p))
                        .clamped(self.bounds);
                }
            }
            Gesture::Drawing { anchor } => {
                self.rect =
                    Rect::from_corners(anchor, self.ratio_corner(anchor, p)).clamped(self.bounds)
            }
            Gesture::Adjusting { handle, start, origin } => {
                let r = adjusted(start, handle, p.x - origin.x, p.y - origin.y, self.bounds);
                self.rect = self.with_ratio(handle, start, r);
            }
        }
    }

    /// End the press. `window` is the window under the pointer, in image
    /// pixels, if the platform found one.
    pub fn pointer_up(&mut self, p: Point, window: Option<Rect>) -> Release {
        self.pointer_move(p);
        let gesture = std::mem::replace(&mut self.gesture, Gesture::Idle);
        match gesture {
            Gesture::Pressed { .. } => match window.filter(|_| self.detecting) {
                Some(w) => {
                    let w = w.clamped(self.bounds);
                    if w.is_empty() {
                        return Release::Click;
                    }
                    self.rect = w;
                    self.detecting = false;
                    Release::SelectedWindow
                }
                None => Release::Click,
            },
            Gesture::Drawing { .. } | Gesture::Adjusting { .. } => Release::Changed,
            Gesture::Idle => Release::Click,
        }
    }

    /// An arrow key. `held` is the handle under the pointer; with none, or
    /// with the pointer inside, the whole selection moves.
    pub fn nudge(&mut self, direction: Direction, step: i32, held: Option<Handle>) {
        let (dx, dy) = match direction {
            Direction::Up => (0, -step),
            Direction::Down => (0, step),
            Direction::Left => (-step, 0),
            Direction::Right => (step, 0),
        };
        self.detecting = false;
        self.rect = match held {
            Some(handle) if handle != Handle::Move => {
                adjusted(self.rect, handle, dx, dy, self.bounds)
            }
            _ => self.rect.offset(dx, dy).kept_inside(self.bounds),
        };
    }

    /// ⌘A: the whole image, window detection off.
    pub fn select_all(&mut self) {
        self.rect = Rect::of_size(self.bounds);
        self.detecting = false;
        self.gesture = Gesture::Idle;
    }

    /// `S`: back to the whole image with window detection, as when opened.
    pub fn reset(&mut self) {
        *self = Self::new(self.bounds);
    }

    /// A number typed into the size bar. The corner fields move the
    /// selection's corner; width and height resize from the top left.
    pub fn set_field(&mut self, field: Field, value: i32) {
        let r = self.rect;
        let next = match field {
            Field::Left => Rect::new(value, r.y, r.width, r.height),
            Field::Top => Rect::new(r.x, value, r.width, r.height),
            Field::Right => Rect::from_corners(Point::new(r.x, r.y), Point::new(value, r.bottom())),
            Field::Bottom => Rect::from_corners(Point::new(r.x, r.y), Point::new(r.right(), value)),
            Field::Width => Rect::new(r.x, r.y, value.max(0), r.height),
            Field::Height => Rect::new(r.x, r.y, r.width, value.max(0)),
        };
        self.detecting = false;
        self.rect = match field {
            // Moving a corner keeps the size and moves the selection inside.
            Field::Left | Field::Top => next.kept_inside(self.bounds),
            _ => next.clamped(self.bounds),
        };
    }

    fn clamp_point(&self, p: Point) -> Point {
        Point::new(p.x.clamp(0, self.bounds.width), p.y.clamp(0, self.bounds.height))
    }
}

/// `start` with the edges `handle` holds moved by `(dx, dy)`. Dragging an
/// edge past its opposite flips the selection rather than inverting it.
fn adjusted(start: Rect, handle: Handle, dx: i32, dy: i32, bounds: Size) -> Rect {
    if handle == Handle::Move {
        return start.offset(dx, dy).kept_inside(bounds);
    }
    let mut x0 = start.x;
    let mut y0 = start.y;
    let mut x1 = start.right();
    let mut y1 = start.bottom();
    if handle.moves_left() {
        x0 += dx;
    }
    if handle.moves_right() {
        x1 += dx;
    }
    if handle.moves_top() {
        y0 += dy;
    }
    if handle.moves_bottom() {
        y1 += dy;
    }
    Rect::from_corners(Point::new(x0, y0), Point::new(x1, y1)).clamped(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size::new(2880, 1800);

    fn drawn(a: (i32, i32), b: (i32, i32)) -> Selection {
        let mut s = Selection::new(SCREEN);
        s.pointer_down(Point::new(a.0, a.1), 8);
        s.pointer_move(Point::new(b.0, b.1));
        assert_eq!(s.pointer_up(Point::new(b.0, b.1), None), Release::Changed);
        s
    }

    #[test]
    fn opens_with_the_whole_screen_and_window_detection() {
        let s = Selection::new(SCREEN);
        assert_eq!(s.rect(), Rect::new(0, 0, 2880, 1800));
        assert!(s.is_whole());
        assert!(s.is_detecting());
        assert_eq!(s.handle_at(Point::new(0, 0), 8), None, "no handles while detecting");
    }

    #[test]
    fn a_drag_draws_a_selection_in_any_direction() {
        let s = drawn((500, 400), (100, 100));
        assert_eq!(s.rect(), Rect::new(100, 100, 400, 300));
        assert!(!s.is_detecting());
    }

    #[test]
    fn a_tiny_wobble_is_still_a_click() {
        let mut s = Selection::new(SCREEN);
        s.pointer_down(Point::new(10, 10), 8);
        s.pointer_move(Point::new(12, 11));
        assert_eq!(s.pointer_up(Point::new(12, 11), None), Release::Click);
        assert!(s.is_whole());
        assert!(s.is_detecting());
    }

    #[test]
    fn a_click_on_a_window_selects_it() {
        let mut s = Selection::new(SCREEN);
        let window = Rect::new(200, 150, 1200, 800);
        s.pointer_down(Point::new(600, 400), 8);
        assert_eq!(s.pointer_up(Point::new(600, 400), Some(window)), Release::SelectedWindow);
        assert_eq!(s.rect(), window);
        assert!(!s.is_detecting());
    }

    #[test]
    fn a_window_partly_off_screen_is_cut_to_the_screen() {
        let mut s = Selection::new(SCREEN);
        s.pointer_down(Point::new(10, 10), 8);
        s.pointer_up(Point::new(10, 10), Some(Rect::new(-100, -20, 400, 300)));
        assert_eq!(s.rect(), Rect::new(0, 0, 300, 280));
    }

    #[test]
    fn a_click_after_drawing_does_not_snap_to_windows() {
        let mut s = drawn((100, 100), (500, 400));
        s.pointer_down(Point::new(1000, 1000), 8);
        let r = s.pointer_up(Point::new(1000, 1000), Some(Rect::new(900, 900, 300, 300)));
        assert_eq!(r, Release::Click);
        assert_eq!(s.rect(), Rect::new(100, 100, 400, 300));
    }

    #[test]
    fn handles_are_found_within_tolerance() {
        let s = drawn((100, 100), (500, 400));
        assert_eq!(s.handle_at(Point::new(103, 97), 8), Some(Handle::NorthWest));
        assert_eq!(s.handle_at(Point::new(300, 405), 8), Some(Handle::South));
        assert_eq!(s.handle_at(Point::new(495, 250), 8), Some(Handle::East));
        assert_eq!(s.handle_at(Point::new(300, 250), 8), Some(Handle::Move));
        assert_eq!(s.handle_at(Point::new(700, 700), 8), None);
    }

    #[test]
    fn dragging_a_corner_resizes_and_past_the_opposite_flips() {
        let mut s = drawn((100, 100), (500, 400));
        s.pointer_down(Point::new(500, 400), 8);
        s.pointer_move(Point::new(600, 450));
        assert_eq!(s.rect(), Rect::new(100, 100, 500, 350));
        s.pointer_move(Point::new(50, 60));
        assert_eq!(s.rect(), Rect::new(50, 60, 50, 40), "flipped, not negative");
        s.pointer_up(Point::new(50, 60), None);
    }

    #[test]
    fn dragging_inside_moves_and_stays_on_screen() {
        let mut s = drawn((100, 100), (500, 400));
        s.pointer_down(Point::new(300, 250), 8);
        s.pointer_move(Point::new(-1000, 250));
        assert_eq!(s.rect(), Rect::new(0, 100, 400, 300));
    }

    #[test]
    fn a_drag_outside_the_selection_draws_a_new_one() {
        let mut s = drawn((100, 100), (500, 400));
        s.pointer_down(Point::new(1000, 1000), 8);
        s.pointer_move(Point::new(1200, 1100));
        s.pointer_up(Point::new(1200, 1100), None);
        assert_eq!(s.rect(), Rect::new(1000, 1000, 200, 100));
    }

    #[test]
    fn arrows_move_the_held_edge_or_the_whole_selection() {
        let mut s = drawn((100, 100), (500, 400));
        s.nudge(Direction::Right, 10, Some(Handle::East));
        assert_eq!(s.rect(), Rect::new(100, 100, 410, 300));
        s.nudge(Direction::Up, 1, None);
        assert_eq!(s.rect(), Rect::new(100, 99, 410, 300));
        s.nudge(Direction::Left, 50, Some(Handle::Move));
        assert_eq!(s.rect(), Rect::new(50, 99, 410, 300));
    }

    #[test]
    fn a_locked_ratio_holds_while_drawing_and_resizing() {
        let mut s = Selection::new(SCREEN);
        s.set_ratio(Some((16, 9)));
        s.pointer_down(Point::new(100, 100), 8);
        s.pointer_move(Point::new(260, 400));
        s.pointer_up(Point::new(260, 400), None);
        assert_eq!(s.rect(), Rect::new(100, 100, 160, 90));
        s.pointer_down(Point::new(260, 190), 8);
        s.pointer_move(Point::new(420, 190));
        s.pointer_up(Point::new(420, 190), None);
        assert_eq!(s.rect(), Rect::new(100, 100, 320, 180));
        s.pointer_down(Point::new(100, 150), 8);
        s.pointer_move(Point::new(260, 150));
        assert_eq!(s.rect().width * 9, s.rect().height * 16, "west edge keeps the ratio");
    }

    #[test]
    fn locking_a_ratio_reshapes_the_selection() {
        let mut s = drawn((0, 0), (400, 100));
        s.set_ratio(Some((1, 1)));
        assert_eq!(s.rect(), Rect::new(0, 0, 400, 400));
        s.set_ratio(None);
        assert_eq!(s.ratio(), None);
    }

    #[test]
    fn select_all_and_reset_differ_in_window_detection() {
        let mut s = drawn((100, 100), (500, 400));
        s.select_all();
        assert!(s.is_whole());
        assert!(!s.is_detecting());
        s.reset();
        assert!(s.is_whole());
        assert!(s.is_detecting());
    }

    #[test]
    fn size_bar_fields_set_corners_and_size() {
        let mut s = drawn((100, 100), (500, 400));
        s.set_field(Field::Width, 800 / 2);
        assert_eq!(s.rect(), Rect::new(100, 100, 400, 300));
        s.set_field(Field::Right, 1000);
        assert_eq!(s.rect(), Rect::new(100, 100, 900, 300));
        s.set_field(Field::Left, 2800);
        assert_eq!(s.rect(), Rect::new(1980, 100, 900, 300), "moved, kept inside, same size");
        s.set_field(Field::Height, 99_999);
        assert_eq!(s.rect().bottom(), 1800, "cut at the screen edge");
        for f in Field::ALL {
            assert!(f.value(s.rect()) >= 0);
        }
    }
}
