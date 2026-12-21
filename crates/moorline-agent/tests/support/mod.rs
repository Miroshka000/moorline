//! The real agent on the real backends against the docker testenv (see `stack.rs`). The chain
//! test of `moorline-mcp` includes this module by path, so both crates test the same core. Run
//! with `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored`.

#![allow(dead_code)]

pub mod injection;
mod poll;
mod stack;

pub use poll::*;
pub use stack::*;

use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::KResult;
use moorline_api::agent::{AgentMode, AgentSettings, CallContext, ToolName, dispatch};
use moorline_api::ids::HostId;
use moorline_api::model::{Host, NewAuditEntry};
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionManager};
use moorline_testkit::env::TestEnv;
use moorline_testkit::{AutoInteraction, FakeCore, ScriptedApprover};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// The client name of calls made with [`E2e::call`].
pub const CLIENT: &str = "e2e";
/// How long the testenv may take to answer at the start of a test.
const READY: Duration = Duration::from_secs(60);
/// Longest set-up or clean-up command.
const SH_TIMEOUT_SECS: u64 = 120;
/// More audit records than a test writes.
const AUDIT_PAGE: usize = 1000;

pub struct E2e {
    pub env: TestEnv,
    pub fake: FakeCore,
    pub agent: Arc<AgentServiceImpl>,
    pub approver: Arc<ScriptedApprover>,
    pub backends: Backends,
    pub hosts: Vec<Host>,
    /// Moorline's config and data folders of this core.
    pub dir: tempfile::TempDir,
    /// The last audit record the testkit seeded as demo data.
    seeded_audit: u64,
}

impl E2e {
    /// Every testenv host in `Bypass` (Dangerous calls still ask `approver`).
    pub async fn start(approver: ScriptedApprover) -> Self {
        Self::with_mode(Arc::new(approver), AgentMode::Bypass).await
    }

    /// Every testenv host in `mode`; questions go to `approver`.
    pub async fn with_mode(approver: Arc<ScriptedApprover>, mode: AgentMode) -> Self {
        let env = TestEnv::from_env();
        env.wait_ready(READY)
            .await
            .expect("the testenv is up: docker compose -f testenv/docker-compose.yml up -d");
        let fixtures = testenv_fixtures(&env, mode);
        let hosts = fixtures.hosts.clone();
        let fake = FakeCore::builder()
            .fixtures(fixtures)
            .interaction(Arc::new(AutoInteraction::refusing()))
            .approver(approver.clone())
            .build();
        let backends = Backends::new(&fake);
        let dir = tempfile::tempdir().expect("temp dir");
        let agent = Arc::new(AgentServiceImpl::new(AgentDeps {
            hosts: fake.core.hosts.clone(),
            sessions: backends.ssh.clone(),
            fs: backends.fs.clone(),
            transfers: backends.transfers.clone(),
            forwards: backends.forwards.clone(),
            audit: fake.core.audit.clone(),
            approver: approver.clone(),
            events: fake.core.events.clone(),
            config_dir: dir.path().join("config"),
            data_dir: dir.path().join("data"),
        }));
        let seeded = fake.core.audit.tail(1, None).await.expect("the audit log");
        Self {
            env,
            fake,
            agent,
            approver,
            backends,
            hosts,
            dir,
            seeded_audit: seeded.first().map_or(0, |entry| entry.seq),
        }
    }

    /// Audit records the calls of the test wrote (not the testkit's demo ones), oldest first.
    pub async fn audit_records(&self) -> Vec<NewAuditEntry> {
        let tail = self.fake.core.audit.tail(AUDIT_PAGE, None).await;
        let mut records: Vec<NewAuditEntry> = tail
            .expect("the audit log")
            .into_iter()
            .filter(|entry| entry.seq > self.seeded_audit)
            .map(|entry| entry.record)
            .collect();
        records.reverse();
        records
    }

    /// Changes the stored agent settings, as the app's settings page does.
    pub async fn update_settings(&self, change: impl FnOnce(&mut AgentSettings)) {
        let mut settings = self.fake.core.hosts.agent_settings().await.unwrap();
        change(&mut settings);
        self.fake
            .core
            .hosts
            .set_agent_settings(settings)
            .await
            .unwrap();
    }

    /// Calls a tool as the IPC server does.
    pub async fn call(&self, tool: ToolName, params: Value) -> KResult<Value> {
        let cx = CallContext {
            client: CLIENT.to_owned(),
        };
        dispatch(self.agent.as_ref(), &cx, tool, params).await
    }

    pub fn host_id(&self, label: &str) -> HostId {
        self.hosts
            .iter()
            .find(|h| h.label == label)
            .map(|h| h.id)
            .expect("a testenv host")
    }

    /// Runs `command` on `label` outside the agent: for set-up, checks and clean-up.
    pub async fn sh(&self, label: &str, command: &str) -> ExecOutput {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = self
            .backends
            .ssh
            .connect(self.host_id(label), options)
            .await
            .expect("a session");
        let request = ExecRequest {
            command: command.to_owned(),
            cwd: None,
            env: Default::default(),
            stdin: None,
            timeout_secs: Some(SH_TIMEOUT_SECS),
            pty: false,
            max_output_bytes: None,
        };
        self.backends
            .ssh
            .exec(lease.id, request)
            .await
            .expect("a command over ssh")
    }

    /// Polls `job_status` until the job ends (at most `wait`); `stdout` holds all of it.
    pub async fn wait_job(&self, job: &Value, wait: Duration) -> Value {
        poll_job(job, wait, |req| async move {
            self.call(ToolName::JobStatus, req)
                .await
                .expect("job status")
        })
        .await
    }

    /// Polls `transfer_status` until the transfer is done (at most `wait`).
    pub async fn wait_transfer(&self, transfer: &Value, wait: Duration) -> Value {
        poll_transfer(transfer, wait, |req| async move {
            let status = self.call(ToolName::TransferStatus, req).await;
            status.expect("transfer status")
        })
        .await
    }
}
