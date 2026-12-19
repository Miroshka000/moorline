//! moorline-core: the composition root. **Owner: P0 foundation (fakes), then I1 (real backends).**
//!
//! The UI and the agent never name a concrete backend type; they receive a [`Core`]
//! and talk to the trait objects inside it. P0 provides `Core::fake()` (backed by
//! `moorline-testkit`) so every UI/agent package can run without SSH or a vault.
//! I1 adds `Core::open(config)` wiring moorline-vault/ssh/sftp/forward/agent.

use moorline_api::agent::{AgentService, Approver};
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardManager;
use moorline_api::interact::Interaction;
use moorline_api::sftp::{RemoteFsFactory, TransferEngine};
use moorline_api::ssh::SessionManager;
use moorline_api::store::{
    AuditLog, CredentialStore, HostStore, KnownHosts, SshConfigImporter, Vault,
};
use std::sync::Arc;

/// Everything the app and the agent bridge need, as trait objects. Cheap to clone.
#[derive(Clone)]
pub struct Core {
    pub vault: Arc<dyn Vault>,
    pub hosts: Arc<dyn HostStore>,
    pub credentials: Arc<dyn CredentialStore>,
    pub known_hosts: Arc<dyn KnownHosts>,
    pub audit: Arc<dyn AuditLog>,
    pub ssh_config: Arc<dyn SshConfigImporter>,
    pub sessions: Arc<dyn SessionManager>,
    pub fs: Arc<dyn RemoteFsFactory>,
    pub transfers: Arc<dyn TransferEngine>,
    pub forwards: Arc<dyn ForwardManager>,
    pub agent: Arc<dyn AgentService>,
    pub events: tokio::sync::broadcast::Sender<CoreEvent>,
}

/// Where data lives and which human-facing callbacks to use.
pub struct CoreConfig {
    /// Default: `dirs::data_dir()/moorline`. Holds `vault.sqlite`.
    pub data_dir: std::path::PathBuf,
    pub interaction: Arc<dyn Interaction>,
    pub approver: Arc<dyn Approver>,
}
