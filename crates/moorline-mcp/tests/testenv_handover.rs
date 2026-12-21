//! On the docker testenv: the bridge works with a headless app (questions refused at once), a
//! window that starts while a command runs takes the endpoint over only after that command ends,
//! and the bridge follows the window, whose feed now gets the questions. Both apps run the real
//! agent on the real backends (see `chain/mod.rs`). Remote files are named `i3-*`.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -- --ignored

mod chain;
mod common;

use chain::CLAUDE_CODE;
use chain::support::{E2e, TARGET_A};
use common::bridge_process::*;
use common::*;
use moorline_api::agent::AgentMode;
use moorline_mcp::ipc::{IpcServer, ServeEnd};
use moorline_testkit::ScriptedApprover;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// How long the command in flight runs on the server.
const IN_FLIGHT_SECS: u64 = 4;
/// Well inside the command's run, even counting the probe's own round trip: the window's bind
/// must still be waiting then.
const STILL_RUNNING_AFTER: Duration = Duration::from_secs(2);

fn body(result: &CallToolResult, ok: bool) -> Value {
    let body = text(result);
    assert_eq!(result.is_error, Some(!ok), "{body}");
    body
}

/// Tools Claude Code called in `e2e`'s app, oldest first.
async fn audited_tools(e2e: &E2e) -> Vec<String> {
    let records = e2e.audit_records().await;
    assert!(records.iter().all(|record| record.client == CLAUDE_CODE));
    records.into_iter().map(|record| record.tool).collect()
}

/// `exec` of `id -un` with `sudo`: Dangerous, so it always asks.
fn as_root() -> Value {
    json!({"host": TARGET_A, "command": "id -un", "sudo": true})
}

/// The headless app answers reads and refuses a question at once, saying nobody saw it.
async fn the_headless_app_reads_and_refuses_questions(bridge: &Bridge) {
    let status = bridge.call("host_status", json!({"host": TARGET_A})).await;
    assert_eq!(body(&status, true)["docker_available"], true);
    let refused = bridge.call("exec", as_root()).await;
    let refused = body(&refused, false);
    assert_eq!(refused["kind"], "user_denied", "{refused}");
    let message = refused["message"].as_str().unwrap_or_default();
    assert!(message.contains("runs in the background"), "{refused}");
}

/// Starts a command that leaves `marker` and then runs a few seconds; returns once it runs, with
/// the moment it was seen running.
async fn start_a_slow_command(
    bridge: &Bridge,
    headless: &E2e,
    marker: &str,
) -> (JoinHandle<CallToolResult>, Instant) {
    let command = format!("touch {marker} && sleep {IN_FLIGHT_SECS} && echo slept");
    let in_flight = bridge.spawn_call("exec", json!({"host": TARGET_A, "command": command}));
    let running =
        format!("for i in $(seq 100); do test -e {marker} && exit 0; sleep 0.1; done; exit 1");
    let probe = headless.sh(TARGET_A, &running).await;
    assert_eq!(probe.exit_code, Some(0), "the command runs");
    (in_flight, Instant::now())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_window_takes_over_from_the_headless_app_after_the_command_in_flight() {
    // Headless: nobody can answer, every question is refused (moorline-app's RefusingApprover).
    let headless = E2e::with_mode(Arc::new(ScriptedApprover::denying()), AgentMode::Bypass).await;
    let window_feed = Arc::new(ScriptedApprover::allowing());
    let window = E2e::with_mode(window_feed.clone(), AgentMode::Bypass).await;
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let server = IpcServer::bind(config(&sandbox, &token, true))
        .await
        .unwrap();
    let served_headless = Served::serve(server, headless.agent.clone());
    let bridge = Bridge::start(&sandbox, sessions(), CLAUDE_CODE).await;
    the_headless_app_reads_and_refuses_questions(&bridge).await;

    let marker = format!("/tmp/i3-handover-{:08x}", rand::random::<u32>());
    let (in_flight, running_since) = start_a_slow_command(&bridge, &headless, &marker).await;
    let window_config = config(&sandbox, &token, false);
    let window_bind = tokio::spawn(async move {
        let server = IpcServer::bind(window_config).await;
        (server, Instant::now())
    });
    tokio::time::sleep_until((running_since + STILL_RUNNING_AFTER).into()).await;
    assert!(
        !window_bind.is_finished(),
        "the window waits while the command runs"
    );
    let slept = in_flight.await.unwrap();
    let answered_at = Instant::now();
    let (window_server, bound_at) = tokio::time::timeout(WAIT, window_bind)
        .await
        .unwrap()
        .unwrap();
    let window_server = window_server.unwrap();
    // The answer and the handover race to this test by milliseconds; the bind cannot have ended
    // long before the command did.
    assert!(
        bound_at + Duration::from_secs(1) >= answered_at,
        "the window bound {:?} before the command's answer",
        answered_at.saturating_duration_since(bound_at)
    );
    let ended_in_headless = "it ran to its end in the headless app";
    assert_eq!(
        body(&slept, true)["stdout"],
        "slept\n",
        "{ended_in_headless}"
    );
    let end = tokio::time::timeout(WAIT, served_headless.task).await;
    assert_eq!(end.unwrap().unwrap(), ServeEnd::HandedOver);
    let served_window = Served::serve(window_server, window.agent.clone());

    let whoami = body(&bridge.call("exec", as_root()).await, true);
    assert_eq!(whoami["stdout"], "root\n", "the window's feed allowed it");
    assert_eq!(window_feed.requests().len(), 1);
    let headless_calls = audited_tools(&headless).await;
    assert_eq!(headless_calls, ["host_status", "exec", "exec"]);
    assert_eq!(audited_tools(&window).await, ["exec"]);
    headless.sh(TARGET_A, &format!("rm -f {marker}")).await;
    bridge.stop().await;
    served_window.shut_down().await;
}
