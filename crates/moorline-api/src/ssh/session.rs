use crate::event::SessionState;
use crate::ids::{HostId, SessionId};
use std::any::Any;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct ConnectOptions {
    /// Reuse an existing healthy *shared* session to the same host (one opened with `reuse: true`)
    /// if there is one (the UI and the agent do); `reuse: false` opens a dedicated connection that
    /// later `reuse: true` calls never get (transfers use it).
    pub reuse: bool,
    pub timeout: Option<Duration>,
    /// MCP client whose tool call asked for the connection; `None` = the user. Shown in the
    /// host-key and password questions.
    pub initiator: Option<String>,
}

/// A hold on a live session. Clones share the hold; once the last one is dropped the manager
/// disconnects after the session has been idle for a while. [`super::SessionManager::disconnect`]
/// ends the session for every holder: their work fails with `KError::Disconnected`.
#[derive(Clone)]
pub struct SessionLease {
    pub id: SessionId,
    _hold: Arc<dyn Any + Send + Sync>,
}

impl SessionLease {
    /// For `SessionManager` implementations: `hold` is dropped when the last clone of this lease is.
    pub fn new(id: SessionId, hold: Arc<dyn Any + Send + Sync>) -> Self {
        Self { id, _hold: hold }
    }
}

impl fmt::Debug for SessionLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionLease")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: SessionId,
    pub host: HostId,
    pub state: SessionState,
    pub server_version: Option<String>,
    pub remote_os: Option<String>,
    pub connected_at: Option<chrono::DateTime<chrono::Utc>>,
}
