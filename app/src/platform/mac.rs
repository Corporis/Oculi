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

/// A question with one action and Cancel, in a process of its own so that no
/// window of ours waits inside a modal loop. Blocks; call it off the main
/// thread.
pub fn ask(title: &str, text: &str, action: &str) -> bool {
    alert(
        "display alert (item 1 of a) message (item 2 of a) buttons {\"Cancel\", item 3 of a} \
         default button 1 cancel button 1",
        &[title, text, action],
    )
}

/// A message to read. Blocks as well.
pub fn tell(title: &str, text: &str) {
    alert("display alert (item 1 of a) message (item 2 of a) buttons {\"OK\"}", &[title, text]);
}

/// The texts travel as arguments, never as script.
fn alert(script: &str, texts: &[&str]) -> bool {
    std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run a", "-e", script, "-e", "end run", "--"])
        .args(texts)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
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

/// Puts a PNG on the general pasteboard with one more type beside it, such as
/// `dev.corporis.source`. False if the pasteboard refused either.
pub fn copy_png_with(png: &[u8], kind: &str, data: &[u8]) -> bool {
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::NSData;
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    let image =
        board.setData_forType(Some(&NSData::with_bytes(png)), &NSString::from_str("public.png"));
    let extra = board.setData_forType(Some(&NSData::with_bytes(data)), &NSString::from_str(kind));
    image && extra
}
