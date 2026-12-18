//! What the operating system does for Oculi that GPUI does not: the
//! screen-recording permission, where the pointer is, and a pin window's
//! frame, click-through, shadow and context menu; the pasteboard beyond
//! images and text; and its own text recognition. The only place with `unsafe`.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod vision;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "macos")]
pub use vision::read_text;

#[cfg(not(target_os = "macos"))]
mod other {
    pub fn can_capture() -> bool {
        true
    }
    pub fn ask_to_capture() {}
    pub fn open_capture_settings() {}
    pub fn accent() -> Option<isize> {
        None
    }
    pub fn reduce_transparency() -> bool {
        false
    }
    pub fn ask(_: &str, _: &str, _: &str) -> bool {
        false
    }
    pub fn tell(_: &str, _: &str) {}
    pub fn pointer() -> Option<(f64, f64)> {
        None
    }
    pub fn window_frame(_: &impl raw_window_handle::HasWindowHandle) -> Option<[f32; 4]> {
        None
    }
    pub fn window_screen(_: &impl raw_window_handle::HasWindowHandle) -> Option<[f32; 4]> {
        None
    }
    pub fn set_window_frame(_: &impl raw_window_handle::HasWindowHandle, _: [f32; 4]) {}
    pub fn show_over_everything(_: &impl raw_window_handle::HasWindowHandle, _: [f32; 4], _: bool) {
    }
    pub fn set_passthrough(_: &impl raw_window_handle::HasWindowHandle, _: bool) {}
    pub fn set_shadow(_: &impl raw_window_handle::HasWindowHandle, _: bool) {}
    pub fn set_visible(_: &impl raw_window_handle::HasWindowHandle, _: bool) {}
    pub fn show_menu(_: &impl raw_window_handle::HasWindowHandle, _: &tray_icon::menu::Menu) {}
    pub fn copy_png_with(_: &[u8], _: &str, _: &[u8]) -> bool {
        false
    }
}
#[cfg(not(target_os = "macos"))]
pub use other::*;
