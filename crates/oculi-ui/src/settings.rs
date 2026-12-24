//! Settings: a window of its own in Nervi's style — a tinted sidebar, and one
//! centred column of cards. The only place models are downloaded.

mod controls;
mod corporis_form;
mod corporis_group;
mod pages;
#[cfg(test)]
mod tests;
mod theme;

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    Context, FocusHandle, KeyDownEvent, Render, Task, Window, WindowAppearance, img, prelude::*, px,
};
use oculi_plugin::Model;

use self::{
    corporis_form::{Form, Tab},
    theme::Theme,
};
use crate::host::{Host, ModelState};

/// Nervi's, less the height its longer pages need.
pub const SETTINGS_SIZE: (f32, f32) = (720.0, 520.0);
pub const SETTINGS_MIN_SIZE: (f32, f32) = (600.0, 420.0);
/// How often a download's progress is redrawn.
const DOWNLOAD_REDRAW: Duration = Duration::from_millis(200);

/// What Settings shows that only the app knows.
pub struct SettingsInfo {
    pub version: &'static str,
    pub logo: Arc<gpui::Image>,
    /// What each does, and its keys.
    pub shortcuts: [String; 3],
    pub change_shortcut: fn(usize, &gpui::Keystroke, &mut gpui::App) -> Result<String, String>,
    /// macOS's `AppleAccentColor`, when the person picked one.
    pub accent: Option<isize>,
    pub reduce_transparency: bool,
    pub can_capture: fn() -> bool,
    pub open_capture_settings: fn(),
    /// Whether browsers may be asked for a page's address, in words, and
    /// whether one may not.
    pub addresses: fn() -> (String, bool),
    pub open_address_settings: fn(),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Plugins,
    About,
}

impl Section {
    const ALL: [Self; 3] = [Self::General, Self::Plugins, Self::About];

    /// Its selector in tests, its title and its icon.
    fn parts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::General => ("general", "General", "icons/gear.svg"),
            Self::Plugins => ("plugins", "Plugins", "icons/plugins.svg"),
            Self::About => ("about", "About", "icons/info.svg"),
        }
    }
}

pub struct Settings {
    host: Rc<dyn Host>,
    info: SettingsInfo,
    section: Section,
    recording: Option<usize>,
    shortcut_error: Option<String>,
    /// The sidebar's; the arrow keys move through it.
    focus: FocusHandle,
    /// Redraws while a model is arriving.
    watch: Option<Task<()>>,
}

impl Settings {
    pub fn new(
        host: Rc<dyn Host>,
        info: SettingsInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.recording = None;
                this.shortcut_error = None;
            }
            // Back from System Settings, a permission may be another.
            cx.notify();
        })
        .detach();
        let mut this = Self {
            host,
            info,
            section: Section::General,
            focus,
            recording: None,
            shortcut_error: None,
            watch: None,
        };
        // One may be going since the window was last open.
        this.watch_downloads(cx);
        this
    }

    fn choose(&mut self, section: Section, cx: &mut Context<Self>) {
        self.recording = None;
        self.shortcut_error = None;
        self.section = section;
        cx.notify();
    }

    fn download(&mut self, model: &'static Model, cx: &mut Context<Self>) {
        self.host.clone().download(model, cx);
        self.watch_downloads(cx);
        cx.notify();
    }

    fn downloading(&self) -> bool {
        self.host
            .actions()
            .iter()
            .filter_map(|a| a.action.model)
            .any(|m| matches!(self.host.model(m), ModelState::Downloading(_)))
    }

    fn watch_downloads(&mut self, cx: &mut Context<Self>) {
        if !self.downloading() {
            return;
        }
        self.watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(DOWNLOAD_REDRAW).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    this.downloading()
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// A global binding already owned by Oculi was pressed while recording.
    pub fn registered_key(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(current) = self.recording else { return false };
        if current == index {
            self.recording = None;
            self.shortcut_error = None;
        } else {
            self.shortcut_error = Some("Another Oculi action already uses this shortcut.".into());
        }
        cx.notify();
        true
    }

    fn record(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.recording else { return };
        cx.stop_propagation();
        window.prevent_default();
        let key = &event.keystroke;
        if key.is_modifier_key() || event.is_held {
            return;
        }
        if key.key != "escape" {
            match (self.info.change_shortcut)(index, key, cx) {
                Ok(label) => self.info.shortcuts[index] = label,
                Err(message) => {
                    self.shortcut_error = Some(message);
                    cx.notify();
                    return;
                }
            }
        }
        self.recording = None;
        self.shortcut_error = None;
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(section) =
            corporis_form::navigate(event, window, cx, &self.focus, &Section::ALL, self.section)
        {
            self.choose(section, cx);
        }
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let theme = Theme::new(dark, self.info.accent, self.info.reduce_transparency);
        let page = match self.section {
            Section::General => self.general(theme, cx),
            Section::Plugins => self.plugins(theme, cx),
            Section::About => self.about(theme, cx),
        };
        let tabs = Section::ALL.map(|section| {
            let (id, title, icon) = section.parts();
            Tab { section, id: id.into(), title, icon }
        });
        Form {
            name: "Oculi",
            version: self.info.version,
            focus: &self.focus,
            tabs: &tabs,
            selected: self.section,
            window: theme.window,
            sidebar: theme.sidebar,
            separator: theme.separator,
            text: theme.text,
            secondary: theme.secondary,
            accent: theme.accent,
            on_accent: theme.on_accent,
            selection: theme.selection,
        }
        .render(
            img(self.info.logo.clone()).size(px(30.)),
            |path, color| {
                gpui::svg()
                    .path(path)
                    .size(px(18.))
                    .flex_none()
                    .text_color(color)
                    .into_any_element()
            },
            page,
            Self::choose,
            window,
            cx,
        )
        .capture_key_down(cx.listener(Self::record))
        .on_key_down(cx.listener(Self::key_down))
    }
}
