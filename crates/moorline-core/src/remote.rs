//! [`Remote`]: the services that reach servers, all on one `SessionManager`.

use moorline_api::KResult;
use moorline_api::forward::ForwardManager;
use moorline_api::settings::SettingsStore;
use moorline_api::sftp::{RemoteFsFactory, TransferEngine};
use moorline_api::ssh::SessionManager;
use moorline_forward::{ForwardDeps, SshForwardManager};
use moorline_sftp::{SftpDeps, SftpFsFactory, SftpTransferEngine, TransferDeps};
use moorline_ssh::{SshDeps, SshSessionManager};
use std::sync::Arc;

/// SSH sessions, SFTP, the transfer engine and port forwards.
pub(crate) struct Remote {
    pub(crate) sessions: Arc<dyn SessionManager>,
    pub(crate) fs: Arc<dyn RemoteFsFactory>,
    pub(crate) transfers: Arc<dyn TransferEngine>,
    pub(crate) forwards: Arc<dyn ForwardManager>,
}

impl Remote {
    /// SSH first: SFTP channels, the engine's own connections and forwards go through its
    /// sessions; all of them publish on the bus `ssh` carries. Needs a tokio runtime (forwards
    /// follow session events in a task of their own).
    pub(crate) fn wire(ssh: SshDeps, settings: Arc<dyn SettingsStore>) -> KResult<Self> {
        let (hosts, events) = (Arc::clone(&ssh.hosts), ssh.events.clone());
        let sessions: Arc<dyn SessionManager> = Arc::new(SshSessionManager::new(ssh));
        let fs = SftpFsFactory::new(SftpDeps {
            sessions: Arc::clone(&sessions),
            events: events.clone(),
        });
        let transfers = SftpTransferEngine::new(TransferDeps {
            sessions: Arc::clone(&sessions),
            hosts: Arc::clone(&hosts),
            settings,
            events: events.clone(),
        });
        let forwards = SshForwardManager::new(ForwardDeps {
            sessions: Arc::clone(&sessions),
            hosts,
            events,
        })?;
        Ok(Self {
            sessions,
            fs: Arc::new(fs),
            transfers: Arc::new(transfers),
            forwards: Arc::new(forwards),
        })
    }
}
