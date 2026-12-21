//! On the docker testenv: the bridge works with a headless app (questions refused at once), a
//! window that starts while a command runs takes the endpoint over only after that command ends,
//! and the bridge follows the window, whose feed now gets the questions. Both apps run the real
//! agent on the real backends (`moorline-agent/tests/support`). Remote files are named `i3-*`.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -- --ignored

mod common;
#[path = "../../moorline-agent/tests/support/mod.rs"]
mod support;

use common::bridge_process::*;
use common::*;
use moorline_api::agent::AgentMode;
use moorline_mcp::ipc::{IpcServer, ServeEnd};
use moorline_testkit::ScriptedApprover;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use std::sync::Arc;

use support::{E2e, TARGET_A};

const CLAUDE_CODE: &str = "claude-code";
/// How long the command in flight runs on the server.
const IN_FLIGHT_SECS: u64 = 3;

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

    let status = body(
        &bridge.call("host_status", json!({"host": TARGET_A})).await,
        true,
    );
    assert_eq!(status["docker_available"], true);
    let root = json!({"host": TARGET_A, "command": "id -un", "sudo": true});
    let refused = body(&bridge.call("exec", root.clone()).await, false);
    assert_eq!(refused["kind"], "user_denied", "{refused}");
    let message = refused["message"].as_str().unwrap();
    assert!(message.contains("runs in the background"), "{refused}");

    let started = format!("/tmp/i3-handover-{:08x}", rand::random::<u32>());
    let slow = json!({"host": TARGET_A, "command": format!("touch {started} && sleep {IN_FLIGHT_SECS} && echo slept")});
    let in_flight = bridge.spawn_call("exec", slow);
    let running =
        format!("for i in $(seq 100); do test -e {started} && exit 0; sleep 0.1; done; exit 1");
    assert_eq!(
        headless.sh(TARGET_A, &running).await.exit_code,
        Some(0),
        "the command runs"
    );

    let window_server = IpcServer::bind(config(&sandbox, &token, false))
        .await
        .unwrap();
    let slept = in_flight.await.unwrap();
    assert_eq!(
        body(&slept, true)["stdout"],
        "slept\n",
        "it ran to its end in the headless app"
    );
    let end = tokio::time::timeout(WAIT, served_headless.task)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(end, ServeEnd::HandedOver);
    let served_window = Served::serve(window_server, window.agent.clone());

    let whoami = body(&bridge.call("exec", root).await, true);
    assert_eq!(
        whoami["stdout"], "root\n",
        "the window's feed allowed it: {whoami}"
    );
    assert_eq!(window_feed.requests().len(), 1);
    assert_eq!(
        audited_tools(&headless).await,
        ["host_status", "exec", "exec"]
    );
    assert_eq!(audited_tools(&window).await, ["exec"]);
    headless.sh(TARGET_A, &format!("rm -f {started}")).await;
    bridge.stop().await;
    served_window.shut_down().await;
}
