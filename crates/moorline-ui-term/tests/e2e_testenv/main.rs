//! e2e against the docker testenv: a real bash on `target-a` in a real remote pty, reached with
//! the system `ssh -tt` (see `ssh_shells.rs`), drawn by the view on the fake model and profiles,
//! or on those of `moorline-term` (P5) with the `local-shell` feature.
//! Typing and output, the TUI bar over a real full-screen app (busybox `vi`), the multi-line paste
//! question in a shell without bracketed paste, an OSC 52 write from the server and 100k lines
//! of scrollback. Nothing is written on the server.
//!
//! ```text
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ui-term -- --ignored
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ui-term --features local-shell \
//!     --test e2e_testenv -- --ignored
//! ```

mod ssh_shells;
#[path = "../support/mod.rs"]
mod support;

use gpui::{ClipboardItem, TestAppContext};
use moorline_api::core::Core;
use moorline_testkit::env::{Server, TestEnv};
use moorline_testkit::fake_core;
use moorline_ui_term::{ConfirmPrompt, Paste, ScrollToTop, TerminalSource};
use ssh_shells::SshShells;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{open, run, screen, settle, wait_for};

const LOGIN: Duration = Duration::from_secs(60);
const COMMAND: Duration = Duration::from_secs(30);
/// The pty over pipes has no size; full-screen apps need one.
const STTY: &str = "stty rows 30 cols 100";

fn core_on(server: Server) -> Core {
    let env = TestEnv::from_env();
    let core = Core {
        local_shells: Arc::new(SshShells::new(&env, server)),
        ..fake_core()
    };
    with_terminal_backends(core)
}

/// The model and TUI profiles of `moorline-term` (P5).
#[cfg(feature = "local-shell")]
fn with_terminal_backends(core: Core) -> Core {
    Core {
        terminals: Arc::new(moorline_term::WeztermTerminals::new()),
        tui_profiles: Arc::new(moorline_term::TuiProfileSet::builtin()),
        ..core
    }
}

/// The fake model (blank screen) and the fake TUI profiles.
#[cfg(not(feature = "local-shell"))]
fn with_terminal_backends(core: Core) -> Core {
    Core {
        terminals: Arc::new(moorline_testkit::FakeTerminalFactory::blank()),
        ..core
    }
}

/// Opens a terminal on target-a and waits for the bash prompt.
macro_rules! logged_in {
    ($cx:ident, $view:ident) => {
        let runtime = support::runtime();
        let _rt = runtime.enter();
        runtime
            .block_on(TestEnv::from_env().wait_ready(LOGIN))
            .expect("testenv is up");
        let ($view, $cx) = open($cx, core_on(Server::TargetA), TerminalSource::local());
        wait_for($cx, "the bash prompt", LOGIN, |cx| {
            screen(&$view, cx).contains("tester@target-a")
        });
    };
}

#[gpui::test]
#[ignore = "needs testenv"]
fn typing_runs_commands_on_the_server(cx: &mut TestAppContext) {
    logged_in!(cx, view);
    run(cx, "echo p8-$((6*7)) $TERM");
    wait_for(cx, "the command output", COMMAND, |cx| {
        screen(&view, cx).contains("p8-42 xterm-256color")
    });
}

#[gpui::test]
#[ignore = "needs testenv"]
fn the_tui_bar_drives_a_real_full_screen_app(cx: &mut TestAppContext) {
    logged_in!(cx, view);
    run(cx, STTY);
    // Opened read-only in effect: the bar's Quit leaves without writing.
    run(cx, "busybox vi /etc/hostname");
    wait_for(cx, "the vi buttons", COMMAND, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("vim".to_owned())
    });
    let quit = view.read_with(cx, |view, _| {
        view.tui_profile()
            .and_then(|p| p.buttons.iter().position(|b| b.label == "Quit"))
            .expect("the vim profile has Quit")
    });
    view.update(cx, |view, cx| view.press_tui_button(quit, cx));
    // The view pauses after Esc on its own clock; the test clock is simulated, so let the
    // same pause pass for real before the rest goes out.
    cx.run_until_parked();
    std::thread::sleep(Duration::from_millis(200));
    wait_for(cx, "vi to quit", COMMAND, |cx| {
        view.read_with(cx, |view, _| view.tui_profile().is_none())
    });
    run(cx, "echo p8-after-vi");
    wait_for(cx, "the shell again", COMMAND, |cx| {
        screen(&view, cx).matches("p8-after-vi").count() >= 2
    });
}

#[gpui::test]
#[ignore = "needs testenv"]
fn multi_line_paste_waits_for_the_user_in_plain_sh(cx: &mut TestAppContext) {
    logged_in!(cx, view);
    // dash has no bracketed paste: every pasted line would run at once.
    run(cx, "exec sh");
    // Typed ahead, the next line can be lost while bash hands the terminal to sh.
    wait_for(cx, "the sh prompt", COMMAND, |cx| {
        screen(&view, cx).lines().any(|line| line.trim_end() == "$")
    });
    run(cx, "echo p8-in-sh");
    wait_for(cx, "sh", COMMAND, |cx| {
        screen(&view, cx).contains("p8-in-sh")
    });

    cx.write_to_clipboard(ClipboardItem::new_string(
        "echo p8-first\necho p8-second\n".to_owned(),
    ));
    cx.dispatch_action(Paste);
    let asked = Instant::now();
    while asked.elapsed() < Duration::from_secs(2) {
        settle(cx);
    }
    assert!(
        !screen(&view, cx).contains("p8-second"),
        "nothing runs before the answer"
    );
    cx.dispatch_action(ConfirmPrompt);
    wait_for(cx, "both lines to run", COMMAND, |cx| {
        let text = screen(&view, cx);
        text.matches("p8-first").count() >= 2 && text.matches("p8-second").count() >= 2
    });
}

#[gpui::test]
#[ignore = "needs testenv"]
fn a_clipboard_write_from_the_server_needs_an_answer(cx: &mut TestAppContext) {
    logged_in!(cx, view);
    cx.write_to_clipboard(ClipboardItem::new_string("p8-before".to_owned()));
    run(
        cx,
        r#"printf '\033]52;c;%s\007' "$(printf p8-from-server | base64)"; echo p8-sent"#,
    );
    wait_for(cx, "the write", COMMAND, |cx| {
        screen(&view, cx).matches("p8-sent").count() >= 2
    });
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some("p8-before")
    );
    // The question takes a "yes" once it has been on screen a moment.
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .as_deref(),
        Some("p8-from-server")
    );
}

#[gpui::test]
#[ignore = "needs testenv"]
fn hundred_thousand_lines_scroll_without_stalls(cx: &mut TestAppContext) {
    logged_in!(cx, view);
    let started = Instant::now();
    run(cx, "seq 1 100000; echo p8-seq-done");
    wait_for(cx, "seq to finish", Duration::from_secs(120), |cx| {
        screen(&view, cx)
            .lines()
            .any(|line| line.trim_end() == "p8-seq-done")
    });
    let arrived = started.elapsed();

    let scrollback = view.read_with(cx, |view, _| view.scrollback_len());
    let mut slowest = Duration::ZERO;
    let steps = 100;
    for step in 0..=steps {
        view.update(cx, |view, cx| view.scroll_to(scrollback * step / steps, cx));
        let frame = Instant::now();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        slowest = slowest.max(frame.elapsed());
    }
    cx.dispatch_action(ScrollToTop);
    settle(cx);
    println!(
        "seq 1 100000 over ssh: {arrived:?} to arrive, {scrollback} lines of scrollback, \
         slowest frame while scrolling {slowest:?}"
    );
    assert!(scrollback >= 99_000, "scrollback {scrollback}");
    assert!(
        slowest < Duration::from_millis(250),
        "slowest frame {slowest:?}"
    );
}
