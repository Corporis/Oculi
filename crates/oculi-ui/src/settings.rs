//! Settings: a window of its own in Nervi's style — a tinted sidebar, and one
//! centred column of cards. The only place models are downloaded.

mod controls;
mod pages;
#[cfg(test)]
mod tests;
mod theme;

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, KeyDownEvent, Render, Role, Task, Window,
    WindowAppearance, div, img, prelude::*, px,
};
use oculi_plugin::{Action, Model};

use self::{
    controls::{BODY, FOOTNOTE, icon},
    theme::Theme,
};
use crate::host::{Host, ModelState};

/// Nervi's, less the height its longer pages need.
pub const SETTINGS_SIZE: (f32, f32) = (720.0, 520.0);
pub const SETTINGS_MIN_SIZE: (f32, f32) = (600.0, 420.0);
const SIDEBAR: f32 = 178.0;
/// Clear of the traffic lights, which sit in the sidebar's top.
const SIDEBAR_TOP: f32 = 52.0;
const COLUMN: f32 = 600.0;
const COLUMN_INSET: f32 = 20.0;
const GROUP_GAP: f32 = 16.0;
/// How often a download's progress is redrawn.
const DOWNLOAD_REDRAW: Duration = Duration::from_millis(200);

/// What Settings shows that only the app knows.
pub struct SettingsInfo {
    pub version: &'static str,
    pub logo: Arc<gpui::Image>,
    /// What each does, and its keys.
    pub shortcuts: &'static [(&'static str, &'static str)],
    /// macOS's `AppleAccentColor`, when the person picked one.
    pub accent: Option<isize>,
    pub reduce_transparency: bool,
    pub can_capture: fn() -> bool,
    pub open_capture_settings: fn(),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Models,
    About,
}

impl Section {
    const ALL: [Self; 3] = [Self::General, Self::Models, Self::About];

    /// Its selector in tests, its title and its icon.
    fn parts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::General => ("general", "General", "icons/gear.svg"),
            Self::Models => ("models", "Models", "icons/ocr.svg"),
            Self::About => ("about", "About", "icons/info.svg"),
        }
    }
}

pub struct Settings {
    host: Rc<dyn Host>,
    info: SettingsInfo,
    section: Section,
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
        let mut this = Self { host, info, section: Section::General, focus, watch: None };
        // One may be going since the window was last open.
        this.watch_downloads(cx);
        this
    }

    fn choose(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        cx.notify();
    }

    /// The actions that can use a model, and the model.
    fn wanted(&self) -> impl Iterator<Item = (&'static Action, &'static Model)> + use<> {
        self.host.actions().into_iter().filter_map(|a| Some((a.action, a.action.model?)))
    }

    fn download(&mut self, model: &'static Model, cx: &mut Context<Self>) {
        self.host.clone().download(model, cx);
        self.watch_downloads(cx);
        cx.notify();
    }

    fn downloading(&self) -> bool {
        self.wanted().any(|(_, m)| matches!(self.host.model(m), ModelState::Downloading(_)))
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

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        match keystroke.key.as_str() {
            "tab" if keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "w" if keystroke.modifiers.platform => window.remove_window(),
            key @ ("up" | "down") if self.focus.is_focused(window) => {
                let at = Section::ALL.iter().position(|s| *s == self.section).unwrap_or_default();
                let next = if key == "up" { at.saturating_sub(1) } else { at + 1 };
                self.choose(Section::ALL[next.min(Section::ALL.len() - 1)], cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn sidebar(&self, theme: Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let keyboard = self.focus.is_focused(window);
        let rows = Section::ALL.map(|section| {
            let (id, title, glyph) = section.parts();
            let chosen = section == self.section;
            let lit = chosen && keyboard;
            div()
                .id(id)
                .debug_selector(move || id.into())
                .role(Role::Tab)
                .aria_label(title)
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(7.0))
                .cursor_pointer()
                .when(lit, |row| row.bg(theme.accent).text_color(theme.on_accent))
                .when(chosen && !keyboard, |row| row.bg(theme.selection))
                .child(icon(glyph, if lit { theme.on_accent } else { theme.secondary }))
                .child(title)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.choose(section, cx);
                }))
        });
        let name = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(6.0))
            .pb(px(15.0))
            .child(img(self.info.logo.clone()).size(px(30.0)))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(19.0)).child("Oculi"));
        div()
            .id("sidebar")
            .track_focus(&self.focus)
            .flex_none()
            .w(px(SIDEBAR))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.separator)
            .child(
                div()
                    .flex_1()
                    .pt(px(SIDEBAR_TOP))
                    .px(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(name)
                    .children(rows),
            )
            .child(
                div()
                    .px(px(18.0))
                    .pb(px(16.0))
                    .text_size(px(FOOTNOTE))
                    .text_color(theme.secondary)
                    .child(format!("Version {}", self.info.version)),
            )
            .into_any_element()
    }

    fn detail(&self, theme: Theme, cx: &mut Context<Self>) -> AnyElement {
        let (id, title, _) = self.section.parts();
        let page = match self.section {
            Section::General => self.general(theme, cx),
            Section::Models => self.models(theme, cx),
            Section::About => self.about(theme, cx),
        };
        let column = div()
            .w_full()
            .max_w(px(COLUMN))
            .mx_auto()
            .px(px(COLUMN_INSET))
            .pb(px(COLUMN_INSET))
            .flex()
            .flex_col()
            .gap(px(GROUP_GAP))
            .children(page);
        div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.window)
            .child(
                div()
                    .flex_none()
                    .h(px(SIDEBAR_TOP))
                    .px(px(COLUMN_INSET))
                    .flex()
                    .items_center()
                    .text_size(px(19.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            // Named for its page, so a new page starts at its top.
            .child(
                div()
                    .id(gpui::ElementId::Name(format!("detail-{id}").into()))
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(column),
            )
            .into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let theme = Theme::new(dark, self.info.accent, self.info.reduce_transparency);
        div()
            .size_full()
            .flex()
            .text_size(px(BODY))
            .text_color(theme.text)
            .on_key_down(cx.listener(Self::key_down))
            .child(self.sidebar(theme, window, cx))
            .child(self.detail(theme, cx))
    }
}
