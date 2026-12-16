//! The form's pieces, at Nervi's sizes: a card of rows, and what a row ends
//! in. A button is a Tab stop; GPUI turns Return and Space into its click.

use gpui::{
    AnyElement, Context, Div, FontWeight, Role, SharedString, Stateful, div, prelude::*, px, svg,
};

use super::{Settings, theme::Theme};

pub(super) const BODY: f32 = 13.0;
pub(super) const FOOTNOTE: f32 = 11.0;
const HEADER: f32 = 14.0;
const ROW: f32 = 34.0;
const ROW_INSET: f32 = 12.0;
const CARD_RADIUS: f32 = 12.0;
const CONTROL: f32 = 26.0;
const CONTROL_RADIUS: f32 = 7.0;

/// A titled card of rows and the notes under it.
pub(super) struct Group {
    header: Option<SharedString>,
    rows: Vec<AnyElement>,
    /// What it says, and whether it is a warning.
    notes: Vec<(SharedString, bool)>,
}

impl Group {
    pub fn new(header: impl Into<SharedString>) -> Self {
        Self { header: Some(header.into()), ..Self::untitled() }
    }

    pub fn untitled() -> Self {
        Self { header: None, rows: vec![], notes: vec![] }
    }

    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    pub fn note(mut self, text: impl Into<SharedString>) -> Self {
        self.notes.push((text.into(), false));
        self
    }

    pub fn warning(mut self, text: impl Into<SharedString>) -> Self {
        self.notes.push((text.into(), true));
        self
    }

    pub fn render(self, theme: Theme) -> AnyElement {
        let count = self.rows.len();
        let rows = self.rows.into_iter().enumerate().map(|(i, row)| {
            div().child(row).when(i + 1 < count, |d| {
                d.child(div().mx(px(ROW_INSET)).h(px(1.0)).bg(theme.separator))
            })
        });
        let notes = self.notes.into_iter().map(|(text, warning)| {
            div()
                .pt(px(6.0))
                .px(px(ROW_INSET))
                .text_size(px(FOOTNOTE))
                .text_color(if warning { theme.danger } else { theme.secondary })
                .child(text)
        });
        div()
            .flex()
            .flex_col()
            .children(self.header.map(|header| {
                div()
                    .pb(px(8.0))
                    .text_size(px(HEADER))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(header)
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(CARD_RADIUS))
                    .bg(theme.card)
                    .border_1()
                    .border_color(gpui::Hsla::from(theme.separator).opacity(0.6))
                    .children(rows),
            )
            .children(notes)
            .into_any_element()
    }
}

/// A row: what it names at the leading edge, its control at the trailing one.
fn line() -> Div {
    div().min_h(px(ROW)).px(px(ROW_INSET)).py(px(6.0)).flex().items_center().gap(px(8.0))
}

/// A name and a value that is only read.
pub(super) fn value(
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    theme: Theme,
) -> Div {
    line()
        .child(div().flex_1().min_w(px(0.0)).truncate().child(name.into()))
        .child(div().flex_none().text_color(theme.secondary).child(value.into()))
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
    title: &'static str,
    theme: Theme,
    cx: &mut Context<Settings>,
    act: impl Fn(&mut Settings, &mut Context<Settings>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .role(Role::Button)
        .aria_label(title)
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

pub(super) fn icon(path: &'static str, color: gpui::Rgba) -> impl IntoElement {
    svg().path(path).size(px(18.0)).flex_none().text_color(color)
}
