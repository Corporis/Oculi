//! One line at the top of the screen that goes away by itself.

use gpui::{
    Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, WindowAppearance,
    div, px, svg,
};

use crate::theme::{self, Palette};

pub struct Note(pub SharedString);

impl Note {
    pub const SIZE: (f32, f32) = (360.0, 36.0);
}

impl Render for Note {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let dark =
            matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let pal = Palette::new(dark);
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .font_family(".SystemUIFont")
            .rounded(px(theme::RADIUS))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.separator)
            .text_sm()
            .text_color(pal.text)
            .child(svg().path("icons/bookmark.svg").size(px(16.0)).text_color(pal.accent))
            .child(self.0.clone())
    }
}
