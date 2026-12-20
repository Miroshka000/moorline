//! The view on the real terminal backends of `moorline-term` (P5): the wezterm model, local
//! shells in a pty and the built-in TUI profiles. vim, nano and less from this machine get
//! their buttons, and each quits through its own button; so does htop, played back from P5's
//! recording of a real htop session (htop is installed neither here nor on testenv).
//!
//! ```text
//! cargo test -p moorline-ui-term --features local-shell --test local_backends -- --include-ignored
//! ```
//!
//! On Windows the shell and the apps come from Git for Windows in its default folder.

mod replay_shell;
#[path = "../support/mod.rs"]
mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_term::{PtyShells, TuiProfileSet, WeztermTerminals};
use moorline_testkit::fake_core;
use moorline_ui_term::{TerminalSource, TerminalView};
use replay_shell::{Recording, ReplayShells};
use std::sync::Arc;
use std::time::Duration;
use support::{open, run, screen, settle, wait_for};

/// htop 3.4.1 at 80×24, recorded by P5 in a Debian container: first frame, a refresh, `q`.
const HTOP: &[u8] = include_bytes!("../../../moorline-term/tests/streams/htop.bin");
/// Where the recorded htop starts leaving the screen.
const HTOP_LEAVES: &[u8] = b"\r\x1b[J\x1b[?12l";

#[cfg(windows)]
const SHELL: &str = r#""C:\Program Files\Git\usr\bin\bash.exe" --noprofile --norc -i"#;
#[cfg(not(windows))]
const SHELL: &str = "bash --noprofile --norc -i";
const WAIT: Duration = Duration::from_secs(30);

fn profile(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> Option<String> {
    view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
}

/// Presses the bar button labelled `label` and lets its keys (and the pause after Esc) go out.
fn press(view: &Entity<TerminalView>, cx: &mut VisualTestContext, label: &str) {
    let index = view.read_with(cx, |view, _| {
        let buttons = &view.tui_profile().expect("a profile").buttons;
        buttons.iter().position(|b| b.label == label)
    });
    let index = index.unwrap_or_else(|| panic!("no {label} button"));
    view.update(cx, |view, cx| view.press_tui_button(index, cx));
    for _ in 0..20 {
        settle(cx);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The real model and profiles with `local_shells` behind them.
fn real_core(local_shells: Arc<dyn moorline_api::term::LocalShellSpawner>) -> Core {
    Core {
        terminals: Arc::new(WeztermTerminals::new()),
        local_shells,
        tui_profiles: Arc::new(TuiProfileSet::builtin()),
        ..fake_core()
    }
}

/// Runs `command`, waits for the `app` buttons, presses `quit` and waits for the bar to go.
fn quit_through_the_bar(
    view: &Entity<TerminalView>,
    cx: &mut VisualTestContext,
    (command, app, quit): (&str, &str, &str),
) {
    run(cx, command);
    wait_for(cx, &format!("the {app} buttons"), WAIT, |cx| {
        profile(view, cx).as_deref() == Some(app)
    });
    press(view, cx, quit);
    wait_for(cx, &format!("{app} to quit"), WAIT, |cx| {
        profile(view, cx).is_none()
    });
}

#[gpui::test]
#[ignore = "needs bash, vim, nano and less on this machine"]
fn full_screen_apps_get_their_buttons_on_the_real_backends(cx: &mut TestAppContext) {
    let runtime = support::runtime();
    let _rt = runtime.enter();
    let source = TerminalSource::Local {
        program: Some(SHELL.to_owned()),
        cwd: None,
    };
    let (view, cx) = open(cx, real_core(Arc::new(PtyShells::new())), source);
    wait_for(cx, "the bash prompt", WAIT, |cx| {
        screen(&view, cx).contains('$')
    });
    run(cx, "export PATH=/usr/bin:$PATH PS1='p8$ '; cd /tmp");
    wait_for(cx, "the new prompt", WAIT, |cx| {
        screen(&view, cx).contains("p8$ ")
    });

    for (command, app, quit) in [
        ("vim -u NONE p8-vim.txt", "vim", "Quit"),
        ("nano p8-nano.txt", "nano", "Exit"),
        ("ls -la / | less", "less", "Quit"),
    ] {
        quit_through_the_bar(&view, cx, (command, app, quit));
        run(cx, &format!("echo after-{app}"));
        let echoed = format!("\nafter-{app}");
        wait_for(cx, &format!("the shell after {app}"), WAIT, |cx| {
            screen(&view, cx).contains(&echoed)
        });
    }
    run(cx, "rm -f /tmp/p8-vim.txt /tmp/p8-nano.txt; exit");
    wait_for(cx, "the shell to end", WAIT, |cx| {
        view.read_with(cx, |view, _| !view.state().is_running())
    });
}

#[gpui::test]
fn recorded_htop_gets_its_buttons_and_quits_through_them(cx: &mut TestAppContext) {
    let runtime = support::runtime();
    let _rt = runtime.enter();
    let leaves = HTOP
        .windows(HTOP_LEAVES.len())
        .position(|window| window == HTOP_LEAVES)
        .expect("the recording ends with htop leaving the screen");
    let shells = ReplayShells::new(Recording {
        command: "htop",
        running: &HTOP[..leaves],
        quitting: &HTOP[leaves..],
        quit_key: b"q",
    });
    let (view, cx) = open(
        cx,
        real_core(Arc::new(shells.clone())),
        TerminalSource::local(),
    );
    wait_for(cx, "the prompt", WAIT, |cx| {
        screen(&view, cx).contains("p8-replay")
    });
    quit_through_the_bar(&view, cx, ("htop", "htop", "Quit"));
    assert_eq!(
        shells.keys_in_app(),
        b"q",
        "Quit sends the key htop quit on"
    );
    assert!(screen(&view, cx).contains("p8-replay:~$ htop"));
}
