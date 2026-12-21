//! One session as the manager tracks it: its info, hold, current connection and stop flag.
//! Its id survives reconnects; the connection inside it does not.

use super::lease::{Hold, LeaseHold};
use crate::connect::Connection;
use crate::sync::locked;
use chrono::Utc;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{SessionInfo, SessionLease};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{Notify, watch};

pub(crate) struct SessionEntry {
    pub id: SessionId,
    pub host: HostId,
    /// The MCP client that asked for the session, shown in questions; `None` = the user.
    pub initiator: Option<String>,
    /// Opened with `ConnectOptions::reuse`: later reusing connects may share it. A session
    /// opened without it (a transfer's own connection) is never handed to anybody else.
    pub shared: bool,
    info: Mutex<SessionInfo>,
    hold: Mutex<Weak<LeaseHold>>,
    connection: Mutex<Option<Arc<Connection>>>,
    stop: watch::Sender<bool>,
    /// Woken when the last holder lets go.
    pub released: Arc<Notify>,
}

impl SessionEntry {
    pub(crate) fn new(
        id: SessionId,
        host: HostId,
        initiator: Option<String>,
        shared: bool,
    ) -> Arc<Self> {
        let info = SessionInfo {
            id,
            host,
            state: SessionState::Connecting { via_jump: None },
            server_version: None,
            remote_os: None,
            connected_at: None,
        };
        Arc::new(Self {
            id,
            host,
            initiator,
            shared,
            info: Mutex::new(info),
            hold: Mutex::new(Weak::new()),
            connection: Mutex::new(None),
            stop: watch::channel(false).0,
            released: Arc::new(Notify::new()),
        })
    }

    /// The session's hold; a new one when nobody holds it right now.
    pub(crate) fn hold(&self) -> Hold {
        let mut slot = locked(&self.hold);
        if let Some(hold) = slot.upgrade() {
            return hold;
        }
        let hold = Arc::new(LeaseHold {
            released: Arc::downgrade(&self.released),
        });
        *slot = Arc::downgrade(&hold);
        hold
    }

    pub(crate) fn lease(&self) -> SessionLease {
        SessionLease::new(self.id, self.hold())
    }

    /// Whether a lease or a channel holds the session.
    pub(crate) fn held(&self) -> bool {
        locked(&self.hold).strong_count() > 0
    }

    /// The info with the OS the live connection knows of by now.
    pub(crate) fn info(&self) -> SessionInfo {
        let mut info = locked(&self.info).clone();
        if let Some(connection) = self.connection() {
            info.remote_os = connection.remote_os();
        }
        info
    }

    /// Records `state` and runs `announce` with it under the same lock, so the bus sees states
    /// in the order they happened. Once the session is stopped only `Disconnected` is taken: a
    /// reconnect that loses the race with `disconnect` announces nothing.
    pub(crate) fn transition(&self, state: SessionState, announce: impl FnOnce(SessionState)) {
        let mut info = locked(&self.info);
        let ending = matches!(state, SessionState::Disconnected { .. });
        if self.is_stopped() && !ending {
            return;
        }
        info.state = state.clone();
        announce(state);
    }

    pub(crate) fn connection(&self) -> Option<Arc<Connection>> {
        locked(&self.connection).clone()
    }

    /// Makes `connection` the live one, unless the session stopped meanwhile: then the
    /// connection comes back for closing. Checked under the lock that `take_connection` uses,
    /// so a session never ends with a connection left in it.
    pub(crate) fn install(&self, connection: Arc<Connection>) -> Result<(), Arc<Connection>> {
        let mut slot = locked(&self.connection);
        if self.is_stopped() {
            return Err(connection);
        }
        {
            let mut info = locked(&self.info);
            info.server_version = Some(connection.server_version.clone());
            info.remote_os = connection.remote_os();
            info.connected_at = Some(Utc::now());
        }
        *slot = Some(connection);
        Ok(())
    }

    pub(crate) fn take_connection(&self) -> Option<Arc<Connection>> {
        locked(&self.connection).take()
    }

    /// Asks the supervisor and any connect in flight to stop for good.
    pub(crate) fn request_stop(&self) {
        self.stop.send_replace(true);
    }

    pub(crate) fn stopped(&self) -> watch::Receiver<bool> {
        self.stop.subscribe()
    }

    pub(crate) fn is_stopped(&self) -> bool {
        *self.stop.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leases_share_one_hold_until_the_last_is_gone() {
        let entry = SessionEntry::new(SessionId::new(), HostId::new(), None, true);
        assert!(!entry.held());
        let a = entry.lease();
        let b = a.clone();
        let channel = entry.hold();
        assert!(entry.held());
        drop((a, b));
        assert!(entry.held(), "an open channel keeps the session");
        drop(channel);
        assert!(!entry.held());
        let _again = entry.lease();
        assert!(entry.held());
    }
}
