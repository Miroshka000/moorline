//! Questions over the terminal: multi-line paste and links; notifications.

use super::*;

#[gpui::test]
fn multi_line_paste_asks_unless_the_shell_brackets_it(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.write_to_clipboard(ClipboardItem::new_string("echo a\necho b\n".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    assert_eq!(shells.typed(0), "", "nothing runs before the answer");
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Paste(_)))));
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert_eq!(shells.typed(0), "echo a\recho b\r");

    shells.print(0, "\x1b[?2004h");
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert!(shells.typed(0).ends_with("\x1b[200~one\rtwo\x1b[201~"));

    cx.write_to_clipboard(ClipboardItem::new_string(
        "x\u{1b}[201~; rm -rf ~".to_owned(),
    ));
    cx.dispatch_action(Paste);
    settle(cx);
    assert!(
        shells
            .typed(0)
            .ends_with("\x1b[200~x[201~; rm -rf ~\x1b[201~"),
        "an ESC in the clipboard cannot end the bracket early"
    );
}

#[gpui::test]
fn links_open_only_after_the_url_was_shown(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(
        0,
        "\x1b]8;;https://example.com/hidden\x1b\\click me\x1b]8;;\x1b\\\r\n\
         see https://example.com/plain now\r\n\
         \x1b]8;;file:///etc/passwd\x1b\\local\x1b]8;;\x1b\\\r\n",
    );
    wait_for(cx, "the links", WAIT, |cx| {
        screen(&view, cx).contains("local")
    });

    // OSC 8: the target is hidden, so the click only shows it.
    let hidden = cell(&view, cx, 0, 2);
    cx.simulate_mouse_move(hidden, None, link_modifiers());
    assert!(view.read_with(cx, |view, _| view.pointer.hovered_link.is_some()));
    cx.simulate_click(hidden, link_modifiers());
    assert_eq!(cx.opened_url(), None);
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Link(_)))));
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/hidden")
    );

    // A printed URL is its own target: it opens at once.
    let plain = cell(&view, cx, 1, 10);
    cx.simulate_click(plain, link_modifiers());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );

    // Anything but http(s) never opens.
    let file = cell(&view, cx, 2, 1);
    cx.simulate_click(file, link_modifiers());
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );

    // Without the modifier a click selects instead.
    cx.simulate_click(plain, Modifiers::default());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );
}

#[gpui::test]
fn notifications_are_rate_limited(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen = events(&view, cx);
    wait_running(&view, cx);

    shells.print(
        0,
        "\x1b]9;first\x07\x1b]9;second\x07\x1b]777;notify;Build;done\x07",
    );
    wait_for(cx, "a notification", WAIT, |_| {
        seen.borrow()
            .iter()
            .any(|e| matches!(e, TerminalEvent::Notified { .. }))
    });
    let notified: Vec<TerminalEvent> = seen
        .borrow()
        .iter()
        .filter(|e| matches!(e, TerminalEvent::Notified { .. }))
        .cloned()
        .collect();
    assert_eq!(
        notified,
        vec![TerminalEvent::Notified {
            title: String::new(),
            body: "first".to_owned()
        }]
    );
}
