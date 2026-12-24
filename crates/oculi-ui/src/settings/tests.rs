//! Settings, driven by the mouse and the keyboard, with a stand-in app.

use std::cell::Cell;

use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::stand::{self, Stand};

thread_local! {
    static CHANGED: Cell<Option<usize>> = const { Cell::new(None) };
    static OPENED: Cell<usize> = const { Cell::new(0) };
}

fn open(host: Rc<Stand>, cx: &mut TestAppContext) -> &mut VisualTestContext {
    let info = SettingsInfo {
        version: "1.2.3",
        logo: Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![])),
        shortcuts: ["⌥C", "⌥⇧V", "⌥H"].map(String::from),
        change_shortcut: |index, key, _| {
            CHANGED.set(Some(index));
            Ok(key.display(gpui::OperatingSystem::Mac).to_string())
        },
        accent: None,
        reduce_transparency: true,
        can_capture: || false,
        open_capture_settings: || OPENED.set(OPENED.get() + 1),
        addresses: || ("Not allowed for Safari".into(), true),
        open_address_settings: || OPENED.set(OPENED.get() + 10),
    };
    cx.add_window_view(|window, cx| Settings::new(host, info, window, cx)).1
}

fn click(cx: &mut VisualTestContext, what: &'static str) {
    let at = cx.debug_bounds(what).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
}

#[gpui::test]
fn a_model_is_downloaded_cancelled_and_deleted_here(cx: &mut TestAppContext) {
    let host = stand::app(None);
    let cx = open(host.clone(), cx);
    click(cx, "plugins");
    click(cx, "download");
    assert!(matches!(*host.model.borrow(), ModelState::Downloading(_)));
    click(cx, "cancel");
    assert_eq!(*host.model.borrow(), ModelState::Absent);
    click(cx, "download");
    host.model.replace(ModelState::Installed);
    cx.executor().advance_clock(DOWNLOAD_REDRAW * 2);
    cx.run_until_parked();
    click(cx, "delete");
    assert_eq!(*host.model.borrow(), ModelState::Absent);
}

#[gpui::test]
fn a_failed_download_can_be_tried_again(cx: &mut TestAppContext) {
    let host = stand::app(None);
    host.model.replace(ModelState::Failed("no network".into()));
    let cx = open(host.clone(), cx);
    click(cx, "plugins");
    click(cx, "download");
    assert!(matches!(*host.model.borrow(), ModelState::Downloading(_)));
}

#[gpui::test]
fn the_arrow_keys_move_through_the_sections(cx: &mut TestAppContext) {
    let cx = open(stand::app(None), cx);
    cx.simulate_keystrokes("down");
    assert!(cx.debug_bounds("download").is_some());
    cx.simulate_keystrokes("down down");
    assert!(cx.debug_bounds("site").is_some());
}

#[gpui::test]
fn each_permission_is_one_click_away(cx: &mut TestAppContext) {
    let cx = open(stand::app(None), cx);
    click(cx, "open-privacy");
    assert_eq!(OPENED.get(), 1);
    click(cx, "open-automation");
    assert_eq!(OPENED.get(), 11);
}

#[gpui::test]
fn shortcuts_record_or_cancel(cx: &mut TestAppContext) {
    let cx = open(stand::app(None), cx);
    CHANGED.set(None);
    click(cx, "capture-key");
    cx.simulate_keystrokes("escape");
    assert_eq!(CHANGED.get(), None);
    for (index, id) in ["capture-key", "pin-key", "hide-key"].into_iter().enumerate() {
        click(cx, id);
        cx.simulate_keystrokes("cmd-shift-j");
        assert_eq!(CHANGED.get(), Some(index));
    }
}
