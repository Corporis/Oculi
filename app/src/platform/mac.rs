#![allow(unsafe_code)]

use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGEventCreate(source: *const c_void) -> *const c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

/// Whether macOS lets Oculi read other apps' windows. Without it a capture
/// is the wallpaper and the menu bar only.
pub fn can_capture() -> bool {
    // SAFETY: no arguments; reads the TCC state.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Ask once; macOS shows its own prompt the first time and nothing after.
pub fn ask_to_capture() {
    // SAFETY: no arguments.
    unsafe {
        CGRequestScreenCaptureAccess();
    }
}

/// System Settings › Privacy & Security › Screen Recording.
pub fn open_capture_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        .spawn();
}

/// `AppleAccentColor`, when the person picked one.
pub fn accent() -> Option<isize> {
    let (defaults, key) =
        (NSUserDefaults::standardUserDefaults(), NSString::from_str("AppleAccentColor"));
    defaults.objectForKey(&key).map(|_| defaults.integerForKey(&key))
}

/// System Settings › Accessibility › Display › Reduce transparency.
pub fn reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// The pointer in global points, top-left origin (the space displays are
/// laid out in).
pub fn pointer() -> Option<(f64, f64)> {
    // SAFETY: a null source makes an event carrying the current pointer;
    // it is released before returning.
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        Some((p.x, p.y))
    }
}

// Pin windows.

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSScreen, NSView, NSWindow, NSWindowAnimationBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSUserDefaults};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn ns_view(window: &impl HasWindowHandle) -> Option<*mut c_void> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr()),
        _ => None,
    }
}

fn ns_window(window: &impl HasWindowHandle) -> Option<Retained<NSWindow>> {
    let view = ns_view(window)?;
    // SAFETY: GPUI hands out its live content view; it outlives this call.
    let view: &NSView = unsafe { &*(view as *const NSView) };
    view.window()
}

/// The primary display's height: Cocoa counts y up from its bottom.
fn primary_height() -> Option<f64> {
    let mtm = MainThreadMarker::new()?;
    let screens = NSScreen::screens(mtm);
    Some(screens.firstObject()?.frame().size.height)
}

/// Left, top, width, height in global points, top-left origin.
pub fn window_frame(window: &impl HasWindowHandle) -> Option<[f32; 4]> {
    let w = ns_window(window)?;
    let f = w.frame();
    let top = primary_height()? - (f.origin.y + f.size.height);
    Some([f.origin.x as f32, top as f32, f.size.width as f32, f.size.height as f32])
}

/// The frame of the display `window` is on, in the same space.
pub fn window_screen(window: &impl HasWindowHandle) -> Option<[f32; 4]> {
    let f = ns_window(window)?.screen()?.frame();
    let top = primary_height()? - (f.origin.y + f.size.height);
    Some([f.origin.x as f32, top as f32, f.size.width as f32, f.size.height as f32])
}

pub fn set_window_frame(window: &impl HasWindowHandle, [x, y, w, h]: [f32; 4]) {
    let (Some(win), Some(ph)) = (ns_window(window), primary_height()) else { return };
    let rect = NSRect::new(
        NSPoint::new(x as f64, ph - y as f64 - h as f64),
        NSSize::new(w.max(1.0) as f64, h.max(1.0) as f64),
    );
    win.setFrame_display(rect, true);
}

/// Show `window`, not yet on screen, over exactly `frame`: the menu bar too.
///
/// GPUI gives its panels a title bar, hidden. macOS keeps windows with one
/// below the menu bar and rounds their corners, so it goes first.
pub fn show_over_everything(window: &impl HasWindowHandle, frame: [f32; 4], focus: bool) {
    let (Some(w), Some(view)) = (ns_window(window), ns_view(window)) else {
        tracing::error!("the overlay has no window to show");
        return;
    };
    // Still a panel that takes the keys without bringing Oculi forward.
    w.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
    w.setHasShadow(false);
    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    set_window_frame(window, frame);
    if focus {
        w.makeKeyAndOrderFront(None);
    } else {
        w.orderFrontRegardless();
    }
    // A new style mask takes the keys away from GPUI's view.
    // SAFETY: GPUI hands out its live content view; it outlives this call.
    let view: &NSView = unsafe { &*(view as *const NSView) };
    w.makeFirstResponder(Some(view));
}

/// Handle Return before AppKit text input, only in this capture panel.
/// Queue completion outside sendEvent so closing the panel cannot re-enter it.
pub fn capture_return(window: &impl HasWindowHandle, cx: &mut gpui::Context<oculi_ui::Overlay>) {
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags as Flags};
    use std::ptr::NonNull;
    let Some(panel) = ns_window(window) else { return };
    let number = panel.windowNumber();
    let (tx, rx) = async_channel::bounded(1);
    let handler = block2::RcBlock::new(move |raw: NonNull<NSEvent>| {
        // SAFETY: AppKit provides a live key-down event during the callback.
        let event = unsafe { raw.as_ref() };
        if event.windowNumber() == number
            && matches!(event.keyCode(), 36 | 76)
            && !event
                .modifierFlags()
                .intersects(Flags::Shift | Flags::Command | Flags::Control | Flags::Option)
            && tx.try_send(()).is_ok()
        {
            return std::ptr::null_mut();
        }
        raw.as_ptr()
    });
    // SAFETY: installed and removed on the GPUI main thread. AppKit copies the block.
    let Some(token) = (unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    }) else {
        return;
    };
    cx.on_release(move |_, _| {
        // SAFETY: this is the token returned above, removed exactly once.
        unsafe { NSEvent::removeMonitor(&token) };
    })
    .detach();
    cx.spawn(async move |overlay, cx| {
        while rx.recv().await.is_ok() {
            if overlay.update(cx, |view, cx| view.copy(cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

pub fn set_passthrough(window: &impl HasWindowHandle, on: bool) {
    if let Some(w) = ns_window(window) {
        w.setIgnoresMouseEvents(on);
    }
}

pub fn set_shadow(window: &impl HasWindowHandle, on: bool) {
    if let Some(w) = ns_window(window) {
        w.setHasShadow(on);
        w.invalidateShadow();
    }
}

/// A native context menu at the pointer, over `window`.
pub fn show_menu(window: &impl HasWindowHandle, menu: &tray_icon::menu::Menu) {
    use tray_icon::menu::ContextMenu;
    if let Some(view) = ns_view(window) {
        // SAFETY: the view is GPUI's live content view.
        unsafe {
            menu.show_context_menu_for_nsview(view as *const c_void, None);
        }
    }
}

/// Show or hide a window without closing it.
pub fn set_visible(window: &impl HasWindowHandle, on: bool) {
    if let Some(w) = ns_window(window) {
        if on {
            w.orderFrontRegardless();
        } else {
            w.orderOut(None);
        }
    }
}

// The pasteboard, for what GPUI cannot put on it.

/// Publish all representations together so a watcher never reads a partial item.
pub fn copy_png_with(png: &[u8], source: Option<&[u8]>) -> bool {
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSData};
    let item = NSPasteboardItem::new();
    let put = |kind: &str, data: &[u8]| {
        item.setData_forType(&NSData::with_bytes(data), &NSString::from_str(kind))
    };
    if !put("public.png", png)
        || source.is_some_and(|s| !put(oculi_core::source::PASTEBOARD_TYPE, s))
    {
        return false;
    }
    let object: &ProtocolObject<dyn NSPasteboardWriting> = ProtocolObject::from_ref(&*item);
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    board.writeObjects(&NSArray::from_slice(&[object]))
}
