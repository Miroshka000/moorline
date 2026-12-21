//! [`SftpFsFactory`]: one SFTP channel per session, reopened when its connection was replaced.

use super::SftpFs;
use crate::channel::{SFTP_SUBSYSTEM, SftpChannel};
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::SessionId;
use moorline_api::sftp::{RemoteFs, RemoteFsFactory};
use moorline_api::ssh::SessionManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::TryRecvError;

/// What [`SftpFsFactory::new`] needs.
pub struct SftpDeps {
    /// Opens the `sftp` subsystem channels.
    pub sessions: Arc<dyn SessionManager>,
    /// The core bus: a session that reconnects or ends drops its channel here.
    pub events: broadcast::Sender<CoreEvent>,
}

/// The channel of one session, opened on first use.
type Slot = Arc<tokio::sync::Mutex<Option<Arc<SftpFs>>>>;

/// `RemoteFsFactory` over `SessionManager::open_subsystem("sftp")`. Callers holding an
/// [`SftpFs`] whose connection dropped get `KError::Disconnected` and simply ask again.
pub struct SftpFsFactory {
    sessions: Arc<dyn SessionManager>,
    events: Mutex<broadcast::Receiver<CoreEvent>>,
    open: Mutex<HashMap<SessionId, Slot>>,
}

impl SftpFsFactory {
    /// Opens no channel yet: each session gets one on its first `fs` call.
    pub fn new(deps: SftpDeps) -> Self {
        Self {
            sessions: deps.sessions,
            events: Mutex::new(deps.events.subscribe()),
            open: Mutex::new(HashMap::new()),
        }
    }

    /// Forgets the channels of sessions the bus reported as reconnecting or ended.
    fn forget_replaced_sessions(&self) {
        let mut replaced = Vec::new();
        {
            let mut events = locked(&self.events);
            loop {
                match events.try_recv() {
                    Ok(CoreEvent::SessionState {
                        session,
                        state: SessionState::Reconnecting { .. } | SessionState::Disconnected { .. },
                        ..
                    }) => replaced.push(session),
                    // A lag loses events; dead channels are still noticed by `is_alive`.
                    Ok(_) | Err(TryRecvError::Lagged(_)) => {}
                    Err(TryRecvError::Empty | TryRecvError::Closed) => break,
                }
            }
        }
        if !replaced.is_empty() {
            let mut open = locked(&self.open);
            for session in replaced {
                open.remove(&session);
            }
        }
    }

    fn slot(&self, session: SessionId) -> Slot {
        Arc::clone(locked(&self.open).entry(session).or_default())
    }
}

#[async_trait]
impl RemoteFsFactory for SftpFsFactory {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        self.forget_replaced_sessions();
        let slot = self.slot(session);
        let mut current = slot.lock().await;
        if let Some(fs) = current.as_ref().filter(|fs| fs.is_alive()) {
            return Ok(Arc::clone(fs) as Arc<dyn RemoteFs>);
        }
        let io = self
            .sessions
            .open_subsystem(session, SFTP_SUBSYSTEM)
            .await?;
        let channel = SftpChannel::start(io).await?;
        let fs = Arc::new(SftpFs::new(Arc::new(channel)));
        *current = Some(Arc::clone(&fs));
        Ok(fs)
    }
}
