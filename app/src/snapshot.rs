//! Oculi drawn off screen to PNGs, for agents to look at and for the README:
//! `cargo run -p oculi --features snapshot -- --snapshot <dir>`, or all of it
//! with `python3 scripts/readme_media.py`.
//!
//! A sample page, drawn here with GPUI, stands for the frozen screen: nothing
//! on this Mac is captured or read. Over it the capture overlay is driven by
//! the same mouse and key events a person makes: a selection being drawn (one
//! PNG a step, for a GIF), its tool bar, markup, the page's text read by the
//! real recogniser; then a pin, and Settings. On the main thread, as the Mac
//! platform must be, so not a test.

use std::{error::Error, path::Path, rc::Rc, sync::Arc};

use gpui::{
    AnyWindowHandle, App, AppContext, Context, HeadlessAppContext, IntoElement, KeyDownEvent,
    Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PlatformInput, Render, Styled, Task, Window, WindowHandle, div, linear_color_stop,
    linear_gradient, point, px, rgb, size,
};
use image::RgbaImage;
use oculi_capture::{Frame, WindowArea};
use oculi_core::Rect;
use oculi_plugin::{Model, Models, Output, Plugin};
use oculi_ui::{
    Host, ModelState, Ops, Overlay, PinView, PluginAction, SETTINGS_SIZE, Settings, SettingsInfo,
    WindowOps,
};

use crate::builtins;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The sample screen, in points; the headless window draws two pixels a point.
const SCREEN: (f32, f32) = (1280.0, 800.0);
/// The sample browser window on it: left, top, width, height in points.
const PAGE: [f32; 4] = [140.0, 70.0, 1000.0, 660.0];
/// The figure and the text column on the page, in points of the screen.
const FIGURE: [f32; 4] = [680.0, 268.0, 410.0, 300.0];
const TEXT: [f32; 4] = [188.0, 268.0, 448.0, 300.0];
const TITLE: &str = "Ion transport in polymer electrolytes";
const STEPS: usize = 8;

pub fn draw(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let platform = gpui_platform::current_platform(true);
    let mut cx = HeadlessAppContext::with_platform(
        platform.text_system(),
        Arc::new(oculi_ui::Assets),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| cx.set_global(Ops(Rc::new(Still))));
    let host: Rc<dyn Host> = Rc::new(InProcess::new());

    let page = open(&mut cx, SCREEN, |_, cx| cx.new(|_| Page))?;
    let screen = capture(&mut cx, page.into())?;
    close(&mut cx, page.into());
    let scale = screen.width() as f32 / SCREEN.0;
    screen.save(out.join("screen.png"))?;
    let frame = Arc::new(sample_frame(screen, scale));

    // Drawing a selection around the figure, a step at a time.
    let overlay = overlay(&mut cx, &frame, &host)?;
    let (from, to) = corners(FIGURE, 14.0);
    mouse(&mut cx, overlay, Mouse::Move, from);
    mouse(&mut cx, overlay, Mouse::Down, from);
    for step in 1..=STEPS {
        let t = step as f32 / STEPS as f32;
        let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        mouse(&mut cx, overlay, Mouse::Drag, at);
        capture(&mut cx, overlay)?.save(out.join(format!("select-{step:02}.png")))?;
    }
    mouse(&mut cx, overlay, Mouse::Up, to);
    capture(&mut cx, overlay)?.save(out.join("capture.png"))?;

    // Markup: a rectangle round the tallest bar (the fourth: 18 pt in, 60 pt
    // apart, 42 pt wide) and an arrow to it.
    let bar = FIGURE[0] + 18.0 + 3.0 * 60.0 + 21.0;
    key(&mut cx, overlay, "r");
    drag(&mut cx, overlay, (bar - 34.0, FIGURE[1] + 34.0), (bar + 34.0, FIGURE[1] + 232.0));
    key(&mut cx, overlay, "a");
    drag(&mut cx, overlay, (FIGURE[0] + 70.0, FIGURE[1] + 60.0), (bar - 40.0, FIGURE[1] + 70.0));
    capture(&mut cx, overlay)?.save(out.join("markup.png"))?;
    close(&mut cx, overlay);

    // The text column, read: the plugin's shortcut.
    let overlay = overlay_window(&mut cx, &frame, &host)?;
    let (from, to) = corners(TEXT, 12.0);
    drag(&mut cx, overlay, from, to);
    key(&mut cx, overlay, "o");
    capture(&mut cx, overlay)?.save(out.join("text.png"))?;
    close(&mut cx, overlay);

    // The figure, pinned.
    let figure = crop(&frame, FIGURE, 14.0, scale);
    let pin = open(
        &mut cx,
        (figure.width() as f32 / scale, figure.height() as f32 / scale),
        move |_, cx| cx.new(|cx| PinView::new(1, figure, Vec::new(), scale, |_, _, _| {}, cx)),
    )?;
    capture(&mut cx, pin.into())?.save(out.join("pin.png"))?;
    close(&mut cx, pin.into());

    let info = SettingsInfo {
        version: env!("CARGO_PKG_VERSION"),
        logo: Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            include_bytes!("../assets/AppIcon.icon/Assets/mark.png").to_vec(),
        )),
        shortcuts: ["⌥C", "⌥⇧V", "⌥H"].map(String::from),
        change_shortcut: |_, _, _| unreachable!(),
        accent: None,
        reduce_transparency: true,
        can_capture: || true,
        open_capture_settings: || {},
        addresses: || ("Allowed for Safari".into(), false),
        open_address_settings: || {},
    };
    let settings = open(&mut cx, SETTINGS_SIZE, move |window, cx| {
        cx.new(|cx| Settings::new(host, info, window, cx))
    })?;
    capture(&mut cx, settings.into())?.save(out.join("settings.png"))?;
    close(&mut cx, settings.into());

    println!("snapshots in {}", out.display());
    Ok(())
}

fn sample_frame(image: RgbaImage, scale: f32) -> Frame {
    let px = |v: f32| (v * scale).round() as i32;
    Frame {
        display_id: 1,
        origin: (0, 0),
        points: (SCREEN.0 as u32, SCREEN.1 as u32),
        scale,
        image,
        windows: vec![WindowArea {
            rect: Rect::new(px(PAGE[0]), px(PAGE[1]), px(PAGE[2]), px(PAGE[3])),
            place: Rect::new(PAGE[0] as i32, PAGE[1] as i32, PAGE[2] as i32, PAGE[3] as i32),
            app: "Safari".into(),
            title: TITLE.into(),
        }],
    }
}

fn corners(area: [f32; 4], margin: f32) -> ((f32, f32), (f32, f32)) {
    ((area[0] - margin, area[1] - margin), (area[0] + area[2] + margin, area[1] + area[3] + margin))
}

fn crop(frame: &Frame, area: [f32; 4], margin: f32, scale: f32) -> RgbaImage {
    let ((x0, y0), (x1, y1)) = corners(area, margin);
    let px = |v: f32| (v * scale).round() as i32;
    frame.crop(Rect::new(px(x0), px(y0), px(x1 - x0), px(y1 - y0)))
}

fn open<V: Render + 'static>(
    cx: &mut HeadlessAppContext,
    (width, height): (f32, f32),
    build: impl FnOnce(&mut Window, &mut App) -> gpui::Entity<V>,
) -> Result<WindowHandle<V>> {
    Ok(cx.open_window(size(px(width), px(height)), build)?)
}

fn overlay(
    cx: &mut HeadlessAppContext,
    frame: &Arc<Frame>,
    host: &Rc<dyn Host>,
) -> Result<AnyWindowHandle> {
    overlay_window(cx, frame, host)
}

fn overlay_window(
    cx: &mut HeadlessAppContext,
    frame: &Arc<Frame>,
    host: &Rc<dyn Host>,
) -> Result<AnyWindowHandle> {
    let (frame, host) = (frame.clone(), host.clone());
    let window = open(cx, SCREEN, move |window, cx| {
        let view = cx.new(|cx| Overlay::new(frame, host, |_, _, _| {}, cx));
        window.focus(&view.read(cx).focus_handle(), cx);
        view
    })?;
    cx.run_until_parked();
    Ok(window.into())
}

fn capture(cx: &mut HeadlessAppContext, window: AnyWindowHandle) -> Result<RgbaImage> {
    // A few passes, so that text, images and layout settle.
    for _ in 0..3 {
        cx.run_until_parked();
        let _ = cx.update_window(window, |_, window, _| window.refresh());
    }
    Ok(cx.capture_screenshot(window)?)
}

fn close(cx: &mut HeadlessAppContext, window: AnyWindowHandle) {
    let _ = cx.update_window(window, |_, window, _| window.remove_window());
}

enum Mouse {
    Move,
    Down,
    Drag,
    Up,
}

fn mouse(cx: &mut HeadlessAppContext, window: AnyWindowHandle, kind: Mouse, (x, y): (f32, f32)) {
    let position = point(px(x), px(y));
    let modifiers = Modifiers::default();
    let button = MouseButton::Left;
    let event = match kind {
        Mouse::Move => {
            PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers })
        }
        Mouse::Drag => PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: Some(button),
            modifiers,
        }),
        Mouse::Down => PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        Mouse::Up => {
            PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: 1 })
        }
    };
    let _ = cx.update_window(window, |_, window, cx| window.dispatch_event(event, cx));
    cx.run_until_parked();
}

fn drag(cx: &mut HeadlessAppContext, window: AnyWindowHandle, from: (f32, f32), to: (f32, f32)) {
    mouse(cx, window, Mouse::Move, from);
    mouse(cx, window, Mouse::Down, from);
    mouse(cx, window, Mouse::Drag, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
    mouse(cx, window, Mouse::Drag, to);
    mouse(cx, window, Mouse::Up, to);
}

fn key(cx: &mut HeadlessAppContext, window: AnyWindowHandle, key: &'static str) {
    let Ok(keystroke) = Keystroke::parse(key) else { return };
    let event = PlatformInput::KeyDown(KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    });
    let _ = cx.update_window(window, |_, window, cx| window.dispatch_event(event, cx));
    cx.run_until_parked();
}

/// The plugins Oculi is built with, run in this process, so that a snapshot
/// shows what they really make of the sample page.
struct InProcess {
    plugins: Vec<Box<dyn Plugin>>,
    models: Models,
}

impl InProcess {
    fn new() -> Self {
        Self { plugins: builtins::plugins(), models: crate::plugins::models() }
    }
}

impl Host for InProcess {
    fn actions(&self) -> Vec<PluginAction> {
        self.plugins
            .iter()
            .flat_map(|p| p.actions().iter().map(|action| PluginAction { plugin: p.id(), action }))
            .collect()
    }

    fn run(
        &self,
        action: PluginAction,
        image: RgbaImage,
        _: &mut App,
    ) -> Task<std::result::Result<Output, String>> {
        let answer = self
            .plugins
            .iter()
            .find(|p| p.id() == action.plugin)
            .ok_or_else(|| "no such plugin".to_string())
            .and_then(|p| p.run(action.action.id, &image, &self.models).map_err(|e| e.to_string()));
        Task::ready(answer)
    }

    fn preparing(&self) -> bool {
        false
    }

    fn model(&self, _: &'static Model) -> ModelState {
        ModelState::Absent
    }

    fn download(&self, _: &'static Model, _: &mut App) {}
    fn cancel(&self, _: &'static Model) {}
    fn delete(&self, _: &'static Model) {}
}

/// Window operations for windows that are not on any screen.
struct Still;

impl WindowOps for Still {
    fn frame(&self, window: &Window) -> Option<[f32; 4]> {
        let s = window.viewport_size();
        Some([0.0, 0.0, f32::from(s.width), f32::from(s.height)])
    }
    fn set_frame(&self, _: &Window, _: [f32; 4]) {}
    fn screen(&self, _: &Window) -> Option<[f32; 4]> {
        Some([0.0, 0.0, SCREEN.0, SCREEN.1])
    }
    fn set_passthrough(&self, _: &Window, _: bool) {}
    fn set_shadow(&self, _: &Window, _: bool) {}
}

/// The sample screen: a wallpaper and a journal article in a browser window.
struct Page;

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let [left, top, width, height] = PAGE;
        let text = |size: f32, color: u32| div().text_size(px(size)).text_color(rgb(color));
        let paragraph = |s: &'static str| text(15.0, 0x2b2f36).line_height(px(23.0)).child(s);
        let bars: [(f32, u32); 6] = [
            (0.22, 0x7fd6f5),
            (0.34, 0x8fb5ff),
            (0.47, 0xa58cff),
            (0.88, 0xf17bb4),
            (0.61, 0xff9e6b),
            (0.40, 0xffc36b),
        ];
        let plot_height = 200.0;
        let chart = div()
            .absolute()
            .left(px(FIGURE[0] - left))
            .top(px(FIGURE[1] - top))
            .w(px(FIGURE[2]))
            .h(px(FIGURE[3]))
            .flex()
            .flex_col()
            .gap_2()
            .child(text(13.0, 0x5b6170).child("Figure 2. Conductivity at 298 K"))
            .child(
                div()
                    .h(px(plot_height))
                    .border_l_1()
                    .border_b_1()
                    .border_color(rgb(0xb8bdc7))
                    .flex()
                    .items_end()
                    .gap(px(18.0))
                    .px(px(18.0))
                    .children(bars.iter().map(|&(share, color)| {
                        div().w(px(42.0)).h(px(plot_height * share)).rounded_t(px(6.0)).bg(rgb(color))
                    })),
            )
            .child(
                text(12.0, 0x5b6170)
                    .line_height(px(18.0))
                    .child("Salt concentration rises from left to right; the fourth salt loosens chain contacts most."),
            );
        let column = div()
            .absolute()
            .left(px(TEXT[0] - left))
            .top(px(TEXT[1] - top))
            .w(px(TEXT[2]))
            .flex()
            .flex_col()
            .gap_4()
            .child(paragraph(
                "Polymer electrolytes promise safer batteries, but ions move slowly through them. \
                 We follow lithium ions through poly(ethylene oxide) and find that most of the \
                 conductivity comes from short hops between neighbouring chains.",
            ))
            .child(paragraph(
                "Salts that loosen those contacts raise the conductivity tenfold at room \
                 temperature, without making the film softer.",
            ));
        let window = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .rounded(px(12.0))
            .bg(rgb(0xffffff))
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .h(px(44.0))
                    .bg(rgb(0xf3f4f6))
                    .border_b_1()
                    .border_color(rgb(0xe2e4e8))
                    .flex()
                    .items_center()
                    .px(px(16.0))
                    .gap_2()
                    .children(
                        [0xff5f57, 0xfebc2e, 0x28c840]
                            .map(|c| div().size(px(12.0)).rounded_full().bg(rgb(c))),
                    )
                    .child(
                        div().flex_1().flex().justify_center().child(
                            div()
                                .w(px(420.0))
                                .h(px(26.0))
                                .rounded(px(7.0))
                                .bg(rgb(0xe6e8ec))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    text(13.0, 0x4a505c)
                                        .child("pubs.example.org/doi/10.5555/ion-transport"),
                                ),
                        ),
                    ),
            )
            .child(
                div()
                    .px(px(48.0))
                    .pt(px(34.0))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(text(11.0, 0x8a909c).child("JOURNAL OF EXAMPLE CHEMISTRY · ARTICLE"))
                    .child(
                        text(30.0, 0x14171c).font_weight(gpui::FontWeight::SEMIBOLD).child(TITLE),
                    )
                    .child(
                        text(14.0, 0x5b6170).child("A. Lee, M. Chen and R. Okafor · 12 June 2026"),
                    ),
            )
            .child(column)
            .child(chart);
        div()
            .size_full()
            .bg(linear_gradient(
                135.0,
                linear_color_stop(rgb(0x9fd8f7), 0.0),
                linear_color_stop(rgb(0xd7b9ff), 1.0),
            ))
            .child(window)
    }
}
