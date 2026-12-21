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

/// Whether the model is still in a full-screen app's modes: alternate screen, mouse reporting.
fn in_app_modes(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> (bool, bool) {
    view.read_with(cx, |view, _| {
        let model = view.model.lock();
        (
            model.is_alt_screen(),
            model.mouse_reporting() != moorline_api::term::MouseReporting::Off,
        )
    })
}

const FULL_SCREEN_APP: &str = "\x1b[?1049h\x1b[?1002h\x1b[?1006h\x1b[?2004hvim";

#[gpui::test]
fn a_reopened_shell_does_not_inherit_a_dead_apps_modes(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, FULL_SCREEN_APP);
    wait_for(cx, "the app's screen", WAIT, |cx| {
        in_app_modes(&view, cx) == (true, true)
    });

    shells.exit(0, None);
    wait_for(cx, "the exit", WAIT, |cx| {
        view.read_with(cx, |view, _| !view.state().is_running())
    });
    view.update_in(cx, |view, window, cx| view.reopen(window, cx));
    wait_for(cx, "a second shell", WAIT, |cx| {
        shells.count() == 2 && view.read_with(cx, |view, _| view.state().is_running())
    });
    assert_eq!(in_app_modes(&view, cx), (false, false));
}

#[gpui::test]
fn a_shell_reopened_after_a_reconnect_starts_on_the_main_screen(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder()
        .terminals(FakeTerminalFactory::blank())
        .build();
    fake.exec.set(
        None,
        "vim",
        moorline_testkit::CannedOutput::stdout(FULL_SCREEN_APP),
    );
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    wait_running(&view, cx);
    cx.simulate_input("vim\n");
    wait_for(cx, "the app's screen", WAIT, |cx| {
        in_app_modes(&view, cx) == (true, true)
    });
    let session = view.read_with(cx, |view, _| view.session()).unwrap();
    let generation = view.read_with(cx, |view, _| view.shell.generation);

    fake.sessions.drop_connection(session).unwrap();
    wait_for(cx, "the shell to reopen", WAIT, |cx| {
        view.read_with(cx, |view, _| {
            view.shell.generation > generation && view.state().is_running()
        })
    });
    assert_eq!(in_app_modes(&view, cx), (false, false));
    assert!(screen(&view, cx).contains("reconnected"));
}
