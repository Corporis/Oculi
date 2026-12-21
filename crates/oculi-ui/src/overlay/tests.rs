//! Plugins in the capture, driven by the keyboard, with a stand-in app.

use std::cell::RefCell;

use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
use oculi_plugin::{Line, Output, Text};

use super::{reader::Reader, *};
use crate::stand::{Stand, app};

/// Rows at (100, 100), (100, 140)…, ten pixels a character.
fn text(rows: &[&str]) -> Option<Result<Output, String>> {
    let lines = rows.iter().enumerate().map(|(i, r)| {
        Line::new(*r, [100.0, 100.0 + 40.0 * i as f32, r.len() as f32 * 10.0, 20.0], vec![])
    });
    Some(Ok(Output::Text(Text::new("Test", lines.collect()))))
}

fn drag(cx: &mut VisualTestContext, from: (f32, f32), to: (f32, f32)) {
    let at = |(x, y)| point(px(x), px(y));
    cx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::default());
}

type Outcomes = Rc<RefCell<Vec<&'static str>>>;

fn open(
    host: Rc<Stand>,
    cx: &mut TestAppContext,
) -> (gpui::Entity<Overlay>, Outcomes, &mut VisualTestContext) {
    let outcomes = Outcomes::default();
    let seen = outcomes.clone();
    let frame = Arc::new(Frame {
        image: RgbaImage::new(800, 600),
        scale: 1.0,
        origin: (0, 0),
        points: (800, 600),
        display_id: 1,
        windows: vec![],
    });
    let (overlay, cx) = cx.add_window_view(|_, cx| {
        let on_outcome = move |outcome, _, _: &mut App| {
            seen.borrow_mut().push(match outcome {
                Outcome::Cancel => "cancel",
                Outcome::Copy(..) => "copy",
                Outcome::Save(..) => "save",
                Outcome::Pin { .. } => "pin",
            })
        };
        Overlay::new(frame, host, on_outcome, cx)
    });
    let focus = overlay.read_with(cx, |o, _| o.focus_handle());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.run_until_parked();
    (overlay, outcomes, cx)
}

fn clipboard(cx: &VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|c| c.text())
}

#[gpui::test]
fn enter_copies_without_running_a_plugin(cx: &mut TestAppContext) {
    let host = app(text(&["one", "two"]));
    let (_, outcomes, cx) = open(host.clone(), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    cx.simulate_keystrokes("enter");
    assert_eq!(host.runs.get(), 0);
    assert_eq!(*outcomes.borrow(), ["copy"]);
}

#[gpui::test]
fn return_commits_dimensions_and_finishes_the_capture(cx: &mut TestAppContext) {
    let (overlay, outcomes, cx) = open(app(text(&[])), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    overlay.update(cx, |view, _| view.editing = Some((Field::Width, "320".into())));
    cx.simulate_keystrokes("enter");
    assert_eq!(*outcomes.borrow(), ["copy"]);
}

#[gpui::test]
fn clicking_the_plugin_reads_without_a_success_strip(cx: &mut TestAppContext) {
    let host = app(text(&["one", "two"]));
    let (overlay, outcomes, cx) = open(host.clone(), cx);
    let button = cx.debug_bounds("ocr").unwrap().center();
    cx.simulate_click(button, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(host.runs.get(), 1);
    assert!(overlay.read_with(cx, |o, _| o.reader.as_ref().and_then(Reader::reading).is_some()));
    assert!(cx.debug_bounds("reader-status").is_none());
    assert!(outcomes.borrow().is_empty());
}

#[gpui::test]
fn no_text_keeps_the_explanation(cx: &mut TestAppContext) {
    let (_, _, cx) = open(app(text(&[])), cx);
    cx.simulate_keystrokes("o");
    assert!(cx.debug_bounds("reader-status").is_some());
}

#[gpui::test]
fn escape_leaves_the_text_then_the_capture(cx: &mut TestAppContext) {
    let (overlay, outcomes, cx) = open(app(None), cx);
    cx.simulate_keystrokes("o escape");
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none()));
    assert!(outcomes.borrow().is_empty());
    cx.simulate_keystrokes("escape");
    assert_eq!(*outcomes.borrow(), ["cancel"]);
}

#[gpui::test]
fn the_copy_key_copies_the_image_until_text_is_picked(cx: &mut TestAppContext) {
    let (_, outcomes, cx) = open(app(text(&["hello world"])), cx);
    cx.simulate_keystrokes("o cmd-c");
    assert_eq!(*outcomes.borrow(), ["copy"]);
    drag(cx, (100.0, 110.0), (150.0, 110.0));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx).as_deref(), Some("hello"));
    assert_eq!(*outcomes.borrow(), ["copy", "cancel"]);
}

#[gpui::test]
fn enter_copies_the_image_even_with_text_selected(cx: &mut TestAppContext) {
    let (_, outcomes, cx) = open(app(text(&["one", "two"])), cx);
    cx.simulate_keystrokes("o cmd-a enter");
    assert_eq!(*outcomes.borrow(), ["copy"]);
    assert_eq!(clipboard(cx), None);
}

#[gpui::test]
fn select_all_picks_the_text_and_not_the_screen(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one", "two"])), cx);
    cx.simulate_keystrokes("o");
    cx.simulate_keystrokes("cmd-a");
    let picked = |o: &Overlay| o.reader.as_ref().and_then(Reader::reading).and_then(|r| r.picked());
    assert_eq!(overlay.read_with(cx, |o, _| picked(o)).as_deref(), Some("one\ntwo"));
}

#[gpui::test]
fn a_drag_off_the_text_draws_a_selection_as_before(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("o");
    drag(cx, (300.0, 300.0), (400.0, 350.0));
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none()));
    assert_eq!(overlay.read_with(cx, |o, _| o.selection.rect()), Rect::new(300, 300, 100, 50));
}

#[gpui::test]
fn text_is_picked_where_the_selection_put_it(cx: &mut TestAppContext) {
    let (_, _, cx) = open(app(text(&["hello"])), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    cx.simulate_keystrokes("o");
    drag(cx, (160.0, 130.0), (200.0, 130.0));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx).as_deref(), Some("ello"));
}

#[gpui::test]
fn markup_ends_the_text(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    cx.simulate_keystrokes("o r");
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none() && o.annotating));
}

#[gpui::test]
fn without_a_plugin_enter_copies_the_image(cx: &mut TestAppContext) {
    let host = Stand { actions: vec![], ..Stand::default() };
    let (_, outcomes, cx) = open(Rc::new(host), cx);
    cx.simulate_keystrokes("o enter");
    assert_eq!(*outcomes.borrow(), ["copy"]);
}

#[gpui::test]
fn command_d_is_unbound_even_after_ocr(cx: &mut TestAppContext) {
    let (_, outcomes, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("o cmd-d");
    assert!(outcomes.borrow().is_empty());
}

#[gpui::test]
fn another_selection_ends_the_text(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("o");
    overlay.update(cx, |o, cx| {
        o.selection.set_field(Field::Width, 100);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none()));
}

#[gpui::test]
fn the_size_bar_holds_its_numbers_clear_of_the_tool_bar(cx: &mut TestAppContext) {
    let (_, _, cx) = open(app(None), cx);
    let view = cx.update(|window, _| f32::from(window.viewport_size().width)).min(800.0);
    for (x0, x1) in [(200.0, 600.0), (0.0, 30.0), (400.0, 430.0), (view - 30.0, view)] {
        cx.simulate_keystrokes("s");
        drag(cx, (x0, 200.0), (x1, 400.0));
        let [bar, last, tools] = ["size-bar", "ratio", "tools"]
            .map(|name| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")));
        assert!(bar.left() >= px(0.0), "{bar:?}");
        assert!(last.right() <= bar.right(), "{last:?} in {bar:?}");
        assert!(bar.right() <= tools.left() || bar.left() >= tools.right(), "{bar:?} {tools:?}");
    }
}

#[test]
fn a_small_selection_at_either_edge_leaves_the_size_bar_room() {
    for (x0, x1) in [(0.0, 30.0), (700.0, 730.0), (1390.0, 1440.0), (1100.0, 1410.0)] {
        let tools = toolbar::left(x0, x1, 1440.0);
        let (anchor, x) = size_bar_anchor(x0, x1, 1440.0);
        let left = if anchor == Anchor::TopRight { x - SIZE_BAR_ROOM } else { x };
        let right = left + SIZE_BAR_ROOM;
        assert!(left >= 0.0 && right <= 1440.0, "{x0}..{x1}: {left}");
        assert!(right <= tools || left >= tools + toolbar::WIDTH, "{x0}..{x1}: {left}");
    }
}

#[gpui::test]
fn another_plugin_supplies_its_own_button_and_key(cx: &mut TestAppContext) {
    static EXTRA: oculi_plugin::Action = oculi_plugin::Action {
        id: "extra-action",
        label: "Extra",
        shortcut: Some("cmd-shift-j"),
        icon: include_bytes!("../../icons/plugins.svg"),
        model: None,
    };
    let host = Rc::new(Stand {
        actions: vec![PluginAction { plugin: "extra", action: &EXTRA }],
        ..Stand::default()
    });
    let (_, _, cx) = open(host.clone(), cx);
    assert!(cx.debug_bounds("ocr").is_none());
    cx.simulate_keystrokes("o j");
    assert_eq!(host.runs.get(), 0);
    cx.simulate_keystrokes("cmd-shift-j");
    assert_eq!(host.runs.get(), 1);
    cx.simulate_keystrokes("escape");
    let button = cx.debug_bounds("extra-action").unwrap().center();
    cx.simulate_click(button, Modifiers::default());
    assert_eq!(host.runs.get(), 2);
}
