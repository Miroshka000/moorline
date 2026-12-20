use moorline_api::agent::Approver;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardManager;
use moorline_api::sftp::{RemoteFsFactory, TransferEngine};
use moorline_api::ssh::SessionManager;
use moorline_api::store::{AuditLog, HostStore};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// What [`super::AgentServiceImpl`] works on: the core services as trait objects, the event bus
/// and Moorline's folders (which agents may never touch).
pub struct AgentDeps {
    pub hosts: Arc<dyn HostStore>,
    pub sessions: Arc<dyn SessionManager>,
    pub fs: Arc<dyn RemoteFsFactory>,
    pub transfers: Arc<dyn TransferEngine>,
    pub forwards: Arc<dyn ForwardManager>,
    pub audit: Arc<dyn AuditLog>,
    pub approver: Arc<dyn Approver>,
    pub events: broadcast::Sender<CoreEvent>,
    /// `CoreConfig::config_dir` (`<config>/moorline`).
    pub config_dir: PathBuf,
    /// `CoreConfig::data_dir` (`<data>/moorline`).
    pub data_dir: PathBuf,
}
