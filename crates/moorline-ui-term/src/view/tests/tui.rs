//! The TUI button bar over full-screen apps.

use super::*;

#[gpui::test]
fn tui_buttons_follow_the_command_on_the_prompt_line(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    // The shell echoed the typed command; Enter runs it and nano opens the alternate screen.
    shells.print(0, "deploy@web-1:~$ nano /etc/hosts");
    settle(cx);
    cx.simulate_keystrokes("enter");
    shells.print(0, "\r\n\x1b[?1049h  GNU nano  ");
    wait_for(cx, "the nano buttons", WAIT, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("nano".to_owned())
    });
    let before = shells.typed(0).len();
    view.update(cx, |view, cx| view.press_tui_button(0, cx));
    settle(cx);
    assert_eq!(
        &shells.typed(0).as_bytes()[before..],
        b"\x0f",
        "Save is Ctrl+O"
    );

    shells.print(0, "\x1b[?1049l");
    wait_for(cx, "the bar to go away", WAIT, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().is_none())
    });
}

#[gpui::test]
fn a_lone_escape_from_a_tui_button_is_sent_apart(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    // Fast typing: Enter goes out before the echo; the typed text still names the app.
    cx.simulate_input("vim notes.txt");
    cx.simulate_keystrokes("enter");
    shells.print(0, "\x1b[?1049h");
    wait_for(cx, "the vim buttons", WAIT, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("vim".to_owned())
    });
    let quit = view.read_with(cx, |view, _| {
        view.tui_profile()
            .and_then(|p| p.buttons.iter().position(|b| b.keys == "Esc :q Enter"))
            .unwrap()
    });
    let before = shells.typed(0).len();
    view.update(cx, |view, cx| view.press_tui_button(quit, cx));
    cx.run_until_parked();
    assert_eq!(&shells.typed(0)[before..], "\x1b", "Escape goes out alone");
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(&shells.typed(0)[before..], "\x1b:q\r");
}

#[gpui::test]
fn secondary_buttons_wait_in_the_more_menu(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "$ nano notes.txt");
    settle(cx);
    cx.simulate_keystrokes("enter");
    shells.print(0, "\r\n\x1b[?1049h  GNU nano  ");
    wait_for(cx, "the nano buttons", WAIT, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("nano".to_owned())
    });

    let more = cx
        .debug_bounds(TUI_MORE_SELECTOR)
        .expect("nano has a secondary button");
    let before = shells.typed(0).len();
    cx.simulate_click(more.center(), Modifiers::default());
    settle(cx);
    // The menu has the focus: the keys pick its first item instead of reaching nano.
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(&shells.typed(0)[before..], "\x15", "Paste is Ctrl+U");
}
