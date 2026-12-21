//! Terminal throughput on the real stack: a testenv shell prints 100 000 lines through russh,
//! the wezterm model and the terminal view while the window keeps drawing frames. Prints the
//! time to the last line and the slowest frame; fails only on a hang. Run with
//! `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-app real_terminal -- --ignored --nocapture`.

use super::real_app::{open_real_app, settle_real};
use super::*;
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::model::{IdentityKind, KnownHost};
use moorline_api::secret::Secret;
use moorline_testkit::env::{Server, TestEnv, USER};
use std::time::Instant;

/// Lines the shell prints.
const LINES: u32 = 100_000;
/// Longer than this is a hang, not a slow machine.
const OUTPUT_LIMIT: Duration = Duration::from_secs(120);
const FRAME_LIMIT: Duration = Duration::from_secs(2);

#[gpui::test]
#[ignore = "needs testenv"]
fn a_hundred_thousand_lines_reach_the_screen_while_frames_keep_coming(cx: &mut TestAppContext) {
    let env = TestEnv::from_env();
    let (app, cx) = open_real_app(cx);
    let _entered = app.runtime.enter();
    // No clicks: element selectors exist only in debug builds, and this test also runs in
    // release (`cargo test --release`) to measure.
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
    let ready =
        |cx: &mut VisualTestContext| cx.read(|cx| terminal.read(cx).screen_text().contains('$'));
    assert!(settle_real(cx, ready), "the prompt shows");

    cx.simulate_input(&format!("seq 1 {LINES}; echo i2-perf-$((40+2))"));
    // The clock starts at Enter: in a test the keystroke already runs the tasks it wakes.
    let started = Instant::now();
    cx.simulate_keystrokes("enter");
    let (mut slowest_draw, mut slowest_tasks, mut frames) = (Duration::ZERO, Duration::ZERO, 0u32);
    loop {
        let drawing = Instant::now();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        slowest_draw = slowest_draw.max(drawing.elapsed());
        frames += 1;
        // In the test the backends' output tasks run here too; in the app they are off the UI
        // thread, so this is an upper bound of the UI's work per batch.
        let working = Instant::now();
        cx.run_until_parked();
        slowest_tasks = slowest_tasks.max(working.elapsed());
        let done = cx.read(|cx| terminal.read(cx).screen_text().contains("i2-perf-42"));
        if done {
            break;
        }
        assert!(started.elapsed() < OUTPUT_LIMIT, "the output never ended");
        std::thread::sleep(Duration::from_millis(16));
    }
    let total = started.elapsed();
    let scrollback = cx.read(|cx| terminal.read(cx).scrollback_len());
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    eprintln!(
        "I2 terminal: {LINES} lines in {:.2} s, {frames} frames, slowest draw {:.1} ms, \
         slowest batch of tasks {:.1} ms, scrollback {scrollback}",
        total.as_secs_f64(),
        ms(slowest_draw),
        ms(slowest_tasks)
    );
    let slowest = slowest_draw;
    assert!(slowest < FRAME_LIMIT, "a frame took {slowest:?}");
    assert!(
        scrollback >= LINES as usize - 100,
        "the lines are in the scrollback"
    );
}

/// Creates the vault, saves the testenv host with its password and trusts its key (no
/// questions on the way).
pub(super) async fn prepare_host(core: Core, env: &TestEnv) -> moorline_api::KResult<HostId> {
    let password = env.password().map_err(moorline_api::KError::from)?;
    let fingerprint = env
        .host_key_fingerprint(Server::TargetA)
        .map_err(moorline_api::KError::from)?;
    core.vault
        .initialize(Secret::new("i2-perf-master".to_owned()), false)
        .await?;
    let identity = core
        .identities
        .add_identity(
            "i2 perf password".to_owned(),
            IdentityKind::Password,
            None,
            Some(Secret::new(password)),
        )
        .await?;
    let mut host = env.host(Server::TargetA, USER);
    host.label = format!("i2-perf-{}", std::process::id());
    host.identity = Some(identity);
    let id = host.id;
    let endpoint = format!("{}:{}", host.address, host.port);
    core.hosts.upsert_host(host).await?;
    core.known_hosts
        .save(KnownHost {
            host: Some(id),
            endpoint,
            key_type: "ssh-ed25519".to_owned(),
            fingerprint,
            public_key: env
                .host_key(Server::TargetA)
                .map_err(moorline_api::KError::from)?,
            first_seen: chrono::Utc::now(),
        })
        .await?;
    Ok(id)
}
