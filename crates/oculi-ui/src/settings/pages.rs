//! What each section of Settings holds.

use gpui::{AnyElement, Context, FontWeight, div, img, prelude::*, px};
use oculi_plugin::Model;

use super::{
    Settings,
    controls::{FOOTNOTE, Group, button, detail, line},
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
        let (said, denied) = (self.info.addresses)();
        let open = button("open-automation", "Open System Settings", theme, cx, |this, _| {
            (this.info.open_address_settings)();
        });
        access = access.row(detail("Page addresses", said, theme).child(open));
        // One warning at a time: without the first there is no capture at all.
        if denied && allowed {
            access = access.warning(
                "To keep a page\u{2019}s address with its capture, turn on your browser under Oculi in \
                 Privacy & Security › Automation.",
            );
        }
        let mut shortcuts = Group::new("Shortcuts");
        for (i, (id, name)) in [
            ("capture-key", "Capture"),
            ("pin-key", "Pin from clipboard"),
            ("hide-key", "Hide or show all pins"),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.recording == Some(i);
            let label =
                if active { "Press keys…".into() } else { self.info.shortcuts[i].clone() };
            let record = button(id, label, theme, cx, move |this, cx| {
                this.recording = (!active).then_some(i);
                this.shortcut_error = None;
                cx.notify();
            });
            shortcuts = shortcuts.row(line().child(div().flex_1().child(name)).child(record));
        }
        if let Some(error) = &self.shortcut_error {
            shortcuts = shortcuts.warning(error.clone());
        } else if self.recording.is_some() {
            shortcuts = shortcuts.note("Press a shortcut with ⌥, ⌘ or ⌃. Press Esc to cancel.");
        }
        vec![access.render(theme), shortcuts.render(theme)]
    }

    /// Each plugin owns a section, including actions without a model.
    pub(super) fn plugins(&self, theme: Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let actions = self.host.actions();
        actions
            .chunk_by(|a, b| a.plugin == b.plugin)
            .map(|actions| {
                let mut group = Group::new(actions[0].plugin.to_uppercase());
                for a in actions {
                    let mut row = line().child(div().flex_1().child(a.action.label));
                    if let Some(key) =
                        a.action.shortcut.and_then(|s| gpui::Keystroke::parse(s).ok())
                    {
                        row = row.child(
                            div()
                                .text_color(theme.secondary)
                                .child(key.display(gpui::OperatingSystem::Mac).to_string()),
                        );
                    }
                    group = group.row(row);
                }
                for model in actions.iter().filter_map(|a| a.action.model) {
                    group = self.model(group, model, theme, cx);
                }
                group.render(theme)
            })
            .collect()
    }

    fn model(
        &self,
        group: Group,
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
        let group = group.row(detail(model.label, said, theme).child(act)).note(model.note);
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
        let facts = Group::default()
            .row(detail("Works offline", "Online only for model downloads", theme))
            .row(detail("Project page", "github.com/Corporis/Oculi", theme).child(site));
        vec![heading.into_any_element(), facts.render(theme)]
    }
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}
