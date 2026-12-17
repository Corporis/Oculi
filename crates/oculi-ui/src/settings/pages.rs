//! What each section of Settings holds.

use gpui::{AnyElement, Context, FontWeight, div, img, prelude::*, px};
use oculi_plugin::{Action, Model};

use super::{
    Settings,
    controls::{FOOTNOTE, Group, button, detail, value},
    theme::Theme,
};
use crate::host::ModelState;

const HOME_PAGE: &str = "https://github.com/Corporis/Oculi";

impl Settings {
    pub(super) fn general(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let allowed = (self.info.can_capture)();
        let said = if allowed { "Allowed" } else { "Not allowed, so Oculi cannot capture" };
        let open = button("open-privacy", "Open System Settings", theme, cx, |this, _| {
            (this.info.open_capture_settings)();
        });
        let mut access =
            Group::new("Permissions").row(detail("Screen recording", said, theme).child(open));
        if !allowed {
            access = access.warning(
                "Turn on Oculi in Privacy & Security › Screen & System Audio Recording, then \
                 open Oculi again. If it is already on, remove Oculi from the list and add it back.",
            );
        }
        let shortcuts =
            self.info.shortcuts.iter().fold(Group::new("Shortcuts"), |group, (name, keys)| {
                group.row(value(*name, *keys, theme))
            });
        vec![access.render(theme), shortcuts.render(theme)]
    }

    /// The models plugins can use, under the action each is for.
    pub(super) fn models(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let wanted: Vec<_> = self.wanted().collect();
        wanted
            .into_iter()
            .map(|(action, model)| self.model(action, model, theme, cx).render(theme))
            .collect()
    }

    fn model(
        &self,
        action: &'static Action,
        model: &'static Model,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Group {
        let size = megabytes(model.bytes());
        let state = self.host.model(model);
        let said = match &state {
            ModelState::Absent | ModelState::Failed(_) => format!("{size} MB · Not downloaded"),
            ModelState::Downloading(got) => format!("Downloading {} / {size} MB", megabytes(*got)),
            ModelState::Installed => format!("{size} MB · Downloaded, used for reading"),
        };
        let (id, word) = match &state {
            ModelState::Absent => ("download", "Download"),
            ModelState::Failed(_) => ("download", "Try Again"),
            ModelState::Downloading(_) => ("cancel", "Cancel"),
            ModelState::Installed => ("delete", "Delete"),
        };
        let act = button(id, word, theme, cx, move |this, cx| {
            match id {
                "download" => this.download(model, cx),
                "cancel" => this.host.cancel(model),
                _ => this.host.delete(model),
            }
            cx.notify();
        });
        let group = Group::new(action.label)
            .row(detail(model.label, said, theme).child(act))
            .note(model.note);
        match state {
            ModelState::Failed(why) => group.warning(why),
            _ => group,
        }
    }

    pub(super) fn about(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let quiet = |text: String| div().text_color(theme.secondary).child(text);
        let heading = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .pt(px(8.0))
            .child(img(self.info.logo.clone()).size(px(88.0)))
            .child(div().text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).child("Oculi"))
            .child(quiet(format!("Version {}", self.info.version)).text_size(px(FOOTNOTE)))
            .child(quiet("Captures, reads text and pins, all on this Mac.".into()).pt(px(4.0)));
        let site = button("site", "Open", theme, cx, |_, cx| cx.open_url(HOME_PAGE));
        let facts = Group::untitled()
            .row(detail("Works offline", "Online only for models and a Cerebri you connect", theme))
            .row(detail("Project page", "github.com/Corporis/Oculi", theme).child(site));
        vec![heading.into_any_element(), facts.render(theme)]
    }
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}
