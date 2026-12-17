//! The Settings window: one at a time, over everything else Oculi shows.

use std::{rc::Rc, sync::Arc};

use gpui::{
    App, AppContext, Bounds, Global, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use oculi_ui::{Host, SETTINGS_MIN_SIZE, SETTINGS_SIZE, Settings, SettingsInfo};

use crate::platform;

const TITLE: &str = "Oculi Settings";
const LOGO: &[u8] = include_bytes!("../assets/AppIcon.icon/Assets/mark.png");

struct Open(WindowHandle<Settings>);
impl Global for Open {}

/// Bring Settings forward, opening it if it is not open.
pub fn show(host: Rc<dyn Host>, shortcuts: &'static [(&str, &str)], cx: &mut App) {
    let open = cx.try_global::<Open>().map(|open| open.0);
    if open.is_some_and(|w| w.update(cx, |_, window, _| window.activate_window()).is_ok()) {
        cx.activate(true);
        return;
    }
    let reduce_transparency = platform::reduce_transparency();
    let info = SettingsInfo {
        version: env!("CARGO_PKG_VERSION"),
        logo: Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, LOGO.to_vec())),
        shortcuts,
        accent: platform::accent(),
        reduce_transparency,
        can_capture: platform::can_capture,
        open_capture_settings: platform::open_capture_settings,
    };
    match cx.open_window(options(reduce_transparency, cx), |window, cx| {
        window.set_window_title(TITLE);
        cx.new(|cx| Settings::new(host, info, window, cx))
    }) {
        Ok(handle) => {
            cx.set_global(Open(handle));
            cx.activate(true);
        }
        Err(error) => tracing::error!(%error, "cannot open Settings"),
    }
}

fn options(opaque: bool, cx: &App) -> WindowOptions {
    let [whole, least] = [SETTINGS_SIZE, SETTINGS_MIN_SIZE].map(|(w, h)| size(px(w), px(h)));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, whole, cx))),
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.0), px(18.0))),
        }),
        window_background: if opaque {
            WindowBackgroundAppearance::Opaque
        } else {
            WindowBackgroundAppearance::Blurred
        },
        window_min_size: Some(least),
        kind: WindowKind::Normal,
        ..Default::default()
    }
}
