//! Capture controls and the buttons declared by installed plugins.

use gpui::{
    AnyView, Context, CursorStyle, Div, InteractiveElement, MouseButton, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
    svg,
};

use crate::{
    host::PluginAction,
    overlay::{Overlay, tip},
    theme::{self, Palette},
};

const PAD: f32 = 4.0;
pub const WIDTH: f32 = theme::TOOL + PAD * 2.0;

/// A place on the bar; `icons/<id>.svg` is its icon. (eSearch's editor
/// button is left out: Oculi marks up in the capture itself.)
#[derive(Clone, Copy)]
pub struct Slot {
    pub id: &'static str,
    pub label: &'static str,
}

macro_rules! slots {
    ($($id:literal: $label:literal),* $(,)?) => { &[$(Slot { id: $id, label: $label }),*] };
}

pub const SLOTS: &[Slot] = slots!(
    "close": "Close  Esc",
    "screens": "Switch display",
    "search": "Search by image",
    "qr": "Read QR code",
    "open": "Open in another app",
    "pin": "Pin  ⌘P",
    "pinlive": "Live pin",
    "record": "Record screen",
    "long": "Scrolling capture",
    "translate": "Translate screen",
    "copy": "Copy  Enter / ⌘C",
    "save": "Save  ⌘S",
);

/// What pressing a place does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Close,
    Copy,
    Save,
    Pin,
    Run(PluginAction),
    /// Nothing fills this place yet.
    Later,
}

pub fn press(id: &str, actions: &[PluginAction]) -> Press {
    match id {
        "close" => Press::Close,
        "copy" => Press::Copy,
        "save" => Press::Save,
        "pin" => Press::Pin,
        _ => actions.iter().find(|a| a.action.id == id).map_or(Press::Later, |a| Press::Run(*a)),
    }
}

fn label(slot: &Slot, press: Press) -> SharedString {
    match press {
        Press::Run(a) => match a.action.shortcut.and_then(|s| gpui::Keystroke::parse(s).ok()) {
            Some(key) => {
                format!("{}  {}", a.action.label, key.display(gpui::OperatingSystem::Mac)).into()
            }
            None => a.action.label.into(),
        },
        Press::Later => format!("{} (coming later)", slot.label).into(),
        _ => slot.label.into(),
    }
}

/// The bar's left edge for a selection spanning `x0..x1` points: right of
/// it, else left, else inside its right edge.
pub fn left(x0: f32, x1: f32, view_width: f32) -> f32 {
    if x1 + theme::GAP + WIDTH <= view_width {
        x1 + theme::GAP
    } else if x0 - theme::GAP - WIDTH >= 0.0 {
        x0 - theme::GAP - WIDTH
    } else {
        x1 - theme::GAP - WIDTH
    }
}

fn shown(actions: &[PluginAction]) -> Vec<Slot> {
    let mut slots = Vec::new();
    for slot in SLOTS {
        slots.push(*slot);
        if slot.id == "screens" {
            slots.extend(actions.iter().map(|a| Slot { id: a.action.id, label: a.action.label }));
        }
    }
    slots
}

/// The bar, its bottom on the selection's `bottom`, as eSearch places it.
pub fn bar(
    actions: &[PluginAction],
    left: f32,
    bottom: f32,
    view_height: f32,
    pal: Palette,
    cx: &mut Context<Overlay>,
) -> Stateful<Div> {
    let shown = shown(actions);
    let height = shown.len() as f32 * theme::TOOL + PAD * 2.0;
    let top = (bottom - height).clamp(4.0, (view_height - height - 4.0).max(4.0));
    let buttons = shown.into_iter().map(|slot| {
        let press = press(slot.id, actions);
        let ready = press != Press::Later;
        let label = label(&slot, press);
        let icon = match press {
            Press::Run(a) => svg().data(a.action.icon),
            _ => svg().path(format!("icons/{}.svg", slot.id)),
        };
        div()
            .id(slot.id)
            .debug_selector(move || slot.id.into())
            .size(px(theme::TOOL))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::CONTROL_RADIUS))
            .when(ready, |d| d.hover(|d| d.bg(pal.hover)).cursor(CursorStyle::PointingHand))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| this.pressed(press, cx)))
            .tooltip(move |_, cx| -> AnyView { tip(label.clone(), pal, cx) })
            .child(icon.size(px(18.0)).text_color(if ready {
                pal.text
            } else {
                pal.subtle.opacity(0.45)
            }))
    });
    div()
        .id("tools")
        .debug_selector(|| "tools".into())
        .absolute()
        .left(px(left))
        .top(px(top))
        .p(px(PAD))
        .flex()
        .flex_col()
        .rounded(px(theme::RADIUS))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.separator)
        .shadow_md()
        .occlude()
        .children(buttons)
}

#[cfg(test)]
mod tests {
    use oculi_plugin::Action;

    use super::*;

    const READ: Action =
        Action { id: "ocr", label: "Read", icon: b"", shortcut: Some("o"), model: None };

    #[test]
    fn a_plugin_fills_its_place_and_the_rest_wait() {
        let read = PluginAction { plugin: "p", action: &READ };
        assert!(!shown(&[]).iter().any(|s| s.id == "ocr"));
        assert!(shown(&[read]).iter().any(|s| s.id == "ocr"));
        assert_eq!(press("ocr", &[read]), Press::Run(read));
        assert_eq!(press("ocr", &[]), Press::Later);
        assert_eq!(press("qr", &[read]), Press::Later);
        assert_eq!(press("copy", &[read]), Press::Copy);
    }

    #[test]
    fn every_place_has_an_icon() {
        use gpui::AssetSource;
        for slot in SLOTS {
            let path = format!("icons/{}.svg", slot.id);
            assert!(crate::Assets.load(&path).unwrap().is_some(), "{path}");
        }
    }

    #[test]
    fn the_bar_stays_on_the_screen() {
        assert_eq!(left(100.0, 300.0, 1000.0), 300.0 + theme::GAP);
        assert_eq!(left(500.0, 990.0, 1000.0), 500.0 - theme::GAP - WIDTH);
        assert_eq!(left(0.0, 1000.0, 1000.0), 1000.0 - theme::GAP - WIDTH);
    }
}
