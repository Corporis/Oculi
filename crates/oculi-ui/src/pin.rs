//! A pin's window: the image floating above everything, moved by dragging,
//! zoomed by the wheel, marked up in place.

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, Context, CursorStyle, ExternalPaths, FocusHandle, Focusable, ImageSource,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, Render, RenderImage, ScrollDelta, ScrollEvent,
    StatefulInteractiveElement, Styled, StyledImage, Window, WindowAppearance, div, img,
    prelude::FluentBuilder, px,
};
use image::RgbaImage;
use oculi_core::{
    Point, Rect, Selection, Size,
    annot::{Pt, Shape, Tool},
    pin::Pin,
};

use crate::{
    annotate::{self, Annotator},
    ops::{Frame, Ops},
    overlay::render_image,
    theme::{self, Palette},
};

/// What a pin tells the app.
pub enum PinEvent {
    Close,
    Copy(RgbaImage),
    Save(RgbaImage),
    /// To the destination, on purpose.
    Send(RgbaImage),
    /// Right click: the app shows the pin's menu.
    Menu,
    /// ⇧-click: add to or remove from the pins acted on together.
    ToggleSelected,
}

/// What the app tells a pin, from its menu or a batch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinAction {
    Copy,
    Save,
    Send,
    Annotate,
    Crop,
    Uncrop,
    Invert,
    Gray,
    Shadow,
    Passthrough(bool),
    Opacity(i32),
    Zoom100,
    RotateLeft,
    RotateRight,
    FlipHorizontal,
    FlipVertical,
    Thumbnail,
    Close,
}

type OnEvent = Rc<dyn Fn(u64, PinEvent, &mut App)>;

/// How long the zoom percentage stays after the last change.
const HINT: Duration = Duration::from_millis(1200);
/// Wheel pixels per zoom step on a trackpad.
const WHEEL_STEP: f32 = 40.0;

pub struct PinView {
    id: u64,
    pin: Pin,
    source: Arc<RgbaImage>,
    ann: Annotator,
    annotating: bool,
    /// Where the markup bars start, from the window's top.
    bars_top: f32,
    /// Markup moved the pin so its bars fit: where it was, and where it went.
    moved_for_bars: Option<((f32, f32), (f32, f32))>,
    hovered: bool,
    /// Crop mode: a selection over the shown image, in shown pixels.
    cropping: Option<Selection>,
    image: Option<Arc<RenderImage>>,
    stale: bool,
    retired: Vec<Arc<RenderImage>>,
    hint_until: Option<Instant>,
    selected: bool,
    wheel: f32,
    pointer: Option<(f32, f32)>,
    focus: FocusHandle,
    on_event: OnEvent,
}

impl PinView {
    pub fn new(
        id: u64,
        source: RgbaImage,
        shapes: Vec<Shape>,
        scale: f32,
        on_event: impl Fn(u64, PinEvent, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let size = Size::new(source.width() as i32, source.height() as i32);
        Self {
            id,
            pin: Pin::new(size, scale),
            source: Arc::new(source),
            ann: Annotator::with_shapes(shapes),
            annotating: false,
            bars_top: 0.0,
            moved_for_bars: None,
            hovered: false,
            cropping: None,
            image: None,
            stale: true,
            retired: Vec::new(),
            hint_until: None,
            selected: false,
            wheel: 0.0,
            pointer: None,
            focus: cx.focus_handle(),
            on_event: Rc::new(on_event),
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn pin(&self) -> &Pin {
        &self.pin
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    pub fn set_selected(&mut self, on: bool, cx: &mut Context<Self>) {
        self.selected = on;
        cx.notify();
    }

    /// The window's size for what is shown now.
    pub fn window_size(&self) -> (f32, f32) {
        let (w, h) = self.pin.size();
        if self.annotating {
            (w.max(annotate::bars_width()), h.max(self.bars_top + annotate::BARS_HEIGHT))
        } else {
            (w, h)
        }
    }

    /// The pixels copy and save write: everything shown, at full resolution.
    pub fn export(&self) -> RgbaImage {
        oculi_render::flatten(
            &self.source,
            self.pin.crop,
            self.pin.filter,
            self.ann.doc.shapes(),
            self.pin.orientation,
        )
    }

    fn emit(&self, event: PinEvent, cx: &mut Context<Self>) {
        let (f, id) = (self.on_event.clone(), self.id);
        cx.defer(move |cx| f(id, event, cx));
    }

    fn redraw(&mut self, cx: &mut Context<Self>) {
        self.stale = true;
        cx.notify();
    }

    /// Resize the window to what is shown, moving its origin by `shift`.
    fn fit(&mut self, shift: (f32, f32), window: &mut Window, cx: &App) {
        let Some(ops) = Ops::get(cx) else { return };
        let Some([x, y, _, _]) = ops.frame(window) else { return };
        let at = (x + shift.0, y + shift.1);
        if self.annotating {
            let h = self.pin.size().1;
            self.bars_top = match ops.screen(window) {
                Some(screen) => bars_top(at.1, h, screen),
                None => h + theme::GAP,
            };
        }
        let (w, h) = self.window_size();
        let frame: Frame = [at.0, at.1, w, h];
        ops.set_frame(window, frame);
    }

    /// Start or leave markup. A pin near a screen edge moves just enough
    /// for its bars to show, and goes back afterwards unless it was moved.
    fn toggle_markup(&mut self, window: &mut Window, cx: &App) {
        self.pin.thumbnail = false;
        self.cropping = None;
        self.annotating = !self.annotating;
        let frame = Ops::get(cx).and_then(|o| Some((o.frame(window)?, o.screen(window)?)));
        let mut shift = (0.0, 0.0);
        if self.annotating {
            self.moved_for_bars = None;
            if let Some(([x, y, _, _], screen)) = frame {
                shift = shift_for_bars((x, y), self.pin.size(), screen);
                if shift != (0.0, 0.0) {
                    self.moved_for_bars = Some(((x, y), (x + shift.0, y + shift.1)));
                }
            }
        } else {
            self.ann.settle();
            self.ann.selected = None;
            if let (Some((from, to)), Some(([x, y, _, _], _))) = (self.moved_for_bars.take(), frame)
                && (x - to.0).abs() < 1.0
                && (y - to.1).abs() < 1.0
            {
                shift = (from.0 - x, from.1 - y);
            }
        }
        self.fit(shift, window, cx);
    }

    fn show_hint(&mut self, cx: &mut Context<Self>) {
        self.hint_until = Some(Instant::now() + HINT);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HINT + Duration::from_millis(50)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub fn act(&mut self, action: PinAction, window: &mut Window, cx: &mut Context<Self>) {
        let ops = Ops::get(cx);
        match action {
            PinAction::Copy => self.emit(PinEvent::Copy(self.export()), cx),
            PinAction::Save => self.emit(PinEvent::Save(self.export()), cx),
            PinAction::Send => self.emit(PinEvent::Send(self.export()), cx),
            PinAction::Close => self.emit(PinEvent::Close, cx),
            PinAction::Annotate => self.toggle_markup(window, cx),
            PinAction::Crop => {
                self.annotating = false;
                self.pin.thumbnail = false;
                let c = self.pin.content();
                let (w, h) = self.pin.orientation.size(c.width as f32, c.height as f32);
                self.cropping = Some(Selection::new(Size::new(w as i32, h as i32)));
                self.fit((0.0, 0.0), window, cx);
            }
            PinAction::Uncrop => {
                self.pin.crop = None;
                self.cropping = None;
                self.fit((0.0, 0.0), window, cx);
            }
            PinAction::Invert => self.pin.filter.invert = !self.pin.filter.invert,
            PinAction::Gray => self.pin.filter.gray = !self.pin.filter.gray,
            PinAction::Shadow => {
                self.pin.look.shadow = !self.pin.look.shadow;
                if let Some(ops) = ops {
                    ops.set_shadow(window, self.pin.look.shadow);
                }
            }
            PinAction::Passthrough(on) => {
                self.pin.passthrough = on;
                if let Some(ops) = ops {
                    ops.set_passthrough(window, on);
                }
            }
            PinAction::Opacity(steps) => {
                self.pin.change_opacity(steps);
                self.show_hint(cx);
            }
            PinAction::Zoom100 => {
                let (w, h) = self.pin.size();
                let shift = self.pin.reset_zoom((w / 2.0, h / 2.0));
                self.fit(shift, window, cx);
                self.show_hint(cx);
            }
            PinAction::RotateLeft
            | PinAction::RotateRight
            | PinAction::FlipHorizontal
            | PinAction::FlipVertical => {
                let o = &mut self.pin.orientation;
                match action {
                    PinAction::RotateLeft => o.rotate_left(),
                    PinAction::RotateRight => o.rotate_right(),
                    PinAction::FlipHorizontal => o.flip_horizontal(),
                    _ => o.flip_vertical(),
                }
                self.fit((0.0, 0.0), window, cx);
            }
            PinAction::Thumbnail => {
                self.annotating = false;
                self.cropping = None;
                self.pin.thumbnail = !self.pin.thumbnail;
                self.fit((0.0, 0.0), window, cx);
            }
        }
        self.redraw(cx);
    }

    fn zoom(
        &mut self,
        steps: i32,
        cursor: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pin.thumbnail || steps == 0 {
            return;
        }
        let shift = self.pin.zoom_about(steps, cursor);
        self.fit(shift, window, cx);
        self.show_hint(cx);
        cx.notify();
    }

    fn in_image(&self, p: (f32, f32)) -> bool {
        let (w, h) = self.pin.size();
        p.0 >= 0.0 && p.1 >= 0.0 && p.0 < w && p.1 < h
    }

    /// Source pixels per window point, for pick tolerance.
    fn px_per_point(&self) -> f32 {
        self.pin.scale / self.pin.zoom
    }

    fn shown_px(&self, p: (f32, f32)) -> Point {
        let k = self.px_per_point();
        Point::new((p.0 * k).round() as i32, (p.1 * k).round() as i32)
    }

    fn apply_crop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sel) = self.cropping.take() else { return };
        let r = sel.rect();
        if !r.is_empty() {
            let c = self.pin.content();
            let (w, h) = (c.width as f32, c.height as f32);
            let o = self.pin.orientation;
            let a = o.inverse(Pt::new(r.x as f32, r.y as f32), w, h);
            let b = o.inverse(Pt::new(r.right() as f32, r.bottom() as f32), w, h);
            let source = Rect::from_corners(
                Point::new(a.x.round() as i32 + c.x, a.y.round() as i32 + c.y),
                Point::new(b.x.round() as i32 + c.x, b.y.round() as i32 + c.y),
            );
            self.pin.crop_to(source);
        }
        self.fit((0.0, 0.0), window, cx);
        self.redraw(cx);
    }

    // Events.

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let p = (f32::from(e.position.x), f32::from(e.position.y));
        window.focus(&self.focus, cx);
        let q = self.shown_px(p);
        if let Some(sel) = self.cropping.as_mut() {
            sel.pointer_down(q, 6);
            cx.notify();
            return;
        }
        if self.annotating && self.in_image(p) {
            let slop = 4.0 * self.px_per_point();
            self.ann.down(self.pin.to_source(p), slop);
            self.redraw(cx);
            return;
        }
        if e.click_count >= 2 {
            self.act(PinAction::Thumbnail, window, cx);
            return;
        }
        if e.modifiers.shift {
            self.emit(PinEvent::ToggleSelected, cx);
            return;
        }
        if !self.annotating || !self.in_image(p) {
            window.start_window_move();
        }
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let p = (f32::from(e.position.x), f32::from(e.position.y));
        self.pointer = Some(p);
        if e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let q = self.shown_px(p);
        if let Some(sel) = self.cropping.as_mut() {
            sel.pointer_move(q);
            cx.notify();
        } else if self.annotating && self.ann.is_drawing() {
            self.ann.moved(self.pin.to_source(p));
            self.redraw(cx);
        }
    }

    fn mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let p = (f32::from(e.position.x), f32::from(e.position.y));
        let q = self.shown_px(p);
        if let Some(sel) = self.cropping.as_mut() {
            sel.pointer_up(q, None);
            cx.notify();
        } else if self.annotating && self.ann.is_drawing() {
            self.ann.up(self.pin.to_source(p));
            self.redraw(cx);
        }
    }

    fn right_down(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.emit(PinEvent::Menu, cx);
    }

    fn scroll(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let dy = match e.delta {
            ScrollDelta::Lines(d) => d.y * WHEEL_STEP,
            ScrollDelta::Pixels(d) => f32::from(d.y),
        };
        self.wheel += dy;
        let steps = (self.wheel / WHEEL_STEP).trunc() as i32;
        if steps == 0 {
            return;
        }
        self.wheel -= steps as f32 * WHEEL_STEP;
        if e.modifiers.control {
            self.pin.change_opacity(steps);
            self.show_hint(cx);
            cx.notify();
        } else {
            let p = (f32::from(e.position.x), f32::from(e.position.y));
            self.zoom(steps, p, window, cx);
        }
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        if self.cropping.is_some() {
            match key {
                "escape" => self.cropping = None,
                "enter" => self.apply_crop(window, cx),
                _ => return,
            }
            self.fit((0.0, 0.0), window, cx);
            cx.notify();
            return;
        }
        if self.annotating {
            if self.ann.key(key, k.key_char.as_deref(), m) {
                self.redraw(cx);
                return;
            }
            if key == "escape" || (key == "space" && !self.ann.typing()) {
                self.act(PinAction::Annotate, window, cx);
                return;
            }
        }
        // A tool's key starts markup with it, as in the capture.
        if !self.annotating
            && !m.platform
            && !m.control
            && !m.alt
            && let Some(tool) = Tool::from_key(key)
        {
            self.ann.set_tool(tool);
            self.act(PinAction::Annotate, window, cx);
            return;
        }
        let action = match (key, m.platform, m.control) {
            ("escape", false, _) | ("w", true, _) => PinAction::Close,
            ("c", true, _) => PinAction::Copy,
            ("s", true, _) => PinAction::Save,
            ("d", true, _) if crate::can_send(cx) => PinAction::Send,
            ("space", false, _) => PinAction::Annotate,
            ("1", false, _) => PinAction::RotateLeft,
            ("2", false, _) => PinAction::RotateRight,
            ("3", false, _) => PinAction::FlipHorizontal,
            ("4", false, _) => PinAction::FlipVertical,
            ("0", false, _) => PinAction::Zoom100,
            ("=" | "+", false, true) => PinAction::Opacity(1),
            ("-", false, true) => PinAction::Opacity(-1),
            ("=" | "+" | "-", false, false) => {
                let (w, h) = self.pin.size();
                let steps = if key == "-" { -1 } else { 1 };
                self.zoom(steps, (w / 2.0, h / 2.0), window, cx);
                return;
            }
            _ => return,
        };
        self.act(action, window, cx);
    }

    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let Some(image) = paths.paths().iter().find_map(|p| image::open(p).ok()) else { return };
        let image = image.to_rgba8();
        let size = Size::new(image.width() as i32, image.height() as i32);
        // A dropped file is shown at one pixel per point.
        let mut pin = Pin::new(size, 1.0);
        pin.look = self.pin.look;
        pin.opacity = self.pin.opacity;
        self.pin = pin;
        self.source = Arc::new(image);
        self.ann = Annotator::default();
        self.annotating = false;
        self.cropping = None;
        self.fit((0.0, 0.0), window, cx);
        self.redraw(cx);
    }
}

/// Room the hover bar's buttons need besides the buttons, and its markup
/// button alone.
const HOVER_BAR: f32 = 32.0;
const HOVER_BUTTON: (f32, f32) = (theme::TOOL + 22.0, theme::TOOL + 22.0);

impl PinView {
    /// Under the pointer, a pin offers markup, copy, save and close in its
    /// top right corner; a small one only markup, a tiny one nothing.
    fn hover_bar(&self, pal: Palette, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (w, h) = self.pin.size();
        if !self.hovered
            || self.annotating
            || self.cropping.is_some()
            || self.pin.thumbnail
            || w < HOVER_BUTTON.0
            || h < HOVER_BUTTON.1
        {
            return None;
        }
        let mut all = vec![
            ("icons/t-pen.svg", "Mark up  Space", PinAction::Annotate),
            ("icons/copy.svg", "Copy  ⌘C", PinAction::Copy),
            ("icons/save.svg", "Save  ⌘S", PinAction::Save),
            ("icons/close.svg", "Close  Esc", PinAction::Close),
        ];
        if crate::can_send(cx) {
            all.insert(3, ("icons/bookmark.svg", "Save to Cerebri  ⌘D", PinAction::Send));
        }
        let shown = if w >= all.len() as f32 * theme::TOOL + HOVER_BAR { all.len() } else { 1 };
        let buttons = all.into_iter().take(shown).map(|(icon, label, action)| {
            annotate::icon_button(format!("hover-{icon}"), icon, label, false, true, pal).on_click(
                cx.listener(move |v, _, window, cx| {
                    window.focus(&v.focus, cx);
                    v.act(action, window, cx);
                }),
            )
        });
        Some(
            annotate::bar(pal)
                .absolute()
                .top(px(6.0))
                .left(px(w - 6.0 - (shown as f32 * (theme::TOOL + 2.0) + 8.0)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(buttons),
        )
    }
}

/// Where the bars start for a pin `h` tall at `y`: below it, or over its
/// visible bottom when the screen ends first.
fn bars_top(y: f32, h: f32, [_, sy, _, sh]: Frame) -> f32 {
    let bottom = sy + sh - y;
    if h + theme::GAP + annotate::BARS_HEIGHT <= bottom {
        h + theme::GAP
    } else {
        (h.min(bottom) - theme::GAP - annotate::BARS_HEIGHT).max(0.0)
    }
}

/// How far to move a pin so that it and its bars are on the screen; an
/// axis that cannot fit stays.
fn shift_for_bars(at: (f32, f32), (w, h): (f32, f32), [sx, sy, sw, sh]: Frame) -> (f32, f32) {
    let axis = |at: f32, len: f32, from: f32, span: f32| {
        if len > span { 0.0 } else { at.clamp(from, from + span - len) - at }
    };
    let with_bars = h + theme::GAP + annotate::BARS_HEIGHT;
    let tall = if with_bars <= sh { with_bars } else { h };
    (axis(at.0, w.max(annotate::bars_width()), sx, sw), axis(at.1, tall, sy, sh))
}

impl Focusable for PinView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PinView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.stale || self.image.is_none() {
            let flat = oculi_render::flatten(
                &self.source,
                self.pin.crop,
                self.pin.filter,
                self.ann.doc.visible(),
                self.pin.orientation,
            );
            if let Some(old) = self.image.replace(Arc::new(render_image(&flat))) {
                self.retired.push(old);
            }
            self.stale = false;
        }
        for old in self.retired.drain(..) {
            let _ = window.drop_image(old);
        }
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let pal = Palette::new(dark);
        let (w, h) = self.pin.size();
        let image = self.image.clone().expect("rendered above");

        let mut picture =
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(w))
                .h(px(h))
                .overflow_hidden()
                .opacity(self.pin.opacity)
                .when(self.pin.look.radius > 0.0 || self.pin.thumbnail, |d| {
                    d.rounded(px(if self.pin.thumbnail { 8.0 } else { self.pin.look.radius }))
                })
                .child(img(ImageSource::Render(image)).size_full().object_fit(
                    if self.pin.thumbnail { ObjectFit::Cover } else { ObjectFit::Fill },
                ));
        if self.selected {
            picture = picture.child(div().absolute().inset_0().border_2().border_color(pal.accent));
        }
        // The picked shape's outline.
        if self.annotating
            && let Some(b) = self.ann.selection_bounds()
        {
            let a = self.pin.from_source(Pt::new(b.x0, b.y0));
            let c = self.pin.from_source(Pt::new(b.x1, b.y1));
            let (x0, y0, x1, y1) = (a.0.min(c.0), a.1.min(c.1), a.0.max(c.0), a.1.max(c.1));
            picture = picture.child(
                div()
                    .absolute()
                    .left(px(x0 - 3.0))
                    .top(px(y0 - 3.0))
                    .w(px(x1 - x0 + 6.0))
                    .h(px(y1 - y0 + 6.0))
                    .border_1()
                    .border_dashed()
                    .border_color(pal.accent),
            );
        }
        if let Some(sel) = &self.cropping {
            picture = picture.children(crop_marks(sel, self.px_per_point(), pal));
        }
        if self.hint_until.is_some_and(|t| Instant::now() < t) {
            let text = format!(
                "{:.0}%  ·  Opacity {:.0}%",
                self.pin.zoom * 100.0,
                self.pin.opacity * 100.0
            );
            picture = picture.child(
                div()
                    .absolute()
                    .right(px(6.0))
                    .bottom(px(6.0))
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::CONTROL_RADIUS))
                    .bg(pal.surface)
                    .text_xs()
                    .text_color(pal.text)
                    .child(text),
            );
        }

        let cursor = if self.cropping.is_some() {
            CursorStyle::Crosshair
        } else if self.annotating && self.pointer.is_some_and(|p| self.in_image(p)) {
            self.ann.cursor()
        } else {
            CursorStyle::Arrow
        };

        div()
            .id("pin")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .cursor(cursor)
            .font_family(".SystemUIFont")
            .on_hover(cx.listener(|v, on: &bool, _, cx| {
                v.hovered = *on;
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .on_drop(cx.listener(Self::dropped))
            .child(picture)
            .children(self.hover_bar(pal, cx))
            .when(self.annotating, |d| {
                let bars = annotate::bars(
                    &self.ann,
                    pal,
                    cx,
                    |v: &mut PinView| {
                        v.stale = true;
                        &mut v.ann
                    },
                    |v: &mut PinView, window, cx| v.act(PinAction::Annotate, window, cx),
                );
                let over = self.bars_top < h;
                d.child(div().absolute().left_0().top(px(self.bars_top)).child(bars).when(
                    over,
                    |d| {
                        // Over the image, a press between buttons must not draw.
                        d.occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    },
                ))
            })
    }
}

/// Dim outside the crop and outline it.
fn crop_marks(sel: &Selection, px_per_point: f32, pal: Palette) -> Vec<gpui::Div> {
    let r = sel.rect();
    let s = sel.bounds();
    let pt = |v: i32| px(v as f32 / px_per_point);
    let block =
        |x: i32, y: i32, w: i32, h: i32| div().absolute().left(pt(x)).top(pt(y)).w(pt(w)).h(pt(h));
    let mut v: Vec<gpui::Div> = [
        (0, 0, s.width, r.y),
        (0, r.bottom(), s.width, s.height - r.bottom()),
        (0, r.y, r.x, r.height),
        (r.right(), r.y, s.width - r.right(), r.height),
    ]
    .into_iter()
    .filter(|(_, _, w, h)| *w > 0 && *h > 0)
    .map(|(x, y, w, h)| block(x, y, w, h).bg(pal.mask))
    .collect();
    v.push(block(r.x, r.y, r.width, r.height).border_1().border_color(pal.accent));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Frame = [0.0, 0.0, 1440.0, 900.0];

    #[test]
    fn bars_sit_below_a_pin_with_room() {
        assert_eq!(shift_for_bars((100.0, 100.0), (300.0, 200.0), SCREEN), (0.0, 0.0));
        assert_eq!(bars_top(100.0, 200.0, SCREEN), 200.0 + theme::GAP);
    }

    #[test]
    fn a_pin_in_the_corner_moves_until_its_bars_show() {
        let (dx, dy) = shift_for_bars((1300.0, 750.0), (100.0, 100.0), SCREEN);
        assert!(dx < 0.0 && dy < 0.0);
        let top = bars_top(750.0 + dy, 100.0, SCREEN);
        assert_eq!(top, 100.0 + theme::GAP);
        assert!(750.0 + dy + top + annotate::BARS_HEIGHT <= 900.01);
    }

    #[test]
    fn a_full_screen_pin_stays_and_has_its_bars_inside() {
        assert_eq!(shift_for_bars((0.0, 0.0), (1440.0, 900.0), SCREEN), (0.0, 0.0));
        let top = bars_top(0.0, 900.0, SCREEN);
        assert!(top > 0.0 && top + annotate::BARS_HEIGHT <= 900.0);
    }

    #[test]
    fn a_display_left_of_the_primary_keeps_its_pins() {
        let left = [-1440.0, 0.0, 1440.0, 900.0];
        let (dx, _) = shift_for_bars((-120.0, 100.0), (100.0, 100.0), left);
        assert!(dx < 0.0);
    }
}
