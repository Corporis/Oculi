//! One display's capture overlay.
//!
//! Layout follows eSearch's capture window: the size bar centred above the
//! selection, the tool bar beside it, the mouse bar following the pointer.
//! Look follows the Figma "Oculi—draft" Capture frame.

use std::{rc::Rc, sync::Arc};

use gpui::{
    Anchor, Anchored, AnyView, App, AppContext, Context, CursorStyle, Div, FocusHandle, Focusable,
    Hsla, ImageSource, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, RenderImage, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, WindowAppearance, anchored, div, img,
    point, prelude::FluentBuilder, px,
};
use image::RgbaImage;
use oculi_capture::{Frame, WindowArea};
use oculi_core::{
    Handle, Point, Rect, Selection,
    annot::{Pt, Shape, Tool as MarkTool},
    color::{Format, Rgb},
    expr,
    selection::{Direction, Field, Release},
};

use crate::{
    annotate::{self, Annotator},
    host::{Host, PluginAction},
    theme::{self, Palette},
    toolbar::{self, Press},
};

mod reader;
use reader::Reader;

/// What the user chose. The app closes every overlay, then acts.
pub enum Outcome {
    Cancel,
    /// The image and the display's pixels per point.
    Copy(RgbaImage, f32),
    Save(RgbaImage, f32),
    /// Pin the selection: its pixels, its markup (in its own pixels), its
    /// top left in global points and the display's scale.
    Pin {
        image: RgbaImage,
        shapes: Vec<Shape>,
        at: (f32, f32),
        scale: f32,
    },
}

/// The ratios the size bar's ratio button steps through.
const RATIOS: [Option<(u32, u32)>; 6] =
    [None, Some((1, 1)), Some((4, 3)), Some((3, 2)), Some((16, 9)), Some((9, 16))];

/// The size bar with five-digit numbers in it, in points.
const SIZE_BAR_ROOM: f32 = 360.0;

/// The outcome, and the window the selection shows, if it shows one.
type OnOutcome = Rc<dyn Fn(Outcome, Option<WindowArea>, &mut App)>;

pub struct Overlay {
    frame: Arc<Frame>,
    image: Arc<RenderImage>,
    selection: Selection,
    /// The pointer, in image pixels.
    pointer: Option<Point>,
    /// The size bar field being typed into, and what is typed.
    editing: Option<(Field, String)>,
    /// Right click: the mouse bar stops following and lists every colour
    /// format of the pixel it was over.
    all_formats: Option<Point>,
    /// A short note in the mouse bar: "copied", "next version".
    note: Option<SharedString>,
    /// Markup over the selection, in image pixels.
    ann: Annotator,
    /// A markup tool is in use: presses inside the selection draw.
    annotating: bool,
    /// The selection with its markup, drawn over it while there is markup.
    marked: Option<Arc<RenderImage>>,
    marked_stale: bool,
    retired: Vec<Arc<RenderImage>>,
    host: Rc<dyn Host>,
    actions: Vec<PluginAction>,
    /// What a plugin made of the selection.
    reader: Option<Reader>,
    focus: FocusHandle,
    on_outcome: OnOutcome,
}

impl Overlay {
    pub fn new(
        frame: Arc<Frame>,
        host: Rc<dyn Host>,
        on_outcome: impl Fn(Outcome, Option<WindowArea>, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let image = Arc::new(render_image(&frame.image));
        let selection = Selection::new(frame.size());
        Self {
            frame,
            image,
            selection,
            pointer: None,
            editing: None,
            all_formats: None,
            note: None,
            ann: Annotator::default(),
            annotating: false,
            marked: None,
            marked_stale: false,
            retired: Vec::new(),
            actions: host.actions(),
            host,
            reader: None,
            focus: cx.focus_handle(),
            on_outcome: Rc::new(on_outcome),
        }
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    fn scale(&self) -> f32 {
        self.frame.scale.max(0.1)
    }

    fn to_image(&self, p: gpui::Point<Pixels>) -> Point {
        let s = self.scale();
        Point::new((f32::from(p.x) * s).round() as i32, (f32::from(p.y) * s).round() as i32)
    }

    fn pt(&self, v: i32) -> Pixels {
        px(v as f32 / self.scale())
    }

    /// How near an edge, in image pixels, still grabs it.
    fn tolerance(&self) -> i32 {
        (6.0 * self.scale()).round() as i32
    }

    fn finish(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        let on_outcome = self.on_outcome.clone();
        let window = self.selected_window();
        cx.defer(move |cx| on_outcome(outcome, window, cx));
    }

    /// The window in the middle of the selection; none for a whole display.
    fn selected_window(&self) -> Option<WindowArea> {
        let r = self.selection.rect();
        if r.is_empty() || self.selection.is_whole() {
            return None;
        }
        self.frame.window_at(Point::new(r.x + r.width / 2, r.y + r.height / 2)).cloned()
    }

    /// The selection as exported: with its markup.
    fn selected_image(&self) -> Option<RgbaImage> {
        let r = self.selection.rect();
        if r.is_empty() {
            return None;
        }
        Some(if self.ann.doc.shapes().is_empty() {
            self.frame.crop(r)
        } else {
            oculi_render::flatten(
                &self.frame.image,
                Some(r),
                Default::default(),
                self.ann.doc.shapes(),
                Default::default(),
            )
        })
    }

    fn pin(&mut self, cx: &mut Context<Self>) {
        self.ann.settle();
        let r = self.selection.rect();
        if r.is_empty() {
            return;
        }
        let shapes = self
            .ann
            .doc
            .shapes()
            .iter()
            .cloned()
            .map(|mut s| {
                s.translate(-r.x as f32, -r.y as f32);
                s
            })
            .collect();
        let s = self.scale();
        let at = (
            self.frame.origin.0 as f32 + r.x as f32 / s,
            self.frame.origin.1 as f32 + r.y as f32 / s,
        );
        self.finish(Outcome::Pin { image: self.frame.crop(r), shapes, at, scale: s }, cx);
    }

    fn mark_changed(&mut self) {
        self.marked_stale = true;
    }

    fn start_markup(&mut self) {
        if !self.selection.is_detecting() || !self.selection.is_whole() {
            self.annotating = true;
            self.reader = None;
        }
    }

    fn to_pt(&self, p: gpui::Point<Pixels>) -> Pt {
        let s = self.scale();
        Pt::new(f32::from(p.x) * s, f32::from(p.y) * s)
    }

    fn in_selection(&self, p: Pt) -> bool {
        let r = self.selection.rect();
        p.x >= r.x as f32
            && p.y >= r.y as f32
            && p.x <= r.right() as f32
            && p.y <= r.bottom() as f32
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) {
        self.commit_edit();
        self.ann.settle();
        if let Some(image) = self.selected_image() {
            self.finish(Outcome::Copy(image, self.scale()), cx);
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(image) = self.selected_image() {
            self.finish(Outcome::Save(image, self.scale()), cx);
        }
    }

    /// A tool bar button was pressed.
    pub(crate) fn pressed(&mut self, press: Press, cx: &mut Context<Self>) {
        match press {
            Press::Close => self.finish(Outcome::Cancel, cx),
            Press::Copy => self.copy(cx),
            Press::Save => self.save(cx),
            Press::Pin => self.pin(cx),
            Press::Run(action) => self.run(action, cx),
            Press::Later => self.note = Some("Coming in a later version".into()),
        }
        cx.notify();
    }

    fn color_at_pointer(&self) -> Option<Rgb> {
        let p = self.frame.pixel(self.all_formats.or(self.pointer)?)?;
        Some(Rgb::new(p[0], p[1], p[2]))
    }

    fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.note = Some("Copied".into());
        cx.notify();
    }

    fn commit_edit(&mut self) {
        if let Some((field, text)) = self.editing.take()
            && let Ok(v) = expr::eval_pixels(&text)
        {
            self.selection.set_field(field, v);
        }
    }

    // Pointer.

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.commit_edit();
        self.note = None;
        self.all_formats = None;
        if self.annotating {
            let p = self.to_pt(e.position);
            if self.in_selection(p) || self.ann.typing() {
                self.ann.down(p, 4.0 * self.scale());
                self.mark_changed();
                cx.notify();
            }
            return;
        }
        if self.text_down(e.position, e.click_count) {
            cx.notify();
            return;
        }
        if e.click_count >= 2 && !self.selection.is_detecting() {
            let p = self.to_image(e.position);
            if self.selection.rect().contains(p) {
                self.copy(cx);
                return;
            }
        }
        self.selection.pointer_down(self.to_image(e.position), self.tolerance());
        cx.notify();
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let p = self.to_image(e.position);
        self.pointer = Some(p);
        if self.annotating {
            if self.ann.is_drawing() {
                self.ann.moved(self.to_pt(e.position));
                self.mark_changed();
            }
        } else if self.is_picking() {
            self.text_moved(e.position);
        } else if e.pressed_button == Some(MouseButton::Left) {
            self.selection.pointer_move(p);
        }
        cx.notify();
    }

    fn mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.annotating {
            if self.ann.is_drawing() {
                self.ann.up(self.to_pt(e.position));
                self.mark_changed();
                cx.notify();
            }
            return;
        }
        if self.is_picking() {
            self.text_up();
            cx.notify();
            return;
        }
        let p = self.to_image(e.position);
        let window = self.frame.window_at(p).map(|w| w.rect);
        if self.selection.pointer_up(p, window) == Release::SelectedWindow {
            self.all_formats = None;
        }
        cx.notify();
    }

    fn right_down(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.all_formats = match self.all_formats {
            Some(_) => None,
            None => self.pointer,
        };
        cx.notify();
    }

    // Keys.

    fn key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        if k.key == "enter" && !m.platform && !m.shift {
            cx.stop_propagation();
            self.copy(cx);
            return;
        }
        if self.editing.is_some() {
            self.edit_key(k.key.as_str(), k.key_char.as_deref(), m);
            cx.notify();
            return;
        }
        if self.annotating || self.ann.typing() {
            if self.ann.key(k.key.as_str(), k.key_char.as_deref(), m) {
                self.mark_changed();
                cx.notify();
                return;
            }
            if k.key == "escape" {
                // Escape leaves markup first, then the capture.
                self.ann.settle();
                self.ann.selected = None;
                self.annotating = false;
                self.mark_changed();
                cx.notify();
                return;
            }
        } else if !m.platform
            && !m.control
            && !m.alt
            && let Some(t) = MarkTool::from_key(k.key.as_str())
            && !self.selection.is_detecting()
        {
            self.ann.set_tool(t);
            self.start_markup();
            cx.notify();
            return;
        }
        let step = step(m);
        match (k.key.as_str(), m.platform) {
            // Escape leaves the text first, then the capture.
            ("escape", _) if self.reader.is_some() => self.reader = None,
            ("escape", _) => self.finish(Outcome::Cancel, cx),
            ("c", true) => self.copy_picked(cx),
            ("s", true) => self.save(cx),
            ("p", true) => self.pin(cx),
            ("a", true) if self.pick_all() => {}
            ("a", true) => self.selection.select_all(),
            ("s", false) => self.selection.reset(),
            ("k", false) => {
                if let Some(c) = self.color_at_pointer() {
                    self.copy_text(Format::Hex.css(c), cx);
                }
            }
            ("up", false) => self.nudge(Direction::Up, step),
            ("down", false) => self.nudge(Direction::Down, step),
            ("left", false) => self.nudge(Direction::Left, step),
            ("right", false) => self.nudge(Direction::Right, step),
            _ if !e.is_held && !self.ann.typing() => {
                let Some(action) = self
                    .actions
                    .iter()
                    .find(|a| {
                        a.action
                            .shortcut
                            .and_then(|s| gpui::Keystroke::parse(s).ok())
                            .is_some_and(|key| key.key == k.key && key.modifiers == m)
                    })
                    .copied()
                else {
                    return;
                };
                self.pressed(Press::Run(action), cx);
                return;
            }
            _ => return,
        }
        cx.notify();
    }

    fn nudge(&mut self, direction: Direction, step: i32) {
        let held = self.pointer.and_then(|p| {
            let saved = self.selection.is_detecting();
            // Arrow keys act on the selection even right after opening.
            if saved {
                return None;
            }
            self.selection.handle_at(p, self.tolerance())
        });
        self.selection.nudge(direction, step, held);
    }

    fn edit_key(&mut self, key: &str, typed: Option<&str>, m: gpui::Modifiers) {
        let Some((field, text)) = self.editing.as_mut() else { return };
        let field = *field;
        match key {
            "escape" => self.editing = None,
            "enter" => self.commit_edit(),
            "tab" => {
                self.commit_edit();
                let i = Field::ALL.iter().position(|f| *f == field).unwrap_or(0);
                let next = Field::ALL[(i + if m.shift { 5 } else { 1 }) % 6];
                self.start_edit(next);
            }
            "backspace" => {
                text.pop();
            }
            "up" | "down" => {
                let now = expr::eval_pixels(text).unwrap_or(field.value(self.selection.rect()));
                let delta = if key == "up" { step(m) } else { -step(m) };
                self.selection.set_field(field, now + delta);
                *text = field.value(self.selection.rect()).to_string();
            }
            _ => {
                if let Some(t) =
                    typed.filter(|t| t.chars().all(|c| "0123456789+-*/.() ".contains(c)))
                {
                    text.push_str(t);
                }
            }
        }
    }

    fn start_edit(&mut self, field: Field) {
        self.editing = Some((field, field.value(self.selection.rect()).to_string()));
    }
}

/// eSearch's arrow steps: 1, ⌃ 5, ⇧ 10.
fn step(m: gpui::Modifiers) -> i32 {
    if m.shift {
        10
    } else if m.control {
        5
    } else {
        1
    }
}

pub(crate) fn render_image(rgba: &RgbaImage) -> RenderImage {
    // GPUI draws BGRA.
    let mut bgra = rgba.clone();
    for p in bgra.pixels_mut() {
        p.0.swap(0, 2);
    }
    RenderImage::new(vec![image::Frame::new(bgra)])
}

/// Where the size bar hangs: centred over a selection wide enough for it,
/// else clear of the tool bar, which is taller than a small selection.
fn size_bar_anchor(x0: f32, x1: f32, view_width: f32) -> (Anchor, f32) {
    let tools = toolbar::left(x0, x1, view_width);
    let after_tools = tools + toolbar::WIDTH + theme::GAP;
    if x1 - x0 >= SIZE_BAR_ROOM {
        (Anchor::TopCenter, (x0 + x1) / 2.0)
    } else if tools >= x1 {
        if x1 >= SIZE_BAR_ROOM { (Anchor::TopRight, x1) } else { (Anchor::TopLeft, after_tools) }
    } else if view_width - x0 >= SIZE_BAR_ROOM {
        (Anchor::TopLeft, x0)
    } else {
        (Anchor::TopRight, tools - theme::GAP)
    }
}

fn cursor_for(handle: Option<Handle>, dragging: bool) -> CursorStyle {
    match handle {
        Some(Handle::Move) if dragging => CursorStyle::ClosedHand,
        Some(Handle::Move) => CursorStyle::OpenHand,
        Some(Handle::North | Handle::South) => CursorStyle::ResizeUpDown,
        Some(Handle::East | Handle::West) => CursorStyle::ResizeLeftRight,
        Some(Handle::NorthWest | Handle::SouthEast) => CursorStyle::ResizeUpLeftDownRight,
        Some(Handle::NorthEast | Handle::SouthWest) => CursorStyle::ResizeUpRightDownLeft,
        None => CursorStyle::Crosshair,
    }
}

impl Focusable for Overlay {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

struct Tip(SharedString, Palette);

/// A tooltip in the overlay's style.
pub(crate) fn tip(text: SharedString, pal: Palette, cx: &mut App) -> AnyView {
    cx.new(|_| Tip(text, pal)).into()
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(theme::CONTROL_RADIUS))
            .bg(self.1.surface)
            .border_1()
            .border_color(self.1.separator)
            .text_xs()
            .text_color(self.1.text)
            .child(self.0.clone())
    }
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let pal = Palette::new(dark);
        if self.reader.as_ref().is_some_and(|r| !r.is_of(self.selection.rect())) {
            self.reader = None;
        }
        if self.marked_stale {
            self.marked_stale = false;
            let r = self.selection.rect();
            let next = (self.ann.doc.visible().next().is_some() && !r.is_empty()).then(|| {
                let flat = oculi_render::flatten(
                    &self.frame.image,
                    Some(r),
                    Default::default(),
                    self.ann.doc.visible(),
                    Default::default(),
                );
                Arc::new(render_image(&flat))
            });
            if let Some(old) = std::mem::replace(&mut self.marked, next) {
                self.retired.push(old);
            }
        }
        for old in self.retired.drain(..) {
            let _ = window.drop_image(old);
        }
        let view = window.viewport_size();
        let (vw, vh) = (f32::from(view.width), f32::from(view.height));

        // What is outlined: the hovered window while detecting, else the selection.
        let detecting = self.selection.is_detecting() && self.reader.is_none();
        let hovered = self
            .pointer
            .filter(|_| detecting)
            .and_then(|p| self.frame.window_at(p))
            .map(|w| w.rect)
            .map(|r| r.clamped(self.frame.size()));
        let shown = hovered.unwrap_or(self.selection.rect());
        let held = self.pointer.and_then(|p| self.selection.handle_at(p, self.tolerance()));
        let in_sel = self.pointer.is_some_and(|p| self.selection.rect().contains(p));
        let cursor = if self.annotating {
            if in_sel { self.ann.cursor() } else { CursorStyle::Arrow }
        } else if self.is_picking() || self.pointer.is_some_and(|p| self.over_text(p)) {
            CursorStyle::IBeam
        } else {
            cursor_for(held, self.selection.is_dragging())
        };

        let mut root = div()
            .id("overlay")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(gpui::black())
            .cursor(cursor)
            .font_family(".SystemUIFont")
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .child(img(ImageSource::Render(self.image.clone())).absolute().size_full());

        // Dim what is not selected.
        if shown != Rect::of_size(self.frame.size()) {
            root = root.children(self.mask(shown, pal));
        }
        if let Some(marked) = &self.marked {
            root = root.child(
                img(ImageSource::Render(marked.clone()))
                    .absolute()
                    .left(self.pt(shown.x))
                    .top(self.pt(shown.y))
                    .w(self.pt(shown.width))
                    .h(self.pt(shown.height)),
            );
        }
        root = root.children(self.text_marks(pal));
        root = root.child(self.outline(shown, hovered.is_some(), pal));
        if let Some(b) = self.ann.selection_bounds().filter(|_| self.annotating) {
            let s = self.scale();
            root = root.child(
                div()
                    .absolute()
                    .left(px(b.x0 / s - 3.0))
                    .top(px(b.y0 / s - 3.0))
                    .w(px(b.width() / s + 6.0))
                    .h(px(b.height() / s + 6.0))
                    .border_1()
                    .border_dashed()
                    .border_color(pal.accent),
            );
        }
        if !self.selection.is_detecting() || hovered.is_none() {
            root = root.child(self.size_bar(shown, vw, pal, cx));
            if !self.selection.is_dragging() {
                let (x0, x1) = (f32::from(self.pt(shown.x)), f32::from(self.pt(shown.right())));
                let bar = toolbar::left(x0, x1, vw);
                let bottom = f32::from(self.pt(shown.bottom()));
                root = root.child(toolbar::bar(&self.actions, bar, bottom, vh, pal, cx));
                if self.reader.is_some()
                    || !self.selection.is_detecting()
                    || !self.selection.is_whole()
                {
                    root = root.child(self.below(shown, vw, vh, pal, cx));
                }
            }
        }
        if !self.annotating
            && self.reader.is_none()
            && let Some(p) = self.all_formats.or(self.pointer)
        {
            root = root.child(self.mouse_bar(p, vw, vh, pal, cx));
        }
        root
    }
}

impl Overlay {
    fn rect_div(&self, r: Rect) -> Div {
        div()
            .absolute()
            .left(self.pt(r.x))
            .top(self.pt(r.y))
            .w(self.pt(r.width))
            .h(self.pt(r.height))
    }

    fn mask(&self, r: Rect, pal: Palette) -> Vec<Div> {
        let s = self.frame.size();
        [
            Rect::new(0, 0, s.width, r.y),
            Rect::new(0, r.bottom(), s.width, s.height - r.bottom()),
            Rect::new(0, r.y, r.x, r.height),
            Rect::new(r.right(), r.y, s.width - r.right(), r.height),
        ]
        .into_iter()
        .filter(|m| !m.is_empty())
        .map(|m| self.rect_div(m).bg(pal.mask))
        .collect()
    }

    fn outline(&self, r: Rect, window: bool, pal: Palette) -> Div {
        let mut d = self.rect_div(r).border_color(pal.accent);
        d = if window { d.border_2() } else { d.border_1() };
        if !window && !self.selection.is_detecting() && !self.annotating {
            let half = theme::HANDLE / 2.0;
            for h in Handle::RESIZE {
                let a = h.anchor(r);
                d = d.child(
                    div()
                        .absolute()
                        .left(self.pt(a.x - r.x) - px(half + 1.0))
                        .top(self.pt(a.y - r.y) - px(half + 1.0))
                        .size(px(theme::HANDLE))
                        .rounded(px(2.0))
                        .bg(gpui::white())
                        .border_1()
                        .border_color(pal.accent),
                );
            }
        }
        d
    }

    /// As wide as its numbers, over the selection, never off the screen.
    fn size_bar(&self, r: Rect, vw: f32, pal: Palette, cx: &mut Context<Self>) -> Anchored {
        let top = f32::from(self.pt(r.y)) - theme::GAP - theme::BAR;
        // Inside the selection's top when there is no room above.
        let top = if top < 4.0 { f32::from(self.pt(r.y)) + theme::GAP } else { top };
        let (x0, x1) = (f32::from(self.pt(r.x)), f32::from(self.pt(r.right())));
        let (anchor, x) = size_bar_anchor(x0, x1, vw);

        let field = |f: Field, cx: &mut Context<Self>| {
            let editing = self.editing.as_ref().filter(|(e, _)| *e == f);
            let text: SharedString = match editing {
                Some((_, t)) => format!("{t}▏").into(),
                None => f.value(r).to_string().into(),
            };
            div()
                .id(SharedString::from(format!("{f:?}")))
                .px_1()
                .rounded(px(4.0))
                .when(editing.is_some(), |d| d.bg(pal.hover).text_color(pal.text))
                .hover(|d| d.bg(pal.hover))
                .cursor(CursorStyle::IBeam)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.commit_edit();
                        this.start_edit(f);
                        cx.notify();
                    }),
                )
                .child(text)
        };
        let sep = |s: &'static str| div().text_color(pal.subtle).child(s);
        let bar = div()
            .id("size-bar")
            .debug_selector(|| "size-bar".into())
            .h(px(theme::BAR))
            .px_1p5()
            .flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .whitespace_nowrap()
            .rounded(px(theme::RADIUS))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.separator)
            .shadow_md()
            .text_xs()
            .text_color(pal.text)
            .child(field(Field::Left, cx))
            .child(sep(","))
            .child(field(Field::Top, cx))
            .child(sep("  "))
            .child(field(Field::Right, cx))
            .child(sep(","))
            .child(field(Field::Bottom, cx))
            .child(sep("  "))
            .child(field(Field::Width, cx))
            .child(sep("×"))
            .child(field(Field::Height, cx))
            .child(div().debug_selector(|| "ratio".into()).child(self.ratio_button(pal, cx)));
        anchored()
            .anchor(anchor)
            .position(point(px(x), px(top)))
            .snap_to_window_with_margin(px(4.0))
            .child(bar)
    }

    fn ratio_button(&self, pal: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let ratio = self.selection.ratio();
        let label: SharedString = match ratio {
            Some((w, h)) => format!("{w}:{h}").into(),
            None => "Free".into(),
        };
        div()
            .id("ratio")
            .ml_1()
            .px_1()
            .rounded(px(4.0))
            .when(ratio.is_some(), |d| d.text_color(pal.accent))
            .hover(|d| d.bg(pal.hover))
            .cursor(CursorStyle::PointingHand)
            .tooltip(move |_, cx| tip("Aspect ratio (click to change)".into(), pal, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                let i = RATIOS.iter().position(|r| *r == ratio).unwrap_or(0);
                this.selection.set_ratio(RATIOS[(i + 1) % RATIOS.len()]);
                this.mark_changed();
                cx.notify();
            }))
            .child(label)
    }

    /// What goes below the selection (above it, or inside its bottom, when
    /// there is no room): what a plugin read, then the markup bars.
    fn below(&self, r: Rect, vw: f32, vh: f32, pal: Palette, cx: &mut Context<Self>) -> Div {
        let strip = self.reader.as_ref().and_then(|reader| self.strip(reader, pal));
        let bars = !self.selection.is_detecting() || !self.selection.is_whole();
        let width = annotate::bars_width();
        let height = match (strip.is_some(), bars) {
            (true, true) => reader::STRIP + theme::GAP / 2.0 + annotate::BARS_HEIGHT,
            (true, false) => reader::STRIP,
            (false, _) => annotate::BARS_HEIGHT,
        };
        let (top, bottom) = (f32::from(self.pt(r.y)), f32::from(self.pt(r.bottom())));
        let y = if bottom + theme::GAP + height <= vh {
            bottom + theme::GAP
        } else if top - theme::GAP * 2.0 - theme::BAR - height >= 0.0 {
            top - theme::GAP * 2.0 - theme::BAR - height
        } else {
            (bottom - theme::GAP - height).max(4.0)
        };
        let x = f32::from(self.pt(r.x)).clamp(4.0, (vw - width - theme::TOOL - 24.0).max(4.0));
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(theme::GAP / 2.0))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(strip)
            .children(bars.then(|| {
                annotate::bars(
                    &self.ann,
                    pal,
                    cx,
                    |v: &mut Overlay| {
                        v.annotating = true;
                        v.reader = None;
                        v.marked_stale = true;
                        &mut v.ann
                    },
                    |v: &mut Overlay, _, _| {
                        v.annotating = false;
                        v.ann.selected = None;
                    },
                )
            }))
    }

    fn mouse_bar(
        &self,
        p: Point,
        vw: f32,
        vh: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let n = theme::LOUPE_CELLS;
        let cell = theme::LOUPE_CELL;
        let side = n as f32 * cell;
        let color = self.color_at_pointer();
        let sel = self.selection.rect();
        let whole = self.selection.is_whole();

        let mut loupe = div().relative().size(px(side)).overflow_hidden().bg(gpui::black());
        for j in 0..n {
            for i in 0..n {
                let q = Point::new(p.x - n / 2 + i, p.y - n / 2 + j);
                let Some(px_) = self.frame.pixel(q) else { continue };
                let mut c =
                    theme::hex((px_[0] as u32) << 16 | (px_[1] as u32) << 8 | px_[2] as u32, 1.0);
                if !whole && !sel.contains(q) {
                    c.l *= 0.47;
                }
                loupe = loupe.child(
                    div()
                        .absolute()
                        .left(px(i as f32 * cell))
                        .top(px(j as f32 * cell))
                        .size(px(cell))
                        .bg(c),
                );
            }
        }
        let mid = (n / 2) as f32 * cell;
        loupe = loupe.child(
            div()
                .absolute()
                .left(px(mid - 1.0))
                .top(px(mid - 1.0))
                .size(px(cell + 2.0))
                .border_1()
                .border_color(gpui::white()),
        );

        let swatch = |c: Option<Rgb>| -> Hsla {
            c.map_or(pal.hover, |c| {
                theme::hex((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32, 1.0)
            })
        };
        let mut info = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .p_1p5()
            .text_xs()
            .text_color(pal.text)
            .child(div().text_color(pal.subtle).child(format!("{}, {}", p.x, p.y)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .size(px(12.0))
                            .rounded(px(3.0))
                            .bg(swatch(color))
                            .border_1()
                            .border_color(pal.separator),
                    )
                    .child(color.map_or("/".to_string(), |c| Format::Hex.short(c))),
            );
        if self.all_formats.is_some()
            && let Some(c) = color
        {
            for f in Format::ALL {
                let text = f.css(c);
                info = info.child(
                    div()
                        .id(f.label())
                        .px_1()
                        .rounded(px(4.0))
                        .hover(|d| d.bg(pal.hover))
                        .cursor(CursorStyle::PointingHand)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.copy_text(text.clone(), cx)),
                        )
                        .child(f.css(c)),
                );
            }
        } else if let Some(note) = &self.note {
            info = info.child(div().text_color(pal.accent).child(note.clone()));
        }

        // Beside the pointer, flipped near the edges.
        let listing = self.all_formats.is_some();
        let width = if listing { side.max(220.0) } else { side };
        let height = side + if listing { 280.0 } else { 52.0 };
        let (x, y) = (f32::from(self.pt(p.x)), f32::from(self.pt(p.y)));
        let left = if x + 20.0 + width <= vw { x + 20.0 } else { x - 20.0 - width };
        let top = if y + 20.0 + height <= vh { y + 20.0 } else { (y - 20.0 - height).max(4.0) };
        div()
            .id("mouse-bar")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS))
            .overflow_hidden()
            .bg(pal.surface)
            .border_1()
            .border_color(pal.separator)
            .shadow_md()
            .when(listing, |d| d.occlude())
            .child(loupe)
            .child(info)
    }
}

#[cfg(test)]
mod tests;
