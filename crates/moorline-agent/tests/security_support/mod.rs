//! The real agent service on the testkit fakes for the `security_*` tests: demo hosts (`web-1`
//! auto edits, `web-2` ask, `db-1` and `bastion` read-only, `staging` no questions, `backup`
//! hidden), a scripted approver, and Moorline's folders under long names in a temp folder (so a
//! Windows volume with 8.3 names gives them short aliases).

#![allow(dead_code)] // each test binary uses its own part

pub mod log_capture;

use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::KResult;
use moorline_api::agent::{CallContext, ToolName, dispatch};
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_testkit::{FakeCore, ScriptedApprover};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// The client name every call of these tests reports.
pub const CLIENT: &str = "i5-security";

pub struct Rig {
    pub fake: FakeCore,
    pub agent: AgentServiceImpl,
    pub approver: Arc<ScriptedApprover>,
    pub dirs: tempfile::TempDir,
}

impl Rig {
    pub fn new(approver: ScriptedApprover) -> Self {
        let approver = Arc::new(approver);
        let fake = FakeCore::builder().approver(approver.clone()).build();
        let dirs = tempfile::tempdir().expect("a temp dir");
        let rig_dirs = [
            dirs.path().join("moorline-config-dir"),
            dirs.path().join("moorline-data-dir"),
        ];
        for dir in &rig_dirs {
            std::fs::create_dir_all(dir).expect("Moorline's folder");
        }
        std::fs::write(rig_dirs[0].join(TOKEN_FILE_NAME), "i5-token").expect("a token file");
        let [config_dir, data_dir] = rig_dirs;
        let core = &fake.core;
        let agent = AgentServiceImpl::new(AgentDeps {
            hosts: core.hosts.clone(),
            sessions: core.sessions.clone(),
            fs: core.fs.clone(),
            transfers: core.transfers.clone(),
            forwards: core.forwards.clone(),
            audit: core.audit.clone(),
            approver: approver.clone(),
            events: core.events.clone(),
            config_dir,
            data_dir,
        });
        Self {
            fake,
            agent,
            approver,
            dirs,
        }
    }

    pub fn config_dir(&self) -> PathBuf {
        self.dirs.path().join("moorline-config-dir")
    }

    /// Calls a tool the way the IPC server does: JSON in, JSON out.
    pub async fn call(&self, tool: ToolName, params: Value) -> KResult<Value> {
        self.call_as(CLIENT, tool, params).await
    }

    pub async fn call_as(&self, client: &str, tool: ToolName, params: Value) -> KResult<Value> {
        let cx = CallContext {
            client: client.to_owned(),
        };
        dispatch(&self.agent, &cx, tool, params).await
    }
}
