//! macOS's Automation permission: one for each app that Oculi asks.
#![allow(unsafe_code)]

use std::ffi::{c_long, c_void};
use std::ptr::null_mut;

use super::Automation;

/// `AEDesc`, which AEDataModel.h packs to two bytes.
#[repr(C, packed(2))]
struct Target {
    kind: u32,
    data: *mut c_void,
}

const BUNDLE: u32 = u32::from_be_bytes(*b"bund");
const ANY: u32 = u32::from_be_bytes(*b"****");
const NOT_PERMITTED: i32 = -1743;
const WOULD_ASK: i32 = -1744;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AECreateDesc(kind: u32, data: *const c_void, size: c_long, made: *mut Target) -> i16;
    fn AEDisposeDesc(made: *mut Target) -> i16;
    fn AEDeterminePermissionToAutomateTarget(
        target: *const Target,
        class: u32,
        id: u32,
        ask: u8,
    ) -> i32;
}

/// Whether Oculi may ask the app `bundle`. With `ask`, macOS puts the question
/// if it has not yet, and this waits for the answer: never on the main thread.
pub fn automation(bundle: &str, ask: bool) -> Automation {
    let mut target = Target { kind: 0, data: null_mut() };
    // SAFETY: the bytes outlive the call, which copies them; `target` is made
    // before it is read and disposed of exactly once.
    let answer = unsafe {
        if AECreateDesc(BUNDLE, bundle.as_ptr().cast(), bundle.len() as c_long, &mut target) != 0 {
            return Automation::NotRunning;
        }
        let answer = AEDeterminePermissionToAutomateTarget(&target, ANY, ANY, u8::from(ask));
        AEDisposeDesc(&mut target);
        answer
    };
    match answer {
        0 => Automation::Allowed,
        NOT_PERMITTED => Automation::Denied,
        WOULD_ASK => Automation::NotAsked,
        _ => Automation::NotRunning,
    }
}

/// System Settings › Privacy & Security › Automation.
pub fn open_automation_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_is_not_there_is_not_running() {
        assert_eq!(automation("dev.corporis.no-such-app", false), Automation::NotRunning);
    }
}
