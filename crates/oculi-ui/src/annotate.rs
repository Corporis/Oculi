//! Markup, shared by pins and the capture overlay: what a press, drag and
//! key do to a [`Document`], and the edit and property bars.
//!
//! The host view maps its pointer to source-image pixels and passes them
//! here; it draws the document by flattening it (`oculi-render`).

use gpui::{
    Context, CursorStyle, Div, Hsla, InteractiveElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, svg,
};
use oculi_core::annot::{Document, Fill, Kind, PALETTE, Pt, Shape, Style, Tool};

use crate::theme::{self, Palette};

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Drawing { origin: Pt },
    Moving { id: u64, last: Pt },
}

/// One image's markup session. It outlives the session: leaving markup
/// keeps every shape, and coming back finds them editable.
#[derive(Clone, Debug)]
pub struct Annotator {
    pub doc: Document,
    pub tool: Tool,
    pub style: Style,
    pub selected: Option<u64>,
    gesture: Option<Gesture>,
}

impl Default for Annotator {
    fn default() -> Self {
        Self {
            doc: Document::default(),
            tool: Tool::Rect,
            style: Style::default(),
            selected: None,
            gesture: None,
        }
    }
}

/// Line widths and font sizes the property bar offers.
const WIDTHS: [f32; 3] = [2.0, 4.0, 8.0];
const FONT_SIZES: [f32; 3] = [18.0, 28.0, 40.0];

impl Annotator {
    /// A session over shapes made elsewhere: a capture's markup carried
    /// into its pin.
    pub fn with_shapes(shapes: Vec<Shape>) -> Self {
        Self { doc: Document::from_shapes(shapes), ..Self::default() }
    }

    /// Whether text is being typed into a text shape.
    pub fn typing(&self) -> bool {
        matches!(self.doc.draft(), Some(Shape { kind: Kind::Text { .. }, .. }))
    }

    pub fn is_drawing(&self) -> bool {
        self.gesture.is_some()
    }

    /// Finish what is in progress: typed text is kept, a half-drawn shape
    /// is dropped.
    pub fn settle(&mut self) {
        if self.typing() {
            self.selected = self.doc.commit();
        } else {
            self.doc.cancel();
        }
        self.gesture = None;
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.settle();
        self.tool = tool;
        if tool != Tool::Select {
            self.selected = None;
        }
    }

    /// The pointer went down at `p`, in source pixels. `slop` is how far
    /// from a stroke still picks it, also in source pixels.
    pub fn down(&mut self, p: Pt, slop: f32) {
        if self.typing() {
            self.settle();
            return;
        }
        match self.tool {
            Tool::Select => {
                self.selected = self.doc.hit(p, slop);
                if let Some(id) = self.selected {
                    self.doc.checkpoint();
                    self.gesture = Some(Gesture::Moving { id, last: p });
                }
            }
            Tool::Eraser => {
                if let Some(id) = self.doc.hit(p, slop) {
                    self.doc.remove(id);
                }
            }
            Tool::Number => {
                self.doc.begin(Tool::Number, p, self.style);
                self.selected = self.doc.commit();
            }
            Tool::Text => {
                self.selected = None;
                self.doc.begin(Tool::Text, p, self.style);
            }
            tool => {
                // A press on an existing shape picks it rather than drawing
                // over it, so finished markup stays editable.
                if let Some(id) = self.doc.hit(p, slop).filter(|_| self.selected.is_some()) {
                    self.selected = Some(id);
                    self.doc.checkpoint();
                    self.gesture = Some(Gesture::Moving { id, last: p });
                    return;
                }
                self.selected = None;
                if self.doc.begin(tool, p, self.style) {
                    self.gesture = Some(Gesture::Drawing { origin: p });
                }
            }
        }
    }

    pub fn moved(&mut self, p: Pt) {
        match self.gesture {
            Some(Gesture::Drawing { origin }) => self.doc.drag(origin, p),
            Some(Gesture::Moving { id, last }) => {
                self.doc.edit_quietly(id, |s| s.translate(p.x - last.x, p.y - last.y));
                self.gesture = Some(Gesture::Moving { id, last: p });
            }
            None => {}
        }
    }

    pub fn up(&mut self, p: Pt) {
        match self.gesture.take() {
            Some(Gesture::Drawing { origin }) => {
                self.doc.drag(origin, p);
                self.selected = self.doc.commit();
            }
            Some(Gesture::Moving { id, last }) => {
                self.doc.edit_quietly(id, |s| s.translate(p.x - last.x, p.y - last.y));
            }
            None => {}
        }
    }

    /// A key while marking up. Returns whether it was used; Escape is left
    /// to the host (it ends markup) unless text is being typed.
    pub fn key(&mut self, key: &str, typed: Option<&str>, m: gpui::Modifiers) -> bool {
        if self.typing() {
            match key {
                "escape" => self.settle(),
                "enter" if m.platform => self.settle(),
                "enter" => self.push_text("\n"),
                "backspace" => {
                    if let Some(Shape { kind: Kind::Text { text, .. }, .. }) = self.doc.draft_mut()
                    {
                        text.pop();
                    }
                }
                _ => match typed {
                    Some(t) if !m.platform && !m.control => self.push_text(t),
                    _ => return false,
                },
            }
            return true;
        }
        match (key, m.platform, m.shift) {
            ("z", true, false) => {
                self.doc.undo();
                self.selected = None;
            }
            ("z", true, true) => {
                self.doc.redo();
                self.selected = None;
            }
            ("backspace" | "delete", false, _) => match self.selected.take() {
                Some(id) => {
                    self.doc.remove(id);
                }
                None => return false,
            },
            (k, false, false) if !m.control && !m.alt => match Tool::from_key(k) {
                Some(t) => self.set_tool(t),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn push_text(&mut self, t: &str) {
        if let Some(Shape { kind: Kind::Text { text, .. }, .. }) = self.doc.draft_mut() {
            text.push_str(t);
        }
    }

    /// Change the style: the next shape's, and the picked shape's.
    pub fn restyle(&mut self, f: impl Fn(&mut Style)) {
        f(&mut self.style);
        if let Some(d) = self.doc.draft_mut() {
            f(&mut d.style);
        }
        if let Some(id) = self.selected {
            self.doc.edit(id, |s| f(&mut s.style));
        }
    }

    /// The tool the property bar is for: the picked shape's, else the tool.
    fn styled_tool(&self) -> Tool {
        match self.selected.and_then(|id| self.doc.get(id)).map(|s| &s.kind) {
            Some(Kind::Rect(_)) => Tool::Rect,
            Some(Kind::Ellipse(_)) => Tool::Ellipse,
            Some(Kind::Line(_)) => Tool::Line,
            Some(Kind::Arrow(..)) => Tool::Arrow,
            Some(Kind::Pen(_)) => Tool::Pen,
            Some(Kind::Marker(_)) => Tool::Marker,
            Some(Kind::Mosaic(_)) => Tool::Mosaic,
            Some(Kind::Blur(_)) => Tool::Blur,
            Some(Kind::Text { .. }) => Tool::Text,
            Some(Kind::Number { .. }) => Tool::Number,
            Some(Kind::Magnifier { .. }) => Tool::Magnifier,
            None => self.tool,
        }
    }

    /// The pointer for the current tool.
    pub fn cursor(&self) -> CursorStyle {
        match self.tool {
            Tool::Select => CursorStyle::Arrow,
            Tool::Text => CursorStyle::IBeam,
            Tool::Eraser => CursorStyle::PointingHand,
            _ => CursorStyle::Crosshair,
        }
    }

    /// The picked shape's bounds, for its outline.
    pub fn selection_bounds(&self) -> Option<oculi_core::annot::Bx> {
        self.selected.and_then(|id| self.doc.get(id)).map(|s| s.bounds())
    }
}

fn tool_icon(t: Tool) -> &'static str {
    match t {
        Tool::Select => "icons/t-select.svg",
        Tool::Rect => "icons/t-rect.svg",
        Tool::Ellipse => "icons/t-ellipse.svg",
        Tool::Line => "icons/t-line.svg",
        Tool::Arrow => "icons/t-arrow.svg",
        Tool::Pen => "icons/t-pen.svg",
        Tool::Marker => "icons/t-marker.svg",
        Tool::Mosaic => "icons/t-mosaic.svg",
        Tool::Blur => "icons/t-blur.svg",
        Tool::Text => "icons/t-text.svg",
        Tool::Number => "icons/t-number.svg",
        Tool::Magnifier => "icons/t-magnifier.svg",
        Tool::Eraser => "icons/t-eraser.svg",
    }
}

fn rgba(c: [u8; 4]) -> Hsla {
    theme::hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32, c[3] as f32 / 255.0)
}

/// A square icon button.
pub(crate) fn icon_button(
    id: impl Into<SharedString>,
    icon: &'static str,
    tip: impl Into<SharedString>,
    on: bool,
    enabled: bool,
    pal: Palette,
) -> gpui::Stateful<Div> {
    let tip: SharedString = tip.into();
    div()
        .id(id.into())
        .size(px(theme::TOOL))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(theme::CONTROL_RADIUS))
        .when(on, |d| d.bg(pal.accent.opacity(0.18)))
        .when(enabled && !on, |d| d.hover(|d| d.bg(pal.hover)))
        .when(enabled, |d| d.cursor(CursorStyle::PointingHand))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .tooltip(move |_, cx| crate::overlay::tip(tip.clone(), pal, cx))
        .child(svg().path(icon).size(px(18.0)).text_color(if on {
            pal.accent
        } else if enabled {
            pal.text
        } else {
            pal.subtle.opacity(0.45)
        }))
}

pub(crate) fn bar(pal: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap_0p5()
        .p(px(4.0))
        .rounded(px(theme::RADIUS))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.separator)
        .shadow_md()
}

fn divider(pal: Palette) -> Div {
    div().w(px(1.0)).h(px(18.0)).mx_1().bg(pal.separator)
}

/// The edit bar: tools, undo, redo, and `done` to leave markup.
pub fn edit_bar<V: 'static>(
    ann: &Annotator,
    pal: Palette,
    cx: &mut Context<V>,
    get: fn(&mut V) -> &mut Annotator,
    done: fn(&mut V, &mut gpui::Window, &mut Context<V>),
) -> Div {
    let mut row = bar(pal);
    for t in Tool::ALL {
        let label = format!("{}  {}", t.label(), t.key().to_uppercase());
        row = row.child(
            icon_button(format!("tool-{}", t.key()), tool_icon(t), label, ann.tool == t, true, pal)
                .on_click(cx.listener(move |v, _, _, cx| {
                    get(v).set_tool(t);
                    cx.notify();
                })),
        );
    }
    row.child(divider(pal))
        .child(
            icon_button("undo", "icons/undo.svg", "Undo  ⌘Z", false, ann.doc.can_undo(), pal)
                .on_click(cx.listener(move |v, _, _, cx| {
                    let a = get(v);
                    a.settle();
                    a.doc.undo();
                    a.selected = None;
                    cx.notify();
                })),
        )
        .child(
            icon_button("redo", "icons/redo.svg", "Redo  ⇧⌘Z", false, ann.doc.can_redo(), pal)
                .on_click(cx.listener(move |v, _, _, cx| {
                    let a = get(v);
                    a.doc.redo();
                    a.selected = None;
                    cx.notify();
                })),
        )
        .child(divider(pal))
        .child(icon_button("done", "icons/done.svg", "Finish  Esc", false, true, pal).on_click(
            cx.listener(move |v, _, window, cx| {
                get(v).settle();
                done(v, window, cx);
                cx.notify();
            }),
        ))
}

/// The property bar for the current tool or picked shape; `None` when the
/// tool has no properties.
pub fn property_bar<V: 'static>(
    ann: &Annotator,
    pal: Palette,
    cx: &mut Context<V>,
    get: fn(&mut V) -> &mut Annotator,
) -> Option<Div> {
    let tool = ann.styled_tool();
    let uses = tool.uses();
    if uses == Default::default() {
        return None;
    }
    let style = ann.selected.and_then(|id| ann.doc.get(id)).map(|s| s.style).unwrap_or(ann.style);
    let mut row = bar(pal);
    if uses.color {
        for c in PALETTE {
            let on = style.color == c;
            row = row.child(
                div()
                    .id(SharedString::from(format!("c{:02x}{:02x}{:02x}", c[0], c[1], c[2])))
                    .size(px(theme::TOOL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |v, _, _, cx| {
                        get(v).restyle(|s| s.color = c);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .size(px(if on { 20.0 } else { 16.0 }))
                            .rounded_full()
                            .bg(rgba(c))
                            .border_2()
                            .border_color(if on { pal.accent } else { pal.separator }),
                    ),
            );
        }
        row = row.child(divider(pal));
    }
    if uses.width {
        for (i, w) in WIDTHS.into_iter().enumerate() {
            let on = (style.width - w).abs() < 0.01;
            let label = ["Thin", "Medium", "Thick"][i];
            row = row.child(
                div()
                    .id(SharedString::from(format!("w{i}")))
                    .size(px(theme::TOOL))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(theme::CONTROL_RADIUS))
                    .when(on, |d| d.bg(pal.accent.opacity(0.18)))
                    .hover(|d| d.bg(pal.hover))
                    .cursor(CursorStyle::PointingHand)
                    .tooltip(move |_, cx| crate::overlay::tip(label.into(), pal, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |v, _, _, cx| {
                        get(v).restyle(|s| s.width = w);
                        cx.notify();
                    }))
                    .child(div().size(px(3.0 + w)).rounded_full().bg(if on {
                        pal.accent
                    } else {
                        pal.text
                    })),
            );
        }
    }
    if uses.fill {
        row = row.child(divider(pal));
        for (f, icon, label) in [
            (Fill::None, "icons/fill-none.svg", "No fill"),
            (Fill::Solid, "icons/fill-solid.svg", "Solid fill"),
            (Fill::Translucent, "icons/fill-half.svg", "Translucent fill"),
        ] {
            row = row.child(
                icon_button(format!("fill-{label}"), icon, label, style.fill == f, true, pal)
                    .on_click(cx.listener(move |v, _, _, cx| {
                        get(v).restyle(|s| s.fill = f);
                        cx.notify();
                    })),
            );
        }
    }
    if uses.dash {
        let on = style.dashed;
        row = row.child(icon_button("dash", "icons/dash.svg", "Dashed", on, true, pal).on_click(
            cx.listener(move |v, _, _, cx| {
                get(v).restyle(|s| s.dashed = !on);
                cx.notify();
            }),
        ));
    }
    if uses.font {
        row = row.child(divider(pal));
        for (i, size) in FONT_SIZES.into_iter().enumerate() {
            let on = (style.font_size - size).abs() < 0.01;
            row = row.child(
                div()
                    .id(SharedString::from(format!("f{i}")))
                    .h(px(theme::TOOL))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(px(theme::CONTROL_RADIUS))
                    .when(on, |d| d.bg(pal.accent.opacity(0.18)).text_color(pal.accent))
                    .hover(|d| d.bg(pal.hover))
                    .cursor(CursorStyle::PointingHand)
                    .text_size(px(11.0 + i as f32 * 2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |v, _, _, cx| {
                        get(v).restyle(|s| s.font_size = size);
                        cx.notify();
                    }))
                    .child(["S", "M", "L"][i]),
            );
        }
    }
    Some(row.text_color(pal.text).text_xs())
}

/// The bars stacked: edit bar, then property bar.
pub fn bars<V: 'static>(
    ann: &Annotator,
    pal: Palette,
    cx: &mut Context<V>,
    get: fn(&mut V) -> &mut Annotator,
    done: fn(&mut V, &mut gpui::Window, &mut Context<V>),
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(theme::GAP / 2.0))
        .child(edit_bar(ann, pal, cx, get, done))
        .children(property_bar(ann, pal, cx, get))
}

/// Width of the edit bar, for laying out around it.
pub fn bars_width() -> f32 {
    (Tool::ALL.len() as f32 + 3.0) * theme::TOOL + 2.0 * 9.0 + 8.0 + 40.0
}

/// Height of both bars.
pub const BARS_HEIGHT: f32 = theme::TOOL * 2.0 + 8.0 * 2.0 + theme::GAP / 2.0 + 4.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Pt {
        Pt::new(x, y)
    }

    #[test]
    fn drawing_then_picking_then_moving() {
        let mut a = Annotator::default();
        a.down(pt(10.0, 10.0), 4.0);
        a.moved(pt(50.0, 40.0));
        a.up(pt(50.0, 40.0));
        let id = a.selected.expect("new shape is picked");
        // A press on the picked rectangle's edge moves it.
        a.down(pt(10.0, 25.0), 4.0);
        a.moved(pt(20.0, 25.0));
        a.up(pt(20.0, 25.0));
        assert_eq!(a.doc.shapes().len(), 1);
        assert_eq!(a.doc.get(id).unwrap().bounds().x0, 20.0);
        // One undo puts it back.
        a.doc.undo();
        assert_eq!(a.doc.get(id).unwrap().bounds().x0, 10.0);
    }

    #[test]
    fn typing_text_then_escape_keeps_it() {
        let mut a = Annotator::default();
        a.set_tool(Tool::Text);
        a.down(pt(5.0, 5.0), 4.0);
        let m = gpui::Modifiers::default();
        assert!(a.key("h", Some("h"), m));
        assert!(a.key("i", Some("i"), m));
        assert!(a.key("escape", None, m));
        assert!(!a.typing());
        assert!(matches!(&a.doc.shapes()[0].kind, Kind::Text { text, .. } if text == "hi"));
    }

    #[test]
    fn tool_keys_and_delete() {
        let mut a = Annotator::default();
        let m = gpui::Modifiers::default();
        assert!(a.key("n", Some("n"), m));
        assert_eq!(a.tool, Tool::Number);
        a.down(pt(5.0, 5.0), 4.0);
        assert!(a.selected.is_some());
        assert!(a.key("backspace", None, m));
        assert!(a.doc.shapes().is_empty());
        assert!(!a.key("escape", None, m), "escape is the host's");
    }

    #[test]
    fn restyling_changes_the_picked_shape() {
        let mut a = Annotator::default();
        a.down(pt(0.0, 0.0), 4.0);
        a.up(pt(30.0, 30.0));
        a.restyle(|s| s.color = PALETTE[3]);
        assert_eq!(a.doc.shapes()[0].style.color, PALETTE[3]);
        assert_eq!(a.style.color, PALETTE[3]);
    }

    #[test]
    fn carried_shapes_are_not_an_undo_step() {
        let mut src = Annotator::default();
        src.down(pt(0.0, 0.0), 4.0);
        src.up(pt(30.0, 30.0));
        let a = Annotator::with_shapes(src.doc.shapes().to_vec());
        assert_eq!(a.doc.shapes().len(), 1);
        assert!(!a.doc.can_undo());
    }
}
