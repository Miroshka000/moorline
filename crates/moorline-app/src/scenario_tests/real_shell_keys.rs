//! ARCHITECTURE §7 on a real shell: in a focused terminal Ctrl+K, Ctrl+T and Ctrl+D edit and end
//! the testenv's bash line instead of opening the palette, quick connect or a split.

use super::real_app::{open_real_app, settle_real};
use super::real_terminal::prepare_host;
use super::*;
use moorline_testkit::env::TestEnv;

/// Typed, then edited: two Left, Ctrl+K kills `zz`, Ctrl+T swaps `12` into `21`.
const TYPED: &str = "echo i2-12zz";
/// What bash prints once the line was edited by the keys above.
const PRINTED: &str = "i2-21";

#[cfg(not(target_os = "macos"))]
#[gpui::test]
#[ignore = "needs testenv"]
fn ctrl_k_t_d_edit_and_end_a_real_shell_line(cx: &mut TestAppContext) {
    let env = TestEnv::from_env();
    let (app, cx) = open_real_app(cx);
    let _entered = app.runtime.enter();
    let host = app
        .runtime
        .block_on(prepare_host(app.core.clone(), &env))
        .expect("the vault, the host and its key are ready");
    let workspace =
        |cx: &mut VisualTestContext| cx.read(|cx| app.shell.read(cx).workspace().cloned());
    assert!(
        settle_real(cx, |cx| workspace(cx).is_some()),
        "the vault opened"
    );
    let workspace = workspace(cx).expect("the workspace");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_host(host, window, cx)
    });
    let running =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(ShellState::Running);
    assert!(settle_real(cx, running), "the shell runs");
    let terminal = cx
        .read(|cx| {
            let content = workspace.read(cx).focused_content().cloned();
            content.and_then(|c| c.terminal().cloned())
        })
        .expect("the terminal");
    let screen = |cx: &mut VisualTestContext| cx.read(|cx| terminal.read(cx).screen_text());
    assert!(
        settle_real(cx, |cx| screen(cx).contains('$')),
        "the prompt shows"
    );

    cx.simulate_input(TYPED);
    cx.simulate_keystrokes("left left ctrl-k ctrl-t enter");
    let printed =
        |cx: &mut VisualTestContext| screen(cx).lines().any(|line| line.trim_end() == PRINTED);
    assert!(
        settle_real(cx, printed),
        "bash got Ctrl+K and Ctrl+T: {}",
        screen(cx)
    );
    assert!(
        cx.read(|cx| workspace.read(cx).palette().is_none()),
        "Ctrl+K left the palette closed"
    );

    cx.simulate_keystrokes("ctrl-d");
    let ended = |cx: &mut VisualTestContext| {
        matches!(
            active_pane_state(&workspace, cx),
            Some(ShellState::Exited { .. })
        )
    };
    assert!(settle_real(cx, ended), "Ctrl+D ended bash");
    let panes = cx.read(|cx| workspace.read(cx).tabs().active().map(|tab| tab.grid.len()));
    assert_eq!(panes, Some(1), "Ctrl+D split nothing");
}
