//! Keys, typed text, IME, output and what it reports, the window size and focus.

use super::*;

#[gpui::test]
fn typing_and_keys_reach_the_shell(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.simulate_input("ls -la");
    cx.simulate_keystrokes("enter up ctrl-c tab");
    settle(cx);
    assert_eq!(shells.typed(0), "ls -la\r\x1b[A\x03\t");

    let pty = shells.pty(0);
    assert_eq!(pty.term, "xterm-256color");
    assert!(pty.cols > 0 && pty.rows > 0);
}

#[gpui::test]
fn output_is_shown_and_reported(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen_events = events(&view, cx);
    wait_running(&view, cx);

    shells.print(
        0,
        "hello world\r\n\x1b]0;build: main\x07\x1b]7;file://web-1/srv/my%20app\x07\x07\x1b]133;D;3\x07",
    );
    wait_for(cx, "the output", WAIT, |cx| {
        screen(&view, cx).contains("hello world")
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.title(), "build: main");
        assert_eq!(view.working_directory(), Some("/srv/my app"));
    });
    let seen = seen_events.borrow();
    assert!(seen.contains(&TerminalEvent::TitleChanged("build: main".to_owned())));
    assert!(seen.contains(&TerminalEvent::WorkingDirectoryChanged(
        "/srv/my app".to_owned()
    )));
    assert!(seen.contains(&TerminalEvent::Bell));
    assert!(seen.contains(&TerminalEvent::CommandFinished { exit_code: Some(3) }));
    drop(seen);

    // `Running` may come before the subscription (the shell starts on its own thread); the end
    // comes after it.
    shells.exit(0, Some(0));
    wait_for(cx, "the end of the shell", WAIT, |cx| {
        view.read_with(cx, |view, _| !view.state().is_running())
    });
    let ended = TerminalEvent::StateChanged(ShellState::Exited { code: Some(0) });
    assert!(seen_events.borrow().contains(&ended));
}

#[gpui::test]
fn remote_titles_are_cleaned_and_bells_coalesce(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen = events(&view, cx);
    wait_running(&view, cx);

    shells.print(0, "\x1b]2;invoice\u{202e}fdp.exe\x07\x07\x07\x07\x07ok\r\n");
    wait_for(cx, "the output", WAIT, |cx| {
        screen(&view, cx).contains("ok")
    });
    assert_eq!(
        view.read_with(cx, |view, _| view.title().to_owned()),
        "invoicefdp.exe"
    );
    let bells = seen
        .borrow()
        .iter()
        .filter(|event| **event == TerminalEvent::Bell)
        .count();
    assert_eq!(bells, 1, "a burst of BEL rings once");
}

#[gpui::test]
fn the_shell_follows_the_window_size(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.simulate_resize(size(px(520.), px(330.)));
    settle(cx);
    let grid = view.read_with(cx, |view, _| view.draw.geometry.unwrap());
    let (_, resizes) = shells.received(0);
    assert_eq!(resizes.last(), Some(&(grid.cols, grid.rows)));
    let model_size = view.read_with(cx, |view, _| view.model.lock().size());
    assert_eq!((model_size.cols, model_size.rows), (grid.cols, grid.rows));
}

#[gpui::test]
fn ime_composition_shows_at_the_cursor_and_commits_as_typing(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    view.update_in(cx, |view, window, cx| {
        view.replace_and_mark_text_in_range(None, "ni", None, window, cx);
    });
    settle(cx);
    assert_eq!(shells.typed(0), "", "a composition is not typed yet");
    let shown = view.read_with(cx, |view, _| {
        let frame = view.draw.frame.as_ref().expect("a frame");
        (frame.marked.is_some(), frame.cursor.is_none())
    });
    assert_eq!(shown, (true, true), "the composition replaces the cursor");

    view.update_in(cx, |view, window, cx| {
        view.replace_text_in_range(None, "你好", window, cx);
    });
    settle(cx);
    assert_eq!(shells.typed(0), "你好");
    assert!(view.read_with(cx, |view, _| view.marked_text.is_none()));
}

#[gpui::test]
fn focus_changes_are_reported_when_asked(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "\x1b[?1004h");
    settle(cx);

    cx.update(|window, cx| window.blur(cx));
    settle(cx);
    let handle = view.clone();
    cx.update(|window, cx| window.focus(&handle.focus_handle(cx), cx));
    settle(cx);
    assert_eq!(shells.typed(0), "\x1b[O\x1b[I");
}
