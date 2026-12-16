//! What the operating system does for Oculi that GPUI does not: the
//! screen-recording permission and where the pointer is. The only place
//! with `unsafe`.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(not(target_os = "macos"))]
mod other {
    pub fn can_capture() -> bool {
        true
    }
    pub fn ask_to_capture() {}
    pub fn open_capture_settings() {}
    pub fn pointer() -> Option<(f64, f64)> {
        None
    }
}
#[cfg(not(target_os = "macos"))]
pub use other::*;
