//! The shell ending, reopening and reconnecting, and files dropped on the terminal.

use super::*;

#[gpui::test]
fn an_ended_shell_reopens_with_enter(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    shells.exit(0, Some(3));
    wait_for(cx, "the exit", WAIT, |cx| {
        view.read_with(cx, |view, _| {
            *view.state() == ShellState::Exited { code: Some(3) }
        })
    });
    cx.simulate_keystrokes("enter");
    wait_for(cx, "a second shell", WAIT, |cx| {
        shells.count() == 2 && view.read_with(cx, |view, _| view.state().is_running())
    });
}

#[gpui::test]
fn files_dropped_on_a_local_terminal_are_typed_quoted(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen = events(&view, cx);
    wait_running(&view, cx);
    let dropped = ExternalPaths(vec![PathBuf::from("/tmp/it's $(x).txt")].into());
    view.update_in(cx, |view, window, cx| {
        view.on_drop_files(&dropped, window, cx)
    });
    settle(cx);
    let expected = if cfg!(windows) {
        "'/tmp/it''s $(x).txt' "
    } else {
        "'/tmp/it'\\''s $(x).txt' "
    };
    assert_eq!(shells.typed(0), expected);
    let typed = TerminalEvent::FilesDropped {
        paths: vec![PathBuf::from("/tmp/it's $(x).txt")],
        target: DropTarget::Local { cwd: None },
    };
    assert!(seen.borrow().contains(&typed), "the app hears of it too");
}

#[gpui::test]
fn files_dropped_on_a_remote_terminal_go_to_the_app(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder()
        .terminals(FakeTerminalFactory::blank())
        .build();
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    let seen = events(&view, cx);
    wait_running(&view, cx);
    let session = view.read_with(cx, |view, _| view.session()).unwrap();
    let dropped = ExternalPaths(vec![PathBuf::from("/tmp/a b.txt")].into());
    view.update_in(cx, |view, window, cx| {
        view.on_drop_files(&dropped, window, cx)
    });
    settle(cx);
    let upload = TerminalEvent::FilesDropped {
        paths: vec![PathBuf::from("/tmp/a b.txt")],
        target: DropTarget::Remote { session, cwd: None },
    };
    assert!(seen.borrow().contains(&upload));
}

#[gpui::test]
fn remote_terminals_reopen_after_a_reconnect(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder()
        .terminals(FakeTerminalFactory::blank())
        .build();
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    wait_running(&view, cx);
    let session = view.read_with(cx, |view, _| view.session()).unwrap();
    let generation = view.read_with(cx, |view, _| view.shell.generation);

    fake.sessions.drop_connection(session).unwrap();
    wait_for(cx, "the shell to reopen", WAIT, |cx| {
        view.read_with(cx, |view, _| {
            view.shell.generation > generation && view.state().is_running()
        })
    });
    assert!(screen(&view, cx).contains("reconnected"));
    assert_eq!(view.read_with(cx, |view, _| view.session()), Some(session));
}

#[gpui::test]
fn a_failed_connection_shows_why_and_retries(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder().build();
    fake.sessions
        .fail_next_connect(WEB_1, KError::Connection("refused".to_owned()));
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    wait_for(cx, "the failure", WAIT, |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.state(), ShellState::Failed { message } if message.contains("refused"))
        })
    });
    view.update_in(cx, |view, window, cx| view.reopen(window, cx));
    wait_running(&view, cx);
}
