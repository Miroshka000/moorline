use super::ExecTable;
use crate::sync::{locked, publish};
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::{HostId, SessionId};
use moorline_api::interact::Interaction;
use moorline_api::model::Host;
use moorline_api::ssh::{IncomingForward, SessionInfo, SessionLease};
use moorline_api::store::{HostStore, KnownHosts};
use moorline_api::{KError, KResult};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, watch};

/// How long a session without leases stays up.
pub const FAKE_IDLE_DISCONNECT: Duration = Duration::from_secs(30);

/// What the fake SSH layer needs, like `SshDeps` of the real one.
pub struct FakeSshDeps {
    pub hosts: Arc<dyn HostStore>,
    pub known_hosts: Arc<dyn KnownHosts>,
    pub interaction: Arc<dyn Interaction>,
    pub events: broadcast::Sender<CoreEvent>,
    pub exec: ExecTable,
}

/// [`SessionManager`](moorline_api::ssh::SessionManager) without a network: hosts come from the
/// `HostStore`, the server's host key from [`crate::fixtures::host_public_key`] (checked through
/// `KnownHosts` and `Interaction` like the real thing), commands from the [`ExecTable`].
/// Shells are fake interactive shells, direct-tcpip channels echo, subsystems are unsupported.
/// Test hooks: [`Self::fail_next_connect`], [`Self::drop_connection`],
/// [`Self::connect_remote_forward`].
pub struct FakeSessionManager {
    pub(super) inner: Arc<Inner>,
}

pub(super) struct Inner {
    pub(super) deps: FakeSshDeps,
    pub(super) idle: Duration,
    pub(super) state: Mutex<State>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) sessions: HashMap<SessionId, Session>,
    /// Sessions ended by `disconnect`: calls on them fail with `Disconnected`.
    pub(super) closed: HashSet<SessionId>,
    pub(super) failures: HashMap<HostId, KError>,
    pub(super) remote_forwards: HashMap<(SessionId, String, u16), mpsc::Sender<IncomingForward>>,
    pub(super) next_port: u16,
}

pub(super) struct Session {
    pub(super) info: SessionInfo,
    pub(super) host: Host,
    /// Opened with `reuse: true`; only such sessions are handed to later `reuse: true` calls, so a
    /// transfer's dedicated connection stays its own.
    pub(super) shared: bool,
    pub(super) hold: Weak<LeaseHold>,
    /// Bumped when the connection drops: every channel of the old connection ends.
    pub(super) epoch: watch::Sender<u64>,
}

/// Dropped with the last lease: the session disconnects after the idle time.
pub(super) struct LeaseHold {
    session: SessionId,
    manager: Weak<Inner>,
}

impl Drop for LeaseHold {
    fn drop(&mut self) {
        let (Some(inner), Ok(runtime)) = (
            self.manager.upgrade(),
            tokio::runtime::Handle::try_current(),
        ) else {
            return;
        };
        let session = self.session;
        runtime.spawn(async move {
            tokio::time::sleep(inner.idle).await;
            let unused = locked(&inner.state)
                .sessions
                .get(&session)
                .is_some_and(|s| s.hold.strong_count() == 0);
            if unused {
                inner.end(session, Some("idle".to_owned()));
            }
        });
    }
}

impl FakeSessionManager {
    pub fn new(deps: FakeSshDeps) -> Self {
        Self::with_idle(deps, FAKE_IDLE_DISCONNECT)
    }

    /// Like [`Self::new`] with another idle-disconnect delay.
    pub fn with_idle(deps: FakeSshDeps, idle: Duration) -> Self {
        let state = State {
            next_port: 30_000,
            ..State::default()
        };
        Self {
            inner: Arc::new(Inner {
                deps,
                idle,
                state: Mutex::new(state),
            }),
        }
    }

    /// The next `connect` to `host` fails with `error` (e.g. `KError::Connection`).
    pub fn fail_next_connect(&self, host: HostId, error: KError) {
        locked(&self.inner.state).failures.insert(host, error);
    }

    /// The connection drops and comes back under the same id: `Reconnecting` → `Connected`;
    /// shells and streams of the old connection end.
    pub fn drop_connection(&self, session: SessionId) -> KResult<()> {
        let host = {
            let state = locked(&self.inner.state);
            let entry = state
                .sessions
                .get(&session)
                .ok_or_else(|| unknown(session))?;
            entry.epoch.send_modify(|epoch| *epoch += 1);
            entry.host.id
        };
        self.inner
            .set_state(session, host, SessionState::Reconnecting { attempt: 1 });
        self.inner.set_state(session, host, SessionState::Connected);
        Ok(())
    }
}

impl Inner {
    pub(super) fn set_state(&self, session: SessionId, host: HostId, state: SessionState) {
        if let Some(entry) = locked(&self.state).sessions.get_mut(&session) {
            entry.info.state = state.clone();
        }
        publish(
            &self.deps.events,
            CoreEvent::SessionState {
                session,
                host,
                state,
            },
        );
    }

    /// Ends a session for every holder.
    pub(super) fn end(&self, session: SessionId, reason: Option<String>) -> Option<HostId> {
        let removed = {
            let mut state = locked(&self.state);
            state.closed.insert(session);
            state.remote_forwards.retain(|(s, _, _), _| *s != session);
            state.sessions.remove(&session)
        }?;
        removed.epoch.send_modify(|epoch| *epoch += 1);
        let host = removed.host.id;
        let state = SessionState::Disconnected { reason };
        publish(
            &self.deps.events,
            CoreEvent::SessionState {
                session,
                host,
                state,
            },
        );
        Some(host)
    }

    /// A lease on `session`, sharing the hold of the leases still alive.
    pub(super) fn lease(self: &Arc<Self>, session: SessionId) -> KResult<SessionLease> {
        let mut state = locked(&self.state);
        let entry = state
            .sessions
            .get_mut(&session)
            .ok_or_else(|| unknown(session))?;
        let hold = entry.hold.upgrade().unwrap_or_else(|| {
            let hold = Arc::new(LeaseHold {
                session,
                manager: Arc::downgrade(self),
            });
            entry.hold = Arc::downgrade(&hold);
            hold
        });
        Ok(SessionLease::new(session, hold))
    }

    /// The host and epoch of a live, connected session.
    pub(super) fn live(&self, session: SessionId) -> KResult<(Host, watch::Receiver<u64>)> {
        let state = locked(&self.state);
        if state.closed.contains(&session) {
            return Err(KError::Disconnected);
        }
        let entry = state
            .sessions
            .get(&session)
            .ok_or_else(|| unknown(session))?;
        if entry.info.state != SessionState::Connected {
            return Err(KError::Disconnected);
        }
        Ok((entry.host.clone(), entry.epoch.subscribe()))
    }
}

pub(super) fn unknown(session: SessionId) -> KError {
    KError::NotFound(format!("session {session}"))
}
