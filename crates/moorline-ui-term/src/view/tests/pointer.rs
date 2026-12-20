//! Mouse selection, copy, mouse reports and the wheel.

use super::*;

#[gpui::test]
fn mouse_selects_copies_and_reports_to_full_screen_apps(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "hello world\r\n");
    wait_for(cx, "the text", WAIT, |cx| {
        screen(&view, cx).contains("hello")
    });

    let start = cell(&view, cx, 0, 0);
    let end = cell(&view, cx, 0, 4);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.dispatch_action(Copy);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("hello")
    );

    // Click reporting with SGR coordinates; Shift keeps the mouse local.
    shells.print(0, "\x1b[?1000h\x1b[?1006h");
    settle(cx);
    let before = shells.typed(0).len();
    let target = cell(&view, cx, 2, 3);
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(&shells.typed(0)[before..], "\x1b[<0;4;3M\x1b[<0;4;3m");
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_click(target, shift);
    assert_eq!(shells.typed(0).len(), before + 18, "no report with Shift");
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn ctrl_c_copies_a_selection_and_interrupts_without_one(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "copy me\r\n");
    wait_for(cx, "the text", WAIT, |cx| {
        screen(&view, cx).contains("copy me")
    });

    let start = cell(&view, cx, 0, 0);
    let end = cell(&view, cx, 0, 3);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("copy")
    );
    assert_eq!(shells.typed(0), "");
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(
        shells.typed(0),
        "\x03",
        "the selection is gone, Ctrl+C interrupts"
    );
}

#[gpui::test]
fn wheel_scrolls_back_or_sends_arrows_in_full_screen_apps(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let lines: String = (1..=200).map(|n| format!("line {n}\r\n")).collect();
    shells.print(0, &lines);
    wait_for(cx, "the lines", WAIT, |cx| {
        screen(&view, cx).contains("line 200")
    });

    let middle = cell(&view, cx, 3, 3);
    let wheel = |lines: f32| ScrollEvent {
        position: middle,
        delta: ScrollDelta::Lines(point(0., lines)),
        ..ScrollEvent::default()
    };
    cx.simulate_event(wheel(3.0));
    assert_eq!(
        view.read_with(cx, |view, _| view.model.lock().scroll_offset()),
        3
    );
    cx.simulate_input("x");
    assert_eq!(
        view.read_with(cx, |view, _| view.model.lock().scroll_offset()),
        0,
        "typing returns to the live screen"
    );

    shells.print(0, "\x1b[?1049h");
    settle(cx);
    let before = shells.typed(0).len();
    cx.simulate_event(wheel(2.0));
    assert_eq!(&shells.typed(0)[before..], "\x1b[A\x1b[A");
}
