//! OSC 52 clipboard writes from the remote: asked, kept as asked, answered from the keyboard.

use super::*;

#[gpui::test]
fn clipboard_writes_wait_for_the_user(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    // "hello", base64.
    shells.print(0, "\x1b]52;c;aGVsbG8=\x07");
    wait_for(cx, "the clipboard question", WAIT, |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.prompt, Some(Prompt::Clipboard { .. }))
        })
    });
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("before")
    );
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("before"),
        "Enter typed into the shell does not answer the remote's question"
    );
    arm(cx);
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("hello")
    );

    // The remote cannot push aside a question the user is answering.
    cx.write_to_clipboard(ClipboardItem::new_string("echo 1\necho 2".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    shells.print(0, "\x1b]52;c;ZXZpbA==\x07");
    settle(cx);
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Paste(_)))));
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert!(shells.typed(0).ends_with("echo 1\recho 2"));

    // A question nobody answers expires.
    cx.write_to_clipboard(ClipboardItem::new_string("kept".to_owned()));
    shells.print(0, "\x1b]52;c;d29ybGQ=\x07");
    wait_for(cx, "the second question", WAIT, |cx| {
        view.read_with(cx, |view, _| view.prompt.is_some())
    });
    cx.executor().advance_clock(Duration::from_secs(31));
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("kept")
    );
}

/// A second write from the remote cannot swap the text of the question under the user's click.
#[gpui::test]
fn an_open_clipboard_question_keeps_its_text(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    // "first", then "second" while the question about "first" is open.
    shells.print(0, "\x1b]52;c;Zmlyc3Q=\x07");
    wait_for(cx, "the question", WAIT, |cx| {
        view.read_with(cx, |view, _| view.prompt.is_some())
    });
    shells.print(0, "\x1b]52;c;c2Vjb25k\x07done\r\n");
    wait_for(cx, "the second write", WAIT, |cx| {
        screen(&view, cx).contains("done")
    });
    let asked = view.read_with(cx, |view, _| match &view.prompt {
        Some(Prompt::Clipboard { text, .. }) => text.clone(),
        _ => String::new(),
    });
    assert_eq!(asked, "first");
    arm(cx);
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(clipboard(cx).as_deref(), Some("first"));
}

/// The remote's question leaves the focus with the shell; a chord declines it, and without a
/// question the answer chords go to the shell like any key.
#[gpui::test]
fn a_chord_declines_the_remote_question(cx: &mut TestAppContext) {
    let (accept, decline) = if cfg!(target_os = "macos") {
        ("cmd-enter", "cmd-backspace")
    } else {
        ("ctrl-shift-enter", "ctrl-shift-backspace")
    };
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    shells.print(0, "\x1b]52;c;aGVsbG8=\x07");
    wait_for(cx, "the question", WAIT, |cx| {
        view.read_with(cx, |view, _| view.prompt.is_some())
    });
    cx.simulate_keystrokes(decline);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert_eq!(clipboard(cx).as_deref(), Some("before"));
    assert_eq!(
        shells.typed(0),
        "",
        "the answer is not typed into the shell"
    );

    cx.dispatch_action(DismissPrompt);
    cx.simulate_keystrokes(accept);
    settle(cx);
    if !cfg!(target_os = "macos") {
        assert_eq!(
            shells.typed(0),
            "\r",
            "Ctrl+Shift+Enter is Enter to the shell"
        );
    }
}

/// A "yes" in the first moments of the remote's question does nothing: a double click or a
/// repeated chord meant for the question before cannot allow the one that took its place.
#[gpui::test]
fn a_remote_question_takes_no_yes_before_it_arms(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    shells.print(0, "\x1b]52;c;aGVsbG8=\x07");
    wait_for(cx, "the question", WAIT, |cx| {
        view.read_with(cx, |view, _| view.prompt.is_some())
    });
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_some()));
    assert_eq!(clipboard(cx).as_deref(), Some("before"));
    arm(cx);
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(clipboard(cx).as_deref(), Some("hello"));
}
