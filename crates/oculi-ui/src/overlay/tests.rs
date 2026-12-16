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
                Outcome::Send(_) => "send",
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
fn enter_reads_then_enter_again_takes_the_text(cx: &mut TestAppContext) {
    let host = app(text(&["one", "two"]));
    let (overlay, outcomes, cx) = open(host.clone(), cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(host.runs.get(), 1);
    assert!(overlay.read_with(cx, |o, _| o.reader.is_some()));
    assert!(outcomes.borrow().is_empty(), "the capture stays open");
    cx.simulate_keystrokes("enter");
    assert_eq!(clipboard(cx).as_deref(), Some("one\ntwo"));
    assert_eq!(*outcomes.borrow(), ["cancel"]);
}

#[gpui::test]
fn escape_leaves_the_text_then_the_capture(cx: &mut TestAppContext) {
    let (overlay, outcomes, cx) = open(app(None), cx);
    cx.simulate_keystrokes("enter escape");
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none()));
    assert!(outcomes.borrow().is_empty());
    cx.simulate_keystrokes("escape");
    assert_eq!(*outcomes.borrow(), ["cancel"]);
}

#[gpui::test]
fn the_copy_key_copies_the_image_until_text_is_picked(cx: &mut TestAppContext) {
    let (_, outcomes, cx) = open(app(text(&["hello world"])), cx);
    cx.simulate_keystrokes("enter cmd-c");
    assert_eq!(*outcomes.borrow(), ["copy"]);
    drag(cx, (100.0, 110.0), (150.0, 110.0));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx).as_deref(), Some("hello"));
    assert_eq!(*outcomes.borrow(), ["copy", "cancel"]);
}

#[gpui::test]
fn enter_takes_only_what_is_picked(cx: &mut TestAppContext) {
    let (_, _, cx) = open(app(text(&["one", "two"])), cx);
    cx.simulate_keystrokes("enter");
    drag(cx, (100.0, 150.0), (120.0, 150.0));
    cx.simulate_keystrokes("enter");
    assert_eq!(clipboard(cx).as_deref(), Some("tw"));
}

#[gpui::test]
fn select_all_picks_the_text_and_not_the_screen(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one", "two"])), cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("cmd-a");
    let picked = |o: &Overlay| o.reader.as_ref().and_then(Reader::reading).and_then(|r| r.picked());
    assert_eq!(overlay.read_with(cx, |o, _| picked(o)).as_deref(), Some("one\ntwo"));
}

#[gpui::test]
fn a_drag_off_the_text_draws_a_selection_as_before(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("enter");
    drag(cx, (300.0, 300.0), (400.0, 350.0));
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none()));
    assert_eq!(overlay.read_with(cx, |o, _| o.selection.rect()), Rect::new(300, 300, 100, 50));
}

#[gpui::test]
fn text_is_picked_where_the_selection_put_it(cx: &mut TestAppContext) {
    let (_, _, cx) = open(app(text(&["hello"])), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    cx.simulate_keystrokes("enter");
    drag(cx, (160.0, 130.0), (200.0, 130.0));
    cx.simulate_keystrokes("cmd-c");
    assert_eq!(clipboard(cx).as_deref(), Some("ello"));
}

#[gpui::test]
fn markup_ends_the_text(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    drag(cx, (50.0, 20.0), (600.0, 400.0));
    cx.simulate_keystrokes("enter r");
    assert!(overlay.read_with(cx, |o, _| o.reader.is_none() && o.annotating));
}

#[gpui::test]
fn without_a_plugin_enter_copies_the_image(cx: &mut TestAppContext) {
    let host = Stand { actions: vec![], ..Stand::default() };
    let (_, outcomes, cx) = open(Rc::new(host), cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(*outcomes.borrow(), ["copy"]);
}

#[gpui::test]
fn captures_are_sent_only_with_a_destination_and_text_never_stands_in_the_way(
    cx: &mut TestAppContext,
) {
    let (_, outcomes, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("cmd-d");
    assert!(outcomes.borrow().is_empty());
    cx.update(|_, cx| cx.set_global(crate::CanSend(true)));
    cx.simulate_keystrokes("enter cmd-d");
    assert_eq!(*outcomes.borrow(), ["send"]);
}

#[gpui::test]
fn another_selection_ends_the_text(cx: &mut TestAppContext) {
    let (overlay, _, cx) = open(app(text(&["one"])), cx);
    cx.simulate_keystrokes("enter");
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
