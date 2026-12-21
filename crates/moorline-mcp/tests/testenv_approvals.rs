//! Questions and cancels through the whole chain on the testenv (see `chain/mod.rs`): a question
//! nobody answers leaves the app's feed when its time is up, one Claude Code gives up on leaves at
//! once, and a command Claude Code gives up on stops on the server. Nothing the questions were
//! about runs. Remote files are named `i3-*`.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -- --ignored

mod chain;
mod common;

use chain::support::{TARGET_A, TARGET_B};
use chain::{CLAUDE_CODE, Chain, run_id};
use common::WAIT;
use moorline_api::agent::{AgentMode, ApprovalOutcome, ToolName};
use moorline_api::model::AuditOutcome;
use moorline_testkit::ScriptedApprover;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A short approval timeout, so the test sees it pass.
const APPROVAL_TIMEOUT_SECS: u32 = 3;

/// A host in "ask" whose questions nobody answers, and a command there that needs one.
async fn unanswered() -> (Chain, Arc<ScriptedApprover>, String, Value) {
    let approver = Arc::new(ScriptedApprover::hanging());
    let chain = Chain::start(AgentMode::Ask, approver.clone()).await;
    chain
        .e2e
        .update_settings(|settings| settings.approval_timeout_secs = APPROVAL_TIMEOUT_SECS)
        .await;
    let marker = format!("/tmp/i3-chain-{}-marker", run_id());
    let touch = json!({"host": TARGET_B, "command": format!("touch {marker}")});
    (chain, approver, marker, touch)
}

async fn assert_not_run(chain: &Chain, marker: &str) {
    let check = format!("test -e {marker} && echo ran || echo clean");
    let left = chain.e2e.sh(TARGET_B, &check).await;
    assert_eq!(left.stdout, "clean\n", "nothing ran");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn an_unanswered_question_leaves_the_app_when_its_time_is_up() {
    let (chain, approver, marker, touch) = unanswered().await;
    let started = Instant::now();
    let error = chain.refused("exec", touch).await;
    let waited = started.elapsed();
    assert_eq!(error["kind"], "approval_timeout", "{error}");
    let timeout = Duration::from_secs(APPROVAL_TIMEOUT_SECS.into());
    assert!(waited >= timeout, "{waited:?}");

    let asked = approver.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let question = &asked[0];
    assert_eq!(
        (question.client.as_str(), question.tool),
        (CLAUDE_CODE, ToolName::Exec)
    );
    assert_eq!(question.hosts[0].label, TARGET_B);
    assert!(question.detail.contains(&marker), "{}", question.detail);
    let withdrawn = approver.withdrawn();
    assert_eq!(withdrawn, [(question.id, ApprovalOutcome::TimedOut)]);
    let outcomes = chain.audited_outcomes(1).await;
    assert_eq!(outcomes, [AuditOutcome::ApprovalTimedOut]);
    assert_not_run(&chain, &marker).await;
    chain.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_question_claude_code_gives_up_on_leaves_the_app_at_once() {
    let (chain, approver, marker, touch) = unanswered().await;
    // Esc in Claude Code: MCP `notifications/cancelled` reaches the app as IPC `Cancel`.
    let waiting = chain.bridge.spawn_call("exec", touch);
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    waiting.abort();
    let withdrawn = approver.wait_withdrawn(asked[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));
    assert_eq!(chain.audited_outcomes(1).await, [AuditOutcome::Cancelled]);
    assert_not_run(&chain, &marker).await;

    let status = chain.ok("host_status", json!({"host": TARGET_B})).await;
    assert_eq!(status["host"]["label"], TARGET_B, "the bridge goes on");
    chain.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_command_claude_code_gives_up_on_stops_on_the_server() {
    let chain = Chain::start(AgentMode::Bypass, Arc::new(ScriptedApprover::denying())).await;
    let pid_file = format!("/tmp/i3-chain-{}-pid", run_id());
    let command = format!("echo $$ > {pid_file}; sleep 120");
    let call = chain
        .bridge
        .spawn_call("exec", json!({"host": TARGET_A, "command": command}));
    let started = format!(
        "for i in $(seq 100); do test -s {pid_file} && exec cat {pid_file}; sleep 0.1; done; exit 1"
    );
    let pid = chain.e2e.sh(TARGET_A, &started).await.stdout;
    let pid = pid.trim();
    assert!(!pid.is_empty(), "the command started");

    call.abort();
    let gone = format!(
        "for i in $(seq 100); do kill -0 {pid} 2>/dev/null || exit 0; sleep 0.1; done; exit 1"
    );
    let killed = chain.e2e.sh(TARGET_A, &gone).await;
    let still_runs = format!("the shell of the command ({pid}) still runs");
    assert_eq!(killed.exit_code, Some(0), "{still_runs}");
    assert_eq!(chain.audited_outcomes(1).await, [AuditOutcome::Cancelled]);
    chain.e2e.sh(TARGET_A, &format!("rm -f {pid_file}")).await;
    chain.stop().await;
}
