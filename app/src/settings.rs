//! The Settings window: one at a time, over everything else Oculi shows.

use std::{rc::Rc, sync::Arc};

use gpui::{App, Global, WindowHandle};
use oculi_ui::{Host, SETTINGS_MIN_SIZE, SETTINGS_SIZE, Settings, SettingsInfo};

use crate::platform;

const TITLE: &str = "Oculi Settings";
const LOGO: &[u8] = include_bytes!("../assets/AppIcon.icon/Assets/mark.png");

struct Open(WindowHandle<Settings>);
impl Global for Open {}

/// Bring Settings forward, opening it if it is not open.
pub fn show(host: Rc<dyn Host>, cx: &mut App) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    if crate::corporis_window::activate(open, cx) {
        return;
    }
    let reduce_transparency = platform::reduce_transparency();
    let info = SettingsInfo {
        version: env!("CARGO_PKG_VERSION"),
        logo: Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, LOGO.to_vec())),
        shortcuts: std::array::from_fn(|i| cx.global::<crate::Shortcuts>().label(i)),
        change_shortcut: crate::Shortcuts::change,
        accent: platform::accent(),
        reduce_transparency,
        can_capture: platform::can_capture,
        open_capture_settings: platform::open_capture_settings,
        addresses: crate::sources::permissions,
        open_address_settings: platform::open_automation_settings,
    };
    let options = crate::corporis_window::SettingsWindow {
        title: TITLE,
        initial: SETTINGS_SIZE,
        minimum: SETTINGS_MIN_SIZE,
        opaque: reduce_transparency,
        traffic_lights: Some((16., 18.)),
    };
    match options.open(cx, |window, cx| Settings::new(host, info, window, cx)) {
        Ok(handle) => {
            cx.set_global(Open(handle));
        }
        Err(error) => tracing::error!(%error, "cannot open Settings"),
    }
}

/// Carbon consumes shortcuts already registered by this app before GPUI sees them.
pub fn recorded(index: usize, cx: &mut App) -> bool {
    let Some(open) = cx.try_global::<Open>().map(|o| o.0) else { return false };
    open.update(cx, |settings, window, cx| {
        window.is_window_active() && settings.registered_key(index, cx)
    })
    .unwrap_or(false)
}
