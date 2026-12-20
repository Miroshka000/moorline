//! The view on the real terminal backends of `moorline-term` (P5): the wezterm model, bash in a
//! local pty and the built-in TUI profiles. vim, nano and less from this machine get their
//! buttons, and each quits through its own button.
//!
//! ```text
//! cargo test -p moorline-ui-term --features local-shell --test local_backends -- --ignored
//! ```
//!
//! On Windows the shell and the apps come from Git for Windows in its default folder.

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_term::{PtyShells, TuiProfileSet, WeztermTerminals};
use moorline_testkit::fake_core;
use moorline_ui_term::{TerminalSource, TerminalView};
use std::sync::Arc;
use std::time::Duration;
use support::{open, run, screen, settle, wait_for};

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

#[gpui::test]
#[ignore = "needs bash, vim, nano and less on this machine"]
fn full_screen_apps_get_their_buttons_on_the_real_backends(cx: &mut TestAppContext) {
    let runtime = support::runtime();
    let _rt = runtime.enter();
    let core = Core {
        terminals: Arc::new(WeztermTerminals::new()),
        local_shells: Arc::new(PtyShells::new()),
        tui_profiles: Arc::new(TuiProfileSet::builtin()),
        ..fake_core()
    };
    let source = TerminalSource::Local {
        program: Some(SHELL.to_owned()),
        cwd: None,
    };
    let (view, cx) = open(cx, core, source);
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
        run(cx, command);
        wait_for(cx, &format!("the {app} buttons"), WAIT, |cx| {
            profile(&view, cx).as_deref() == Some(app)
        });
        press(&view, cx, quit);
        wait_for(cx, &format!("{app} to quit"), WAIT, |cx| {
            profile(&view, cx).is_none()
        });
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
