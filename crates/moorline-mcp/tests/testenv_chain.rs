//! The chain Claude Code runs after `claude mcp add moorline -- moorline-mcp`, on the docker
//! testenv: an MCP client on stdio → the `moorline-mcp` binary → the app's IPC server → the real
//! agent on the real SSH, SFTP and transfer backends (`moorline-agent/tests/support`, included by
//! path, so both crates test one core). The app's approval feed is a `ScriptedApprover`: it sees
//! every question arrive and every withdrawal. Remote files and images are named `i3-*` and
//! removed after.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -- --ignored

mod common;
#[path = "../../moorline-agent/tests/support/mod.rs"]
mod support;

use common::bridge_process::*;
use common::*;
use moorline_api::agent::{AgentMode, ApprovalOutcome, ToolName};
use moorline_api::model::AuditOutcome;
use moorline_mcp::ipc::IpcServer;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::env::{ACTIVE_UNIT, APP_LOG, DOCKER_IMAGE};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::{E2e, TARGET_A, TARGET_B, poll_job, poll_transfer};

/// The name Claude Code gives itself in `clientInfo`.
const CLAUDE_CODE: &str = "claude-code";
const LONG_WORK: Duration = Duration::from_secs(180);
/// A short approval timeout, so the test sees it pass.
const APPROVAL_TIMEOUT_SECS: u32 = 3;

/// The app on the testenv, serving its IPC endpoint, and the bridge Claude Code started.
struct Chain {
    e2e: E2e,
    served: Served,
    bridge: Bridge,
    _sandbox: Sandbox,
}

impl Chain {
    async fn start(mode: AgentMode, approver: Arc<ScriptedApprover>) -> Self {
        let e2e = E2e::with_mode(approver, mode).await;
        let sandbox = Sandbox::new();
        let (token, _) = sandbox.token().await;
        let server = IpcServer::bind(config(&sandbox, &token, false))
            .await
            .unwrap();
        let served = Served::serve(server, e2e.agent.clone());
        let bridge = Bridge::start(&sandbox, sessions(), CLAUDE_CODE).await;
        Self {
            e2e,
            served,
            bridge,
            _sandbox: sandbox,
        }
    }

    /// A call that must succeed: its result.
    async fn ok(&self, tool: &'static str, args: Value) -> Value {
        let result = self.bridge.call(tool, args).await;
        let body = text(&result);
        assert_eq!(result.is_error, Some(false), "{tool}: {body}");
        body
    }

    /// A call that must fail: its error (`kind`, `detail`, `message`).
    async fn refused(&self, tool: &'static str, args: Value) -> Value {
        let result = self.bridge.call(tool, args).await;
        let body = text(&result);
        assert_eq!(result.is_error, Some(true), "{tool}: {body}");
        body
    }

    async fn wait_transfer(&self, id: &Value) -> Value {
        poll_transfer(id, LONG_WORK, |req| self.ok("transfer_status", req)).await
    }

    async fn wait_job(&self, job: &Value) -> Value {
        poll_job(job, LONG_WORK, |req| self.ok("job_status", req)).await
    }

    async fn stop(self) {
        self.bridge.stop().await;
        self.served.shut_down().await;
    }
}

fn run_id() -> String {
    format!("{:08x}", rand::random::<u32>())
}

fn lines(text: &Value) -> Vec<String> {
    let text = text["text"].as_str().unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn claude_code_checks_a_host_reads_logs_and_moves_a_file_and_an_image() {
    let approver = Arc::new(ScriptedApprover::allowing());
    let chain = Chain::start(AgentMode::AutoEdits, approver.clone()).await;
    let run = run_id();
    let root = format!("/tmp/i3-chain-{run}");
    let image = format!("i3-busybox:{run}");
    for host in [TARGET_A, TARGET_B] {
        chain.e2e.sh(host, &format!("mkdir -p {root}")).await;
    }
    let tagged = chain
        .e2e
        .sh(TARGET_A, &format!("docker tag {DOCKER_IMAGE} {image}"))
        .await;
    assert_eq!(tagged.exit_code, Some(0), "{tagged:?}");

    let tools = chain.bridge.client.list_all_tools().await.unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    let catalog: Vec<&str> = ToolName::ALL.iter().map(|tool| tool.as_str()).collect();
    assert_eq!(names, catalog, "the app's catalog, in its order");
    let hosts = chain.ok("hosts_list", json!({})).await;
    let labels: Vec<&str> = hosts
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| h["label"].as_str())
        .collect();
    assert!(
        labels.contains(&TARGET_A) && labels.contains(&TARGET_B),
        "{hosts}"
    );

    let status = chain.ok("host_status", json!({"host": TARGET_A})).await;
    assert!(
        status["os"].as_str().unwrap().contains("Debian"),
        "{status}"
    );
    assert_eq!(status["docker_available"], true, "{status}");
    let journal =
        json!({"host": TARGET_A, "source": {"source": "journal", "unit": ACTIVE_UNIT}, "lines": 2});
    assert_eq!(lines(&chain.ok("logs", journal).await).len(), 2);
    let file = json!({"host": TARGET_A, "source": {"source": "file", "path": APP_LOG}, "lines": 1, "grep": "request 42"});
    let found = lines(&chain.ok("logs", file).await);
    assert!(
        found.len() == 1 && found[0].contains("request 429 handled"),
        "{found:?}"
    );

    // A file from this machine: its side asks (local access "ask") and the app allows it.
    let here = tempfile::tempdir().unwrap();
    let notes = here.path().join("notes.txt");
    std::fs::write(&notes, "deploy at 18:00\n").unwrap();
    let up = format!("{root}/notes.txt");
    let id = chain
        .ok(
            "transfer",
            json!({
                "source": {"type": "local", "path": notes.to_string_lossy()},
                "destination": {"type": "remote", "host": TARGET_A, "path": up},
                "verify": true,
            }),
        )
        .await;
    chain.wait_transfer(&id).await;
    let asked = approver.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        (asked[0].client.as_str(), asked[0].tool),
        (CLAUDE_CODE, ToolName::Transfer)
    );
    // Between the targets: reading and writing in "auto edits" ask nobody.
    let copy = format!("{root}/notes-copy.txt");
    let id = chain
        .ok(
            "transfer",
            json!({
                "source": {"type": "remote", "host": TARGET_A, "path": up},
                "destination": {"type": "remote", "host": TARGET_B, "path": copy},
                "verify": true,
            }),
        )
        .await;
    chain.wait_transfer(&id).await;
    let read = chain
        .ok("fs_read", json!({"host": TARGET_B, "path": copy}))
        .await;
    assert_eq!(read["content"], "deploy at 18:00\n", "{read}");

    let job = chain
        .ok(
            "docker_image_transfer",
            json!({"from": TARGET_A, "to": TARGET_B, "image": image}),
        )
        .await;
    let done = chain.wait_job(&job).await;
    assert_eq!(done["result"]["exit_code"], 0, "{done}");
    assert!(
        done["stdout"]
            .as_str()
            .unwrap()
            .contains(&format!("Loaded image: {image}")),
        "{done}"
    );
    let images = chain.ok("docker_images", json!({"host": TARGET_B})).await;
    let (repository, tag) = image.split_once(':').unwrap();
    assert!(
        images
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["repository"] == repository && i["tag"] == tag),
        "{images}"
    );
    assert_eq!(
        approver.requests().len(),
        1,
        "only the file on this machine asked"
    );

    let audit = chain.e2e.audit_records().await;
    assert!(audit.iter().all(|record| record.client == CLAUDE_CODE));
    let outcome = |tool: &str| {
        let record = audit.iter().find(|record| record.tool == tool);
        record.map(|record| record.outcome.clone())
    };
    assert_eq!(outcome("host_status"), Some(AuditOutcome::Ok));
    assert_eq!(outcome("logs"), Some(AuditOutcome::Ok));
    assert_eq!(outcome("transfer"), Some(AuditOutcome::ApprovedByUser));
    assert_eq!(outcome("docker_image_transfer"), Some(AuditOutcome::Ok));
    for host in [TARGET_A, TARGET_B] {
        let cleaned = chain
            .e2e
            .sh(host, &format!("docker rmi {image}; rm -rf {root}"))
            .await;
        assert_eq!(cleaned.exit_code, Some(0), "{host}: {cleaned:?}");
    }
    chain.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn a_question_waits_in_the_app_and_leaves_it_on_timeout_or_cancel() {
    let approver = Arc::new(ScriptedApprover::hanging());
    let chain = Chain::start(AgentMode::Ask, approver.clone()).await;
    chain
        .e2e
        .update_settings(|settings| settings.approval_timeout_secs = APPROVAL_TIMEOUT_SECS)
        .await;
    let marker = format!("/tmp/i3-chain-{}-marker", run_id());
    let touch = json!({"host": TARGET_B, "command": format!("touch {marker}")});

    let started = Instant::now();
    let error = chain.refused("exec", touch.clone()).await;
    let waited = started.elapsed();
    assert_eq!(error["kind"], "approval_timeout", "{error}");
    assert!(
        waited >= Duration::from_secs(APPROVAL_TIMEOUT_SECS.into()),
        "{waited:?}"
    );
    let asked = approver.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        (asked[0].client.as_str(), asked[0].tool),
        (CLAUDE_CODE, ToolName::Exec)
    );
    assert_eq!(asked[0].hosts[0].label, TARGET_B);
    assert!(asked[0].detail.contains(&marker), "{}", asked[0].detail);
    assert_eq!(
        approver.withdrawn(),
        [(asked[0].id, ApprovalOutcome::TimedOut)]
    );

    // Claude Code gives up on the next one (Esc): MCP `notifications/cancelled` reaches the app.
    let waiting = chain.bridge.spawn_call("exec", touch);
    let asked = approver
        .wait_for_requests(2, WAIT)
        .await
        .expect("the second call asks");
    waiting.abort();
    let withdrawn = approver.wait_withdrawn(asked[1].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));

    let outcomes = audited_outcomes(&chain.e2e, 2).await;
    assert_eq!(
        outcomes,
        [AuditOutcome::ApprovalTimedOut, AuditOutcome::Cancelled]
    );
    let left = chain
        .e2e
        .sh(
            TARGET_B,
            &format!("test -e {marker} && echo ran || echo clean"),
        )
        .await;
    assert_eq!(left.stdout, "clean\n", "nothing ran");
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
    assert_eq!(
        killed.exit_code,
        Some(0),
        "the shell of the command ({pid}) still runs"
    );
    assert_eq!(
        audited_outcomes(&chain.e2e, 1).await,
        [AuditOutcome::Cancelled]
    );
    chain.e2e.sh(TARGET_A, &format!("rm -f {pid_file}")).await;
    chain.stop().await;
}

/// Outcomes of the test's calls in the audit log, oldest first, once there are `count` of them
/// (a cancel is written as the call is dropped, a moment after the withdrawal).
async fn audited_outcomes(e2e: &E2e, count: usize) -> Vec<AuditOutcome> {
    let deadline = Instant::now() + WAIT;
    loop {
        let records = e2e.audit_records().await;
        if records.len() >= count || Instant::now() > deadline {
            return records.into_iter().map(|record| record.outcome).collect();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
