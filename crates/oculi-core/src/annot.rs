//! Annotations: shapes drawn over an image, kept as objects.
//!
//! A [`Document`] holds every shape a capture or a pin has, in image pixels
//! of the source image. Shapes are never flattened into the image while it
//! is open, so leaving markup and coming back later still finds each arrow
//! and number editable. Copy and save flatten a copy (`oculi-render`).

/// A position in image pixels; fractional while the pointer is between pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn dist(self, o: Pt) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2)).sqrt()
    }
}

/// An axis-aligned box, normalised: `x0 <= x1`, `y0 <= y1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bx {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bx {
    pub fn new(a: Pt, b: Pt) -> Self {
        Self { x0: a.x.min(b.x), y0: a.y.min(b.y), x1: a.x.max(b.x), y1: a.y.max(b.y) }
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn centre(&self) -> Pt {
        Pt::new((self.x0 + self.x1) / 2.0, (self.y0 + self.y1) / 2.0)
    }

    pub fn contains(&self, p: Pt, slop: f32) -> bool {
        p.x >= self.x0 - slop
            && p.x <= self.x1 + slop
            && p.y >= self.y0 - slop
            && p.y <= self.y1 + slop
    }

    pub fn of_points(points: &[Pt]) -> Self {
        let mut b = Bx { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN };
        for p in points {
            b.x0 = b.x0.min(p.x);
            b.y0 = b.y0.min(p.y);
            b.x1 = b.x1.max(p.x);
            b.y1 = b.y1.max(p.y);
        }
        b
    }

    pub fn grow(&self, by: f32) -> Self {
        Bx { x0: self.x0 - by, y0: self.y0 - by, x1: self.x1 + by, y1: self.y1 + by }
    }

    /// Where `p`, relative to `self`, lands relative to `to`.
    fn map(&self, p: Pt, to: &Bx) -> Pt {
        let sx = if self.width() > 0.0 { to.width() / self.width() } else { 1.0 };
        let sy = if self.height() > 0.0 { to.height() / self.height() } else { 1.0 };
        Pt::new(to.x0 + (p.x - self.x0) * sx, to.y0 + (p.y - self.y0) * sy)
    }
}

/// The tools, in the order the edit bar shows them, with their keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Pen,
    Marker,
    Mosaic,
    Blur,
    Text,
    Number,
    Magnifier,
    Eraser,
}

impl Tool {
    pub const ALL: [Tool; 13] = [
        Tool::Select,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Line,
        Tool::Arrow,
        Tool::Pen,
        Tool::Marker,
        Tool::Mosaic,
        Tool::Blur,
        Tool::Text,
        Tool::Number,
        Tool::Magnifier,
        Tool::Eraser,
    ];

    /// The single key that picks this tool.
    pub fn key(self) -> &'static str {
        match self {
            Tool::Select => "v",
            Tool::Rect => "r",
            Tool::Ellipse => "e",
            Tool::Line => "l",
            Tool::Arrow => "a",
            Tool::Pen => "p",
            Tool::Marker => "m",
            Tool::Mosaic => "x",
            Tool::Blur => "b",
            Tool::Text => "t",
            Tool::Number => "n",
            Tool::Magnifier => "g",
            Tool::Eraser => "d",
        }
    }

    pub fn from_key(key: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Rect => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Line => "Line",
            Tool::Arrow => "Arrow",
            Tool::Pen => "Pen",
            Tool::Marker => "Highlighter",
            Tool::Mosaic => "Pixelate",
            Tool::Blur => "Blur",
            Tool::Text => "Text",
            Tool::Number => "Number",
            Tool::Magnifier => "Magnifier",
            Tool::Eraser => "Eraser",
        }
    }

    /// Which style controls the property bar shows for this tool.
    pub fn uses(self) -> Uses {
        match self {
            Tool::Rect | Tool::Ellipse => {
                Uses { color: true, width: true, fill: true, dash: true, font: false }
            }
            Tool::Line | Tool::Arrow => {
                Uses { color: true, width: true, fill: false, dash: true, font: false }
            }
            Tool::Pen | Tool::Marker => {
                Uses { color: true, width: true, fill: false, dash: false, font: false }
            }
            Tool::Mosaic | Tool::Blur => {
                Uses { color: false, width: true, fill: false, dash: false, font: false }
            }
            Tool::Text => Uses { color: true, width: false, fill: true, dash: false, font: true },
            Tool::Number => {
                Uses { color: true, width: false, fill: false, dash: false, font: true }
            }
            Tool::Magnifier => {
                Uses { color: true, width: true, fill: false, dash: false, font: false }
            }
            Tool::Select | Tool::Eraser => Uses::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    pub color: bool,
    pub width: bool,
    pub fill: bool,
    pub dash: bool,
    pub font: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Solid,
    /// The stroke colour at a third.
    Translucent,
}

/// How a shape is drawn. For mosaic and blur, `width` is the block size
/// and the blur radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: [u8; 4],
    pub width: f32,
    pub fill: Fill,
    pub dashed: bool,
    pub font_size: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            color: [0xff, 0x3b, 0x30, 0xff],
            width: 4.0,
            fill: Fill::None,
            dashed: false,
            font_size: 28.0,
        }
    }
}

/// Preset colours of the property bar.
pub const PALETTE: [[u8; 4]; 8] = [
    [0xff, 0x3b, 0x30, 0xff],
    [0xff, 0x95, 0x00, 0xff],
    [0xff, 0xcc, 0x00, 0xff],
    [0x34, 0xc7, 0x59, 0xff],
    [0x00, 0x7a, 0xff, 0xff],
    [0xaf, 0x52, 0xde, 0xff],
    [0xff, 0xff, 0xff, 0xff],
    [0x00, 0x00, 0x00, 0xff],
];

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Rect(Bx),
    Ellipse(Bx),
    /// A polyline: two points is a line.
    Line(Vec<Pt>),
    Arrow(Pt, Pt),
    Pen(Vec<Pt>),
    Marker(Vec<Pt>),
    Mosaic(Bx),
    Blur(Bx),
    Text {
        at: Pt,
        text: String,
    },
    Number {
        at: Pt,
        n: u32,
    },
    /// `source` drawn enlarged into `target`, joined by a line.
    Magnifier {
        source: Bx,
        target: Bx,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: u64,
    pub kind: Kind,
    pub style: Style,
}

impl Shape {
    /// The box the shape covers, without its stroke.
    pub fn bounds(&self) -> Bx {
        match &self.kind {
            Kind::Rect(b) | Kind::Ellipse(b) | Kind::Mosaic(b) | Kind::Blur(b) => *b,
            Kind::Line(p) | Kind::Pen(p) | Kind::Marker(p) => Bx::of_points(p),
            Kind::Arrow(a, b) => Bx::new(*a, *b),
            Kind::Text { at, text } => {
                let lines = text.split('\n').count().max(1) as f32;
                // Latin letters are about 0.6 em wide, CJK a full em.
                let em =
                    |l: &str| l.chars().map(|c| if c.is_ascii() { 0.6 } else { 1.0 }).sum::<f32>();
                let longest = text.split('\n').map(em).fold(0.6, f32::max);
                let s = self.style.font_size;
                let pad = s * TEXT_PAD;
                Bx::new(
                    *at,
                    Pt::new(
                        at.x + longest * s + pad * 2.0,
                        at.y + lines * s * LINE_HEIGHT + pad * 2.0,
                    ),
                )
            }
            Kind::Number { at, .. } => {
                let r = number_radius(self.style.font_size);
                Bx::new(Pt::new(at.x - r, at.y - r), Pt::new(at.x + r, at.y + r))
            }
            Kind::Magnifier { source, target } => Bx {
                x0: source.x0.min(target.x0),
                y0: source.y0.min(target.y0),
                x1: source.x1.max(target.x1),
                y1: source.y1.max(target.y1),
            },
        }
    }

    /// Whether a click at `p` picks this shape. Outlines are picked near
    /// the stroke; filled and solid things anywhere inside.
    pub fn hit(&self, p: Pt, slop: f32) -> bool {
        let reach = self.style.width / 2.0 + slop;
        match &self.kind {
            Kind::Rect(b) => {
                if self.style.fill != Fill::None {
                    b.contains(p, reach)
                } else {
                    b.contains(p, reach) && !b.grow(-reach).contains(p, 0.0)
                }
            }
            Kind::Ellipse(b) => {
                let c = b.centre();
                let (rx, ry) = (b.width() / 2.0, b.height() / 2.0);
                if rx <= 0.0 || ry <= 0.0 {
                    return b.contains(p, reach);
                }
                let d = ((p.x - c.x) / rx).powi(2) + ((p.y - c.y) / ry).powi(2);
                let band = reach / rx.min(ry);
                if self.style.fill != Fill::None {
                    d <= (1.0 + band).powi(2)
                } else {
                    (d.sqrt() - 1.0).abs() <= band
                }
            }
            Kind::Line(pts) | Kind::Pen(pts) | Kind::Marker(pts) => {
                let reach = if matches!(self.kind, Kind::Marker(_)) { reach * 3.0 } else { reach };
                if pts.len() == 1 {
                    return pts[0].dist(p) <= reach;
                }
                pts.windows(2).any(|w| seg_dist(p, w[0], w[1]) <= reach)
            }
            Kind::Arrow(a, b) => seg_dist(p, *a, *b) <= reach.max(slop * 2.0),
            Kind::Magnifier { source, target } => {
                source.contains(p, slop) || target.contains(p, slop)
            }
            Kind::Mosaic(_) | Kind::Blur(_) | Kind::Text { .. } | Kind::Number { .. } => {
                self.bounds().contains(p, slop)
            }
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        let mv = |p: &mut Pt| {
            p.x += dx;
            p.y += dy;
        };
        let mvb = |b: &mut Bx| {
            b.x0 += dx;
            b.x1 += dx;
            b.y0 += dy;
            b.y1 += dy;
        };
        match &mut self.kind {
            Kind::Rect(b) | Kind::Ellipse(b) | Kind::Mosaic(b) | Kind::Blur(b) => mvb(b),
            Kind::Line(p) | Kind::Pen(p) | Kind::Marker(p) => p.iter_mut().for_each(mv),
            Kind::Arrow(a, b) => {
                mv(a);
                mv(b);
            }
            Kind::Text { at, .. } | Kind::Number { at, .. } => mv(at),
            Kind::Magnifier { source, target } => {
                mvb(source);
                mvb(target);
            }
        }
    }

    /// Fit the shape from its current bounds into `to`. Text and numbers
    /// keep their size and move to the new corner.
    pub fn reshape(&mut self, to: Bx) {
        let from = self.bounds();
        match &mut self.kind {
            Kind::Rect(b) | Kind::Ellipse(b) | Kind::Mosaic(b) | Kind::Blur(b) => *b = to,
            Kind::Line(p) | Kind::Pen(p) | Kind::Marker(p) => {
                p.iter_mut().for_each(|q| *q = from.map(*q, &to))
            }
            Kind::Arrow(a, b) => {
                *a = from.map(*a, &to);
                *b = from.map(*b, &to);
            }
            Kind::Magnifier { target, .. } => *target = to,
            Kind::Text { .. } | Kind::Number { .. } => {
                self.translate(to.x0 - from.x0, to.y0 - from.y0);
            }
        }
    }

    /// Whether the shape is too small to keep once drawn (a click with a
    /// box tool, an empty text).
    pub fn is_degenerate(&self) -> bool {
        match &self.kind {
            Kind::Rect(b) | Kind::Ellipse(b) | Kind::Mosaic(b) | Kind::Blur(b) => {
                b.width() < 2.0 || b.height() < 2.0
            }
            Kind::Magnifier { source, target } => {
                source.width() < 2.0 || source.height() < 2.0 || target.width() < 2.0
            }
            Kind::Arrow(a, b) => a.dist(*b) < 2.0,
            Kind::Line(p) => {
                p.len() < 2 || Bx::of_points(p).width().max(Bx::of_points(p).height()) < 2.0
            }
            Kind::Pen(p) | Kind::Marker(p) => p.is_empty(),
            Kind::Text { text, .. } => text.trim().is_empty(),
            Kind::Number { .. } => false,
        }
    }
}

/// Text line height, in ems.
pub const LINE_HEIGHT: f32 = 1.3;
/// Padding around text, in ems: room for its background.
pub const TEXT_PAD: f32 = 0.25;

/// A number badge's radius for a font size.
pub fn number_radius(font_size: f32) -> f32 {
    font_size * 0.75
}

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    p.dist(Pt::new(a.x + t * dx, a.y + t * dy))
}

/// The shapes of one image, with undo and redo.
#[derive(Clone, Debug, Default)]
pub struct Document {
    shapes: Vec<Shape>,
    undo: Vec<Vec<Shape>>,
    redo: Vec<Vec<Shape>>,
    next_id: u64,
    /// The shape being drawn: not in `shapes` until committed.
    draft: Option<Shape>,
}

impl Document {
    /// A document holding `shapes`, with no history.
    pub fn from_shapes(shapes: Vec<Shape>) -> Self {
        let next_id = shapes.iter().map(|s| s.id).max().unwrap_or(0);
        Self { shapes, next_id, ..Self::default() }
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    pub fn draft(&self) -> Option<&Shape> {
        self.draft.as_ref()
    }

    pub fn draft_mut(&mut self) -> Option<&mut Shape> {
        self.draft.as_mut()
    }

    /// Everything to draw, the draft last.
    pub fn visible(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().chain(self.draft.iter())
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.draft.is_none()
    }

    pub fn get(&self, id: u64) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    /// The next number a Number badge gets: one past the highest present.
    pub fn next_number(&self) -> u32 {
        self.shapes
            .iter()
            .filter_map(|s| if let Kind::Number { n, .. } = s.kind { Some(n) } else { None })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Start drawing with `tool` at `p`. Returns whether a draft began
    /// (Select and Eraser draw nothing).
    pub fn begin(&mut self, tool: Tool, p: Pt, style: Style) -> bool {
        let kind = match tool {
            Tool::Rect => Kind::Rect(Bx::new(p, p)),
            Tool::Ellipse => Kind::Ellipse(Bx::new(p, p)),
            Tool::Line => Kind::Line(vec![p, p]),
            Tool::Arrow => Kind::Arrow(p, p),
            Tool::Pen => Kind::Pen(vec![p]),
            Tool::Marker => Kind::Marker(vec![p]),
            Tool::Mosaic => Kind::Mosaic(Bx::new(p, p)),
            Tool::Blur => Kind::Blur(Bx::new(p, p)),
            Tool::Text => Kind::Text { at: p, text: String::new() },
            Tool::Number => Kind::Number { at: p, n: self.next_number() },
            Tool::Magnifier => Kind::Magnifier { source: Bx::new(p, p), target: Bx::new(p, p) },
            Tool::Select | Tool::Eraser => return false,
        };
        self.next_id += 1;
        self.draft = Some(Shape { id: self.next_id, kind, style });
        true
    }

    /// The pointer moved to `p` while drawing from `origin`.
    pub fn drag(&mut self, origin: Pt, p: Pt) {
        let Some(d) = self.draft.as_mut() else { return };
        match &mut d.kind {
            Kind::Rect(b) | Kind::Ellipse(b) | Kind::Mosaic(b) | Kind::Blur(b) => {
                *b = Bx::new(origin, p)
            }
            Kind::Line(pts) => {
                if let Some(last) = pts.last_mut() {
                    *last = p;
                }
            }
            Kind::Arrow(_, b) => *b = p,
            Kind::Pen(pts) | Kind::Marker(pts) => {
                if pts.last().is_none_or(|l| l.dist(p) >= 1.0) {
                    pts.push(p);
                }
            }
            Kind::Magnifier { source, target } => {
                *source = Bx::new(origin, p);
                // The enlargement sits beside the source, twice its size.
                let (w, h) = (source.width() * 2.0, source.height() * 2.0);
                let at = Pt::new(source.x1 + 16.0, source.y0);
                *target = Bx::new(at, Pt::new(at.x + w, at.y + h));
            }
            Kind::Number { at, .. } => *at = p,
            Kind::Text { .. } => {}
        }
    }

    /// A polyline's next corner (a click while drawing a line).
    pub fn add_corner(&mut self, p: Pt) {
        if let Some(Shape { kind: Kind::Line(pts), .. }) = self.draft.as_mut() {
            pts.push(p);
        }
    }

    /// Keep the draft unless it is degenerate. Returns the kept id.
    pub fn commit(&mut self) -> Option<u64> {
        let d = self.draft.take()?;
        if d.is_degenerate() {
            return None;
        }
        self.checkpoint();
        let id = d.id;
        self.shapes.push(d);
        Some(id)
    }

    pub fn cancel(&mut self) {
        self.draft = None;
    }

    /// The topmost shape at `p`.
    pub fn hit(&self, p: Pt, slop: f32) -> Option<u64> {
        self.shapes.iter().rev().find(|s| s.hit(p, slop)).map(|s| s.id)
    }

    /// Change one shape, as one undo step.
    pub fn edit(&mut self, id: u64, f: impl FnOnce(&mut Shape)) {
        if self.shapes.iter().any(|s| s.id == id) {
            self.checkpoint();
            if let Some(s) = self.shapes.iter_mut().find(|s| s.id == id) {
                f(s);
            }
        }
    }

    /// Change one shape without an undo step: the middle of a drag whose
    /// start called [`Document::checkpoint`].
    pub fn edit_quietly(&mut self, id: u64, f: impl FnOnce(&mut Shape)) {
        if let Some(s) = self.shapes.iter_mut().find(|s| s.id == id) {
            f(s);
        }
    }

    pub fn remove(&mut self, id: u64) -> bool {
        if !self.shapes.iter().any(|s| s.id == id) {
            return false;
        }
        self.checkpoint();
        self.shapes.retain(|s| s.id != id);
        true
    }

    pub fn clear(&mut self) {
        if !self.shapes.is_empty() {
            self.checkpoint();
            self.shapes.clear();
        }
    }

    /// Remember the shapes as they are, for undo.
    pub fn checkpoint(&mut self) {
        self.undo.push(self.shapes.clone());
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        self.draft = None;
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.shapes, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.shapes, next));
                true
            }
            None => false,
        }
    }

    /// Every shape moved by `(dx, dy)`: a crop moved the image under them.
    pub fn translate_all(&mut self, dx: f32, dy: f32) {
        for s in &mut self.shapes {
            s.translate(dx, dy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(doc: &mut Document, tool: Tool, a: (f32, f32), b: (f32, f32)) -> Option<u64> {
        let (a, b) = (Pt::new(a.0, a.1), Pt::new(b.0, b.1));
        doc.begin(tool, a, Style::default());
        doc.drag(a, b);
        doc.commit()
    }

    #[test]
    fn drawn_shapes_are_kept_and_a_click_with_a_box_tool_is_not() {
        let mut doc = Document::default();
        assert!(draw(&mut doc, Tool::Rect, (10.0, 10.0), (110.0, 60.0)).is_some());
        assert!(draw(&mut doc, Tool::Rect, (10.0, 10.0), (10.5, 10.0)).is_none());
        assert_eq!(doc.shapes().len(), 1);
        assert_eq!(
            doc.shapes()[0].kind,
            Kind::Rect(Bx::new(Pt::new(10.0, 10.0), Pt::new(110.0, 60.0)))
        );
    }

    #[test]
    fn numbers_count_up_and_continue_after_undo() {
        let mut doc = Document::default();
        for i in 0..3 {
            let p = Pt::new(20.0 * i as f32, 0.0);
            doc.begin(Tool::Number, p, Style::default());
            doc.commit();
        }
        let ns: Vec<u32> = doc
            .shapes()
            .iter()
            .filter_map(|s| if let Kind::Number { n, .. } = s.kind { Some(n) } else { None })
            .collect();
        assert_eq!(ns, [1, 2, 3]);
        doc.undo();
        assert_eq!(doc.next_number(), 3);
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut doc = Document::default();
        let id = draw(&mut doc, Tool::Arrow, (0.0, 0.0), (50.0, 50.0)).unwrap();
        doc.edit(id, |s| s.style.color = PALETTE[4]);
        assert_eq!(doc.get(id).unwrap().style.color, PALETTE[4]);
        assert!(doc.undo());
        assert_eq!(doc.get(id).unwrap().style.color, Style::default().color);
        assert!(doc.undo());
        assert!(doc.shapes().is_empty());
        assert!(!doc.undo());
        assert!(doc.redo() && doc.redo());
        assert_eq!(doc.get(id).unwrap().style.color, PALETTE[4]);
    }

    #[test]
    fn a_new_change_drops_the_redo_branch() {
        let mut doc = Document::default();
        draw(&mut doc, Tool::Rect, (0.0, 0.0), (20.0, 20.0));
        doc.undo();
        draw(&mut doc, Tool::Ellipse, (0.0, 0.0), (20.0, 20.0));
        assert!(!doc.can_redo());
    }

    #[test]
    fn outlines_are_picked_at_the_stroke_and_fills_anywhere() {
        let mut doc = Document::default();
        let id = draw(&mut doc, Tool::Rect, (0.0, 0.0), (100.0, 100.0)).unwrap();
        assert_eq!(doc.hit(Pt::new(1.0, 50.0), 3.0), Some(id));
        assert_eq!(doc.hit(Pt::new(50.0, 50.0), 3.0), None);
        doc.edit(id, |s| s.style.fill = Fill::Solid);
        assert_eq!(doc.hit(Pt::new(50.0, 50.0), 3.0), Some(id));
    }

    #[test]
    fn the_topmost_shape_wins() {
        let mut doc = Document::default();
        draw(&mut doc, Tool::Mosaic, (0.0, 0.0), (100.0, 100.0));
        let top = draw(&mut doc, Tool::Blur, (10.0, 10.0), (90.0, 90.0)).unwrap();
        assert_eq!(doc.hit(Pt::new(50.0, 50.0), 0.0), Some(top));
    }

    #[test]
    fn arrows_and_pen_strokes_are_picked_along_their_length() {
        let mut doc = Document::default();
        let arrow = draw(&mut doc, Tool::Arrow, (0.0, 0.0), (100.0, 0.0)).unwrap();
        assert_eq!(doc.hit(Pt::new(50.0, 2.0), 3.0), Some(arrow));
        assert_eq!(doc.hit(Pt::new(50.0, 30.0), 3.0), None);
        let pen = {
            doc.begin(Tool::Pen, Pt::new(0.0, 50.0), Style::default());
            doc.drag(Pt::new(0.0, 50.0), Pt::new(30.0, 80.0));
            doc.commit().unwrap()
        };
        assert_eq!(doc.hit(Pt::new(15.0, 65.0), 3.0), Some(pen));
    }

    #[test]
    fn shapes_stay_objects_and_can_be_moved_and_reshaped_later() {
        let mut doc = Document::default();
        let id = draw(&mut doc, Tool::Line, (0.0, 0.0), (10.0, 10.0)).unwrap();
        doc.edit(id, |s| s.translate(5.0, 5.0));
        assert_eq!(doc.get(id).unwrap().bounds(), Bx::new(Pt::new(5.0, 5.0), Pt::new(15.0, 15.0)));
        doc.edit(id, |s| s.reshape(Bx::new(Pt::new(0.0, 0.0), Pt::new(20.0, 40.0))));
        assert_eq!(
            doc.get(id).unwrap().kind,
            Kind::Line(vec![Pt::new(0.0, 0.0), Pt::new(20.0, 40.0)])
        );
    }

    #[test]
    fn a_polyline_takes_corners() {
        let mut doc = Document::default();
        let o = Pt::new(0.0, 0.0);
        doc.begin(Tool::Line, o, Style::default());
        doc.drag(o, Pt::new(10.0, 0.0));
        doc.add_corner(Pt::new(10.0, 0.0));
        doc.drag(o, Pt::new(10.0, 10.0));
        let id = doc.commit().unwrap();
        let Kind::Line(p) = &doc.get(id).unwrap().kind else { panic!() };
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn the_magnifier_puts_a_double_size_copy_beside_its_source() {
        let mut doc = Document::default();
        let id = draw(&mut doc, Tool::Magnifier, (10.0, 10.0), (30.0, 20.0)).unwrap();
        let Kind::Magnifier { source, target } = doc.get(id).unwrap().kind else { panic!() };
        assert_eq!((source.width(), source.height()), (20.0, 10.0));
        assert_eq!((target.width(), target.height()), (40.0, 20.0));
        assert!(target.x0 > source.x1);
    }

    #[test]
    fn empty_text_is_dropped() {
        let mut doc = Document::default();
        doc.begin(Tool::Text, Pt::new(0.0, 0.0), Style::default());
        assert!(doc.commit().is_none());
        doc.begin(Tool::Text, Pt::new(0.0, 0.0), Style::default());
        if let Some(Shape { kind: Kind::Text { text, .. }, .. }) = doc.draft_mut() {
            text.push_str("你好");
        }
        assert!(doc.commit().is_some());
    }

    #[test]
    fn tool_keys_are_unique() {
        let mut keys: Vec<_> = Tool::ALL.iter().map(|t| t.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), Tool::ALL.len());
        assert_eq!(Tool::from_key("n"), Some(Tool::Number));
    }
}
