//! The real agent service on the testkit fakes: demo hosts and rules, fake sessions, files,
//! transfers and forwards, a scripted approver.

use crate::{AgentDeps, AgentServiceImpl};
use moorline_api::KResult;
use moorline_api::agent::{AgentSettings, CallContext, ToolName, dispatch};
use moorline_api::interact::Interaction;
use moorline_api::model::{AuditEntry, AuditOutcome};
use moorline_api::shell::command_line;
use moorline_api::store::HostStore;
use moorline_testkit::{CannedOutput, FakeCore, FakeCoreBuilder, ScriptedApprover};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// How long a test waits for something asynchronous.
pub const WAIT: Duration = Duration::from_secs(10);

pub struct Rig {
    pub fake: FakeCore,
    pub agent: AgentServiceImpl,
    pub approver: Arc<ScriptedApprover>,
    /// Holds `config` and `data`, Moorline's own folders in these tests.
    pub dirs: tempfile::TempDir,
}

impl Rig {
    /// Demo fixtures; the approver denies whatever it is asked.
    pub fn new() -> Self {
        Self::with(ScriptedApprover::denying())
    }

    pub fn with(approver: ScriptedApprover) -> Self {
        Self::built(approver, FakeCore::builder())
    }

    /// The app's dialogs answer like `interaction`.
    pub fn with_interaction(approver: ScriptedApprover, interaction: Arc<dyn Interaction>) -> Self {
        Self::built(approver, FakeCore::builder().interaction(interaction))
    }

    /// The agent sees the fake host store through `wrap`.
    pub fn with_hosts(
        approver: ScriptedApprover,
        wrap: impl FnOnce(Arc<dyn HostStore>) -> Arc<dyn HostStore>,
    ) -> Self {
        Self::wrapped(approver, FakeCore::builder(), wrap)
    }

    fn built(approver: ScriptedApprover, builder: FakeCoreBuilder) -> Self {
        Self::wrapped(approver, builder, |hosts| hosts)
    }

    fn wrapped(
        approver: ScriptedApprover,
        builder: FakeCoreBuilder,
        wrap: impl FnOnce(Arc<dyn HostStore>) -> Arc<dyn HostStore>,
    ) -> Self {
        let approver = Arc::new(approver);
        let fake = builder.approver(approver.clone()).build();
        let dirs = tempfile::tempdir().expect("temp dir");
        let core = &fake.core;
        let agent = AgentServiceImpl::new(AgentDeps {
            hosts: wrap(core.hosts.clone()),
            sessions: core.sessions.clone(),
            fs: core.fs.clone(),
            transfers: core.transfers.clone(),
            forwards: core.forwards.clone(),
            audit: core.audit.clone(),
            approver: approver.clone(),
            events: core.events.clone(),
            config_dir: dirs.path().join("config"),
            data_dir: dirs.path().join("data"),
        });
        Self {
            fake,
            agent,
            approver,
            dirs,
        }
    }

    pub fn config_dir(&self) -> PathBuf {
        self.dirs.path().join("config")
    }

    /// Calls a tool the way the IPC server does: JSON in, JSON out.
    pub async fn call(&self, client: &str, tool: ToolName, params: Value) -> KResult<Value> {
        dispatch(&self.agent, &cx(client), tool, params).await
    }

    pub async fn settings(&self, change: impl FnOnce(&mut AgentSettings)) {
        let mut settings = self.fake.core.hosts.agent_settings().await.unwrap();
        change(&mut settings);
        self.fake
            .core
            .hosts
            .set_agent_settings(settings)
            .await
            .unwrap();
    }

    pub async fn last_audit(&self) -> AuditEntry {
        self.fake.core.audit.tail(1, None).await.unwrap().remove(0)
    }

    pub async fn last_outcome(&self) -> AuditOutcome {
        self.last_audit().await.record.outcome
    }

    /// Every host answers `words` (each quoted, as the agent builds them) with `output`.
    pub fn answer(&self, words: &[&str], output: CannedOutput) {
        let line = command_line(words).expect("plain words");
        self.fake.exec.set(None, &line, output);
    }
}

pub fn cx(client: &str) -> CallContext {
    CallContext {
        client: client.to_owned(),
    }
}
