//! The form's pieces, at Nervi's sizes: a card of rows, and what a row ends
//! in. A button is a Tab stop; GPUI turns Return and Space into its click.

use gpui::{Context, Div, Role, SharedString, Stateful, div, prelude::*, px};

use super::{Settings, theme::Theme};

pub(super) use super::corporis_group::{FOOTNOTE, Group};
use super::corporis_group::{ROW_INSET, Tone};

const ROW: f32 = 34.;
const CONTROL: f32 = 26.0;
const CONTROL_RADIUS: f32 = 7.0;

impl Group {
    pub(super) fn warning(self, text: impl Into<SharedString>) -> Self {
        self.tone_note(text, Tone::Danger)
    }
}

/// A row: what it names at the leading edge, its control at the trailing one.
pub(super) fn line() -> Div {
    div().min_h(px(ROW)).px(px(ROW_INSET)).py(px(6.0)).flex().items_center().gap(px(8.0))
}

/// A name over a smaller line under it.
pub(super) fn detail(
    title: impl Into<SharedString>,
    under: impl Into<SharedString>,
    theme: Theme,
) -> Div {
    line().child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .child(div().truncate().child(title.into()))
            .child(
                div()
                    .truncate()
                    .text_size(px(FOOTNOTE))
                    .text_color(theme.secondary)
                    .child(under.into()),
            ),
    )
}

pub(super) fn button(
    id: &'static str,
    title: impl Into<SharedString>,
    theme: Theme,
    cx: &mut Context<Settings>,
    act: impl Fn(&mut Settings, &mut Context<Settings>) + 'static,
) -> Stateful<Div> {
    let title = title.into();
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(title.clone())
        .flex_none()
        .h(px(CONTROL))
        .px(px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CONTROL_RADIUS))
        .border_2()
        .border_color(gpui::transparent_black())
        .bg(theme.control)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |d| d.border_color(theme.accent))
        .active(move |d| d.bg(theme.pressed))
        .child(title)
        .on_click(cx.listener(move |this, _, _, cx| act(this, cx)))
}
