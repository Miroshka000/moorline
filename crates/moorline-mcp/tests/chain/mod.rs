//! The chain Claude Code runs after `claude mcp add moorline -- moorline-mcp`, on the docker
//! testenv: an MCP client on stdio → the `moorline-mcp` binary → the app's IPC server → the real
//! agent on the real SSH, SFTP, transfer and forward backends (`moorline-agent/tests/support`,
//! included by path, so both crates test one core). The app's approval feed is a
//! `ScriptedApprover`: it sees every question arrive and every withdrawal.
#![allow(dead_code)] // each test binary uses its own subset

#[path = "../../../moorline-agent/tests/support/mod.rs"]
pub mod support;

use crate::common::bridge_process::{Bridge, sessions, text};
use crate::common::{Sandbox, Served, WAIT, config};
use moorline_api::agent::AgentMode;
use moorline_api::model::AuditOutcome;
use moorline_mcp::ipc::IpcServer;
use moorline_testkit::ScriptedApprover;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use support::{E2e, poll_job, poll_transfer};
use tokio::time::Instant;

/// The name Claude Code gives itself in `clientInfo`.
pub const CLAUDE_CODE: &str = "claude-code";
/// Longest transfer or job of a test.
const LONG_WORK: Duration = Duration::from_secs(180);

/// The app on the testenv, serving its IPC endpoint, and the bridge Claude Code started.
pub struct Chain {
    pub e2e: E2e,
    pub bridge: Bridge,
    served: Served,
    _sandbox: Sandbox,
}

impl Chain {
    /// Every testenv host in `mode`; the app's questions go to `approver`.
    pub async fn start(mode: AgentMode, approver: Arc<ScriptedApprover>) -> Self {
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
            bridge,
            served,
            _sandbox: sandbox,
        }
    }

    /// A call that must succeed: its result.
    pub async fn ok(&self, tool: &'static str, args: Value) -> Value {
        let result = self.bridge.call(tool, args).await;
        let body = text(&result);
        assert_eq!(result.is_error, Some(false), "{tool}: {body}");
        body
    }

    /// A call that must fail: its error (`kind`, `detail`, `message`).
    pub async fn refused(&self, tool: &'static str, args: Value) -> Value {
        let result = self.bridge.call(tool, args).await;
        let body = text(&result);
        assert_eq!(result.is_error, Some(true), "{tool}: {body}");
        body
    }

    pub async fn wait_transfer(&self, id: &Value) -> Value {
        poll_transfer(id, LONG_WORK, |req| self.ok("transfer_status", req)).await
    }

    pub async fn wait_job(&self, job: &Value) -> Value {
        poll_job(job, LONG_WORK, |req| self.ok("job_status", req)).await
    }

    /// Outcomes of the test's calls in the app's audit log, oldest first, once there are `count`
    /// of them (a cancel is written as the call is dropped, a moment after the withdrawal).
    pub async fn audited_outcomes(&self, count: usize) -> Vec<AuditOutcome> {
        let deadline = Instant::now() + WAIT;
        loop {
            let records = self.e2e.audit_records().await;
            if records.len() >= count || Instant::now() > deadline {
                return records.into_iter().map(|record| record.outcome).collect();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub async fn stop(self) {
        self.bridge.stop().await;
        self.served.shut_down().await;
    }
}

/// A fresh suffix for the names a test leaves on the servers (`i3-…`).
pub fn run_id() -> String {
    format!("{:08x}", rand::random::<u32>())
}
