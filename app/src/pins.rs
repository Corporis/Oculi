//! Every pin, and what acts on several at once: the clipboard pin (⌥V),
//! hide and show all (⌥H), close all, the batch of ⇧-clicked pins, and
//! each pin's menu.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext, Bounds, Global, WindowAppearance, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use image::RgbaImage;
use oculi_core::annot::Shape;
use oculi_ui::{Ops, PinAction, PinEvent, PinView, WindowOps};
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::platform;

#[derive(Default)]
pub struct Pins {
    list: Vec<(u64, WindowHandle<PinView>)>,
    next: u64,
    hidden: bool,
    /// Where each pinned capture came from, if the user wants sources.
    sources: HashMap<u64, oculi_send::Source>,
}

impl Global for Pins {}

/// The platform's window operations, for the pin views.
struct MacOps;

impl WindowOps for MacOps {
    fn frame(&self, window: &gpui::Window) -> Option<[f32; 4]> {
        platform::window_frame(window)
    }
    fn set_frame(&self, window: &gpui::Window, frame: [f32; 4]) {
        platform::set_window_frame(window, frame);
    }
    fn screen(&self, window: &gpui::Window) -> Option<[f32; 4]> {
        platform::window_screen(window)
    }
    fn set_passthrough(&self, window: &gpui::Window, on: bool) {
        platform::set_passthrough(window, on);
    }
    fn set_shadow(&self, window: &gpui::Window, on: bool) {
        platform::set_shadow(window, on);
    }
}

pub fn install(cx: &mut App) {
    cx.set_global(Pins::default());
    cx.set_global(Ops(Rc::new(MacOps)));
}

/// Pin `image` with its top left at `at` (global points).
pub fn open(
    image: RgbaImage,
    shapes: Vec<Shape>,
    at: (f32, f32),
    scale: f32,
    source: Option<oculi_send::Source>,
    cx: &mut App,
) {
    let id = {
        let pins = cx.global_mut::<Pins>();
        pins.next += 1;
        if let Some(source) = source {
            pins.sources.insert(pins.next, source);
        }
        pins.next
    };
    let (w, h) = (image.width() as f32 / scale, image.height() as f32 / scale);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(w), px(h)),
        })),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| PinView::new(id, image, shapes, scale, on_event, cx));
        window.focus(&view.read(cx).focus_handle(), cx);
        view
    });
    match opened {
        Ok(handle) => {
            let _ = handle.update(cx, |v, window, _| {
                let (w, h) = v.window_size();
                platform::set_window_frame(window, [at.0, at.1, w, h]);
                platform::set_shadow(window, true);
            });
            let pins = cx.global_mut::<Pins>();
            pins.list.push((id, handle));
            if pins.hidden {
                pins.hidden = false;
                set_all_visible(cx, true);
            }
            tracing::info!(id, "pinned");
        }
        Err(error) => tracing::error!(%error, "cannot open the pin"),
    }
}

fn handle(id: u64, cx: &App) -> Option<WindowHandle<PinView>> {
    cx.global::<Pins>().list.iter().find(|(i, _)| *i == id).map(|(_, h)| *h)
}

fn close(id: u64, cx: &mut App) {
    if let Some(h) = handle(id, cx) {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
    let pins = cx.global_mut::<Pins>();
    pins.list.retain(|(i, _)| *i != id);
    pins.sources.remove(&id);
}

/// What Open Original opens: the page, or a PDF. Never an app or a script.
fn original(id: u64, cx: &App) -> Option<String> {
    let seen = &cx.global::<Pins>().sources.get(&id)?.seen;
    let web = seen.url.clone().filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    let pdf = || {
        let document = seen.document.as_ref()?;
        let pdf =
            document.starts_with("file://") && document.to_ascii_lowercase().ends_with(".pdf");
        pdf.then(|| document.clone())
    };
    web.or_else(pdf)
}

fn open_original(id: u64, cx: &App) {
    if let Some(link) = original(id, cx) {
        let _ = std::process::Command::new("/usr/bin/open").arg(link).spawn();
    }
}

fn on_event(id: u64, event: PinEvent, cx: &mut App) {
    match event {
        PinEvent::Close => close(id, cx),
        PinEvent::Copy(image) => {
            let scale =
                handle(id, cx).and_then(|h| h.read(cx).ok().map(|v| v.pin().scale)).unwrap_or(1.0);
            let source = cx.global::<Pins>().sources.get(&id).cloned();
            crate::copy_with(&crate::styled(image, scale, cx), source.as_ref(), cx);
        }
        PinEvent::Save(image) => {
            let scale =
                handle(id, cx).and_then(|h| h.read(cx).ok().map(|v| v.pin().scale)).unwrap_or(1.0);
            let source = cx.global::<Pins>().sources.get(&id).cloned();
            crate::save_with(crate::styled(image, scale, cx), source.as_ref(), cx);
        }
        PinEvent::Send(image) => {
            let seen = cx.global::<Pins>().sources.get(&id).map(|s| s.seen.clone());
            crate::send::explicit(&image, chrono::Local::now(), seen, cx);
        }
        PinEvent::ToggleSelected => {
            if let Some(h) = handle(id, cx) {
                let _ = h.update(cx, |v, _, cx| {
                    let on = !v.is_selected();
                    v.set_selected(on, cx);
                });
            }
        }
        PinEvent::Menu => show_menu(id, cx),
    }
}

/// The pins an action from `id`'s menu applies to: the ⇧-clicked batch
/// when `id` is in it, else `id` alone.
fn targets(id: u64, cx: &App) -> Vec<u64> {
    let pins = &cx.global::<Pins>().list;
    let selected: Vec<u64> = pins
        .iter()
        .filter(|(_, h)| h.read(cx).is_ok_and(|v| v.is_selected()))
        .map(|(i, _)| *i)
        .collect();
    if selected.contains(&id) { selected } else { vec![id] }
}

/// Apply `action` to pin `id` (and its batch, for batch-able actions).
pub fn act(id: u64, action: PinAction, cx: &mut App) {
    let batch = matches!(
        action,
        PinAction::Close
            | PinAction::Opacity(_)
            | PinAction::Shadow
            | PinAction::Passthrough(_)
            | PinAction::Invert
            | PinAction::Gray
            | PinAction::Zoom100
    );
    let ids = if batch { targets(id, cx) } else { vec![id] };
    for id in ids {
        if action == PinAction::Close {
            close(id, cx);
        } else if let Some(h) = handle(id, cx) {
            let _ = h.update(cx, |v, window, cx| v.act(action, window, cx));
        }
    }
}

const MENU_PREFIX: &str = "pin:";

fn item(id: u64, name: &str, label: &str) -> MenuItem {
    MenuItem::with_id(format!("{MENU_PREFIX}{id}:{name}"), label, true, None)
}

fn check(id: u64, name: &str, label: &str, on: bool) -> CheckMenuItem {
    CheckMenuItem::with_id(format!("{MENU_PREFIX}{id}:{name}"), label, true, on, None)
}

fn show_menu(id: u64, cx: &mut App) {
    let Some(h) = handle(id, cx) else { return };
    let Ok(view) = h.read(cx) else { return };
    let pin = view.pin().clone();
    let batch = targets(id, cx).len();
    let can_send = cx.global::<oculi_ui::CanSend>().0;
    let has_original = original(id, cx).is_some();
    let menu = Menu::new();
    let opacity = Submenu::with_items(
        format!("Opacity  {:.0}%", pin.opacity * 100.0),
        true,
        &[&item(id, "opacity+", "Increase  ⌃+"), &item(id, "opacity-", "Decrease  ⌃−")],
    );
    let turn = Submenu::with_items(
        "Rotate and Flip",
        true,
        &[
            &item(id, "rotate-left", "Rotate Left  1"),
            &item(id, "rotate-right", "Rotate Right  2"),
            &item(id, "flip-h", "Flip Horizontally  3"),
            &item(id, "flip-v", "Flip Vertically  4"),
        ],
    );
    let close_label =
        if batch > 1 { format!("Close {batch} Selected Pins") } else { "Close  Esc".into() };
    let built = (|| -> Result<(), tray_icon::menu::Error> {
        let (opacity, turn) = (opacity?, turn?);
        menu.append_items(&[&item(id, "copy", "Copy  ⌘C"), &item(id, "save", "Save As…  ⌘S")])?;
        if can_send {
            menu.append(&item(id, "send", "Save to Cerebri  ⌘D"))?;
        }
        if has_original {
            menu.append(&item(id, "original", "Open Original"))?;
        }
        menu.append_items(&[
            &PredefinedMenuItem::separator(),
            &item(id, "annotate", "Mark Up  Space"),
            &item(id, "crop", "Crop"),
        ])?;
        if pin.crop.is_some() {
            menu.append(&item(id, "uncrop", "Undo Crop"))?;
        }
        menu.append_items(&[
            &check(id, "invert", "Invert Colors", pin.filter.invert),
            &check(id, "gray", "Grayscale", pin.filter.gray),
            &PredefinedMenuItem::separator(),
            &check(id, "shadow", "Shadow", pin.look.shadow),
            &check(id, "passthrough", "Click Through", pin.passthrough),
            &opacity,
            &turn,
            &item(id, "zoom100", "Zoom to 100%  0"),
            &check(id, "thumbnail", "Thumbnail  Double Click", pin.thumbnail),
            &PredefinedMenuItem::separator(),
            &item(id, "hide", "Hide All Pins  ⌥H"),
            &item(id, "close", &close_label),
        ])
    })();
    if let Err(error) = built {
        tracing::error!(%error, "cannot build the pin menu");
        return;
    }
    let _ = h.update(cx, |_, window, _| platform::show_menu(window, &menu));
}

/// A pin menu item was chosen: `pin:<id>:<action>`.
pub fn menu_chosen(menu_id: &str, cx: &mut App) {
    let Some(rest) = menu_id.strip_prefix(MENU_PREFIX) else { return };
    let Some((id, name)) = rest.split_once(':') else { return };
    let Ok(id) = id.parse::<u64>() else { return };
    let passthrough =
        handle(id, cx).and_then(|h| h.read(cx).ok().map(|v| v.pin().passthrough)).unwrap_or(false);
    let action = match name {
        "copy" => PinAction::Copy,
        "save" => PinAction::Save,
        "send" => PinAction::Send,
        "annotate" => PinAction::Annotate,
        "crop" => PinAction::Crop,
        "uncrop" => PinAction::Uncrop,
        "invert" => PinAction::Invert,
        "gray" => PinAction::Gray,
        "shadow" => PinAction::Shadow,
        "passthrough" => PinAction::Passthrough(!passthrough),
        "opacity+" => PinAction::Opacity(1),
        "opacity-" => PinAction::Opacity(-1),
        "rotate-left" => PinAction::RotateLeft,
        "rotate-right" => PinAction::RotateRight,
        "flip-h" => PinAction::FlipHorizontal,
        "flip-v" => PinAction::FlipVertical,
        "zoom100" => PinAction::Zoom100,
        "thumbnail" => PinAction::Thumbnail,
        "close" => PinAction::Close,
        "hide" => return toggle_hidden(cx),
        "original" => return open_original(id, cx),
        _ => return,
    };
    act(id, action, cx);
}

fn set_all_visible(cx: &mut App, on: bool) {
    let handles: Vec<_> = cx.global::<Pins>().list.iter().map(|(_, h)| *h).collect();
    for h in handles {
        let _ = h.update(cx, |_, window, _| platform::set_visible(window, on));
    }
}

/// ⌥H: hide every pin, or show them again.
pub fn toggle_hidden(cx: &mut App) {
    let hidden = !cx.global::<Pins>().hidden;
    cx.global_mut::<Pins>().hidden = hidden;
    set_all_visible(cx, !hidden);
}

pub fn close_all(cx: &mut App) {
    let ids: Vec<u64> = cx.global::<Pins>().list.iter().map(|(i, _)| *i).collect();
    for id in ids {
        close(id, cx);
    }
}

/// Clicks reach every pin again.
pub fn release_passthrough(cx: &mut App) {
    let ids: Vec<u64> = cx.global::<Pins>().list.iter().map(|(i, _)| *i).collect();
    for id in ids {
        if let Some(h) = handle(id, cx) {
            let _ = h.update(cx, |v, window, cx| v.act(PinAction::Passthrough(false), window, cx));
        }
    }
}

/// `oculi --pin <file>`: pin an image file at the pointer, one pixel per point.
pub fn from_file(file: &std::path::Path, cx: &mut App) {
    match image::open(file) {
        Ok(decoded) => {
            let at =
                platform::pointer().map(|(x, y)| (x as f32, y as f32)).unwrap_or((100.0, 100.0));
            open(decoded.to_rgba8(), Vec::new(), at, 1.0, None, cx);
        }
        Err(error) => tracing::error!(%error, file = %file.display(), "cannot pin"),
    }
}

/// ⌥V: pin what the clipboard holds — an image, an image file, or text as
/// a card — at the pointer.
pub fn from_clipboard(cx: &mut App) {
    let Some(item) = cx.read_from_clipboard() else { return };
    let at = platform::pointer().map(|(x, y)| (x as f32, y as f32)).unwrap_or((100.0, 100.0));
    // Clipboard images carry no scale; a Retina Mac shows them at 2×.
    let scale = 2.0;
    for entry in item.entries() {
        match entry {
            gpui::ClipboardEntry::Image(image) => {
                if let Ok(decoded) = image::load_from_memory(image.bytes()) {
                    return open(decoded.to_rgba8(), Vec::new(), at, scale, None, cx);
                }
            }
            gpui::ClipboardEntry::ExternalPaths(paths) => {
                if let Some(decoded) = paths.paths().iter().find_map(|p| image::open(p).ok()) {
                    return open(decoded.to_rgba8(), Vec::new(), at, scale, None, cx);
                }
            }
            gpui::ClipboardEntry::String(_) => {}
        }
    }
    if let Some(text) = item.text().filter(|t| !t.trim().is_empty()) {
        let dark = matches!(
            cx.window_appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let card = oculi_render::text_card(&text, 15.0 * scale, dark);
        open(card, Vec::new(), at, scale, None, cx);
    }
}
