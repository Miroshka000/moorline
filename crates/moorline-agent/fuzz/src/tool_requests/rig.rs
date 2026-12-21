use super::recorder::{self, Log};
use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::agent::AgentSettings;
use moorline_testkit::{FakeCore, ScriptedApprover};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// The agent under test and what it reached.
pub(super) struct Rig {
    pub(super) agent: AgentServiceImpl,
    pub(super) log: Log,
    _fake: FakeCore,
}

impl Rig {
    /// A fresh agent on the demo hosts whose backends log into one [`Log`].
    pub(super) async fn new() -> Self {
        let approver = Arc::new(ScriptedApprover::denying());
        let fake = FakeCore::builder().approver(approver.clone()).build();
        fake.core
            .hosts
            .set_agent_settings(AgentSettings::default())
            .await
            .expect("agent settings");
        let log = Log::default();
        let core = &fake.core;
        let (config_dir, data_dir) = moorline_dirs();
        let agent = AgentServiceImpl::new(AgentDeps {
            hosts: core.hosts.clone(),
            sessions: Arc::new(recorder::Sessions::new(core.sessions.clone(), log.clone())),
            fs: Arc::new(recorder::Files::new(core.fs.clone(), log.clone())),
            transfers: Arc::new(recorder::Transfers::new(
                core.transfers.clone(),
                log.clone(),
            )),
            forwards: Arc::new(recorder::Forwards::new(core.forwards.clone(), log.clone())),
            audit: core.audit.clone(),
            approver,
            events: core.events.clone(),
            config_dir,
            data_dir,
        });
        Self {
            agent,
            log,
            _fake: fake,
        }
    }
}

/// Moorline's folders for every run: nothing is ever written there.
fn moorline_dirs() -> (PathBuf, PathBuf) {
    static DIRS: OnceLock<tempfile::TempDir> = OnceLock::new();
    let base = DIRS
        .get_or_init(|| tempfile::tempdir().expect("a temp dir"))
        .path();
    (base.join("config"), base.join("data"))
}
