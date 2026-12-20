use super::AgentDeps;
use crate::call::Gate;
use crate::jobs::Jobs;
use crate::local::MoorlinePaths;
use moorline_api::KResult;
use moorline_api::agent::CallContext;
use moorline_api::forward::ForwardManager;
use moorline_api::ids::{HostId, TransferId};
use moorline_api::sftp::{RemoteFs, RemoteFsFactory, TransferEngine};
use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use moorline_api::store::HostStore;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long connecting to a host for an agent call may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// The agent tools on top of the core services (ARCHITECTURE §4, "Агент"): every call is
/// described as a `PolicyCall`, decided by `agent::evaluate`, asked about when the policy says
/// so, run through the core and audited.
pub struct AgentServiceImpl {
    pub(crate) hosts: Arc<dyn HostStore>,
    pub(crate) sessions: Arc<dyn SessionManager>,
    pub(crate) fs: Arc<dyn RemoteFsFactory>,
    pub(crate) transfers: Arc<dyn TransferEngine>,
    pub(crate) forwards: Arc<dyn ForwardManager>,
    pub(crate) gate: Gate,
    pub(crate) jobs: Jobs,
    pub(crate) moorline: Arc<MoorlinePaths>,
    /// Transfers agents started, by the client that started them: `transfer_status` shows no
    /// other transfer.
    pub(crate) own_transfers: Mutex<HashMap<TransferId, String>>,
}

impl AgentServiceImpl {
    /// Finds Moorline's own folders and executables once, from `config_dir`, `data_dir` and the
    /// standard per-user folders.
    pub fn new(deps: AgentDeps) -> Self {
        let moorline = MoorlinePaths::detect(&deps.config_dir, &deps.data_dir);
        Self {
            gate: Gate::new(
                Arc::clone(&deps.hosts),
                deps.audit,
                deps.approver,
                deps.events.clone(),
            ),
            jobs: Jobs::new(deps.events),
            hosts: deps.hosts,
            sessions: deps.sessions,
            fs: deps.fs,
            transfers: deps.transfers,
            forwards: deps.forwards,
            moorline: Arc::new(moorline),
            own_transfers: Mutex::new(HashMap::new()),
        }
    }

    /// A session to `host`, shared with the UI, opened on behalf of the calling client.
    pub(crate) async fn session(&self, cx: &CallContext, host: HostId) -> KResult<SessionLease> {
        let opts = ConnectOptions {
            reuse: true,
            timeout: Some(CONNECT_TIMEOUT),
            initiator: Some(cx.client.clone()),
        };
        self.sessions.connect(host, opts).await
    }

    /// The session's SFTP file system; the lease keeps the session up while it is used.
    pub(crate) async fn remote_fs(
        &self,
        cx: &CallContext,
        host: HostId,
    ) -> KResult<(SessionLease, Arc<dyn RemoteFs>)> {
        let lease = self.session(cx, host).await?;
        let fs = self.fs.fs(lease.id).await?;
        Ok((lease, fs))
    }
}
