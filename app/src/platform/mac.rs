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
