//! The registry of sessions: lookups that answer `NotFound` or `Disconnected` like the contract
//! says, state changes on the bus, and ending a session for everybody.

use super::entry::SessionEntry;
use crate::agent_forward::AgentGrants;
use crate::connect::Connection;
use crate::options::SshDeps;
use crate::sync::{locked, publish};
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::SessionInfo;
use moorline_api::{KError, KResult};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

/// Ended sessions remembered so that calls on them answer `Disconnected`.
const ENDED_REMEMBERED: usize = 4096;

#[derive(Default)]
struct Ended {
    order: VecDeque<SessionId>,
    ids: HashSet<SessionId>,
}

impl Ended {
    fn remember(&mut self, id: SessionId) {
        if self.ids.insert(id) {
            self.order.push_back(id);
        }
        while self.order.len() > ENDED_REMEMBERED {
            if let Some(oldest) = self.order.pop_front() {
                self.ids.remove(&oldest);
            }
        }
    }
}

pub(crate) struct Inner {
    pub deps: SshDeps,
    pub grants: Arc<AgentGrants>,
    sessions: Mutex<HashMap<SessionId, Arc<SessionEntry>>>,
    ended: Mutex<Ended>,
}

impl Inner {
    pub(crate) fn new(deps: SshDeps) -> Self {
        Self {
            deps,
            grants: Arc::new(AgentGrants::default()),
            sessions: Mutex::new(HashMap::new()),
            ended: Mutex::new(Ended::default()),
        }
    }

    /// Records `state` and announces it (nothing but `Disconnected` after a stop).
    pub(crate) fn publish_state(&self, entry: &SessionEntry, state: SessionState) {
        entry.transition(state, |state| {
            let event = CoreEvent::SessionState {
                session: entry.id,
                host: entry.host,
                state,
            };
            publish(&self.deps.events, event);
        });
    }

    pub(crate) fn insert(&self, entry: Arc<SessionEntry>) {
        locked(&self.sessions).insert(entry.id, entry);
    }

    /// Every session, oldest connection first.
    pub(crate) fn sessions(&self) -> Vec<SessionInfo> {
        let mut infos: Vec<SessionInfo> =
            locked(&self.sessions).values().map(|e| e.info()).collect();
        infos.sort_by_key(|info| (info.connected_at, info.id));
        infos
    }

    /// A connected shared session of `host`, for `ConnectOptions::reuse`; a session opened
    /// without `reuse` stays its opener's own.
    pub(crate) fn reusable(&self, host: HostId) -> Option<Arc<SessionEntry>> {
        locked(&self.sessions)
            .values()
            .find(|e| {
                e.host == host
                    && e.shared
                    && e.info().state == SessionState::Connected
                    && e.connection().is_some()
            })
            .cloned()
    }

    pub(crate) fn has_ended(&self, id: SessionId) -> bool {
        locked(&self.ended).ids.contains(&id)
    }

    fn entry(&self, id: SessionId) -> KResult<Arc<SessionEntry>> {
        if let Some(entry) = locked(&self.sessions).get(&id) {
            return Ok(Arc::clone(entry));
        }
        if self.has_ended(id) {
            Err(KError::Disconnected)
        } else {
            Err(KError::NotFound(format!("session {id}")))
        }
    }

    /// The session and its connection; `Disconnected` while it reconnects or after it ended.
    pub(crate) fn live(&self, id: SessionId) -> KResult<(Arc<SessionEntry>, Arc<Connection>)> {
        let entry = self.entry(id)?;
        let connection = entry.connection().ok_or(KError::Disconnected)?;
        Ok((entry, connection))
    }

    /// Ends the session for every holder: `Disconnected` on the bus, the connection closed in
    /// the background. `false` when it was not running.
    pub(crate) fn end(&self, id: SessionId, reason: Option<String>) -> bool {
        let Some(entry) = locked(&self.sessions).remove(&id) else {
            return false;
        };
        locked(&self.ended).remember(id);
        entry.request_stop();
        let connection = entry.take_connection();
        self.publish_state(&entry, SessionState::Disconnected { reason });
        if let (Some(connection), Ok(runtime)) = (connection, tokio::runtime::Handle::try_current())
        {
            runtime.spawn(async move { connection.close().await });
        }
        true
    }

    /// Ends every session (the manager is going away).
    pub(crate) fn end_all(&self) {
        let ids: Vec<SessionId> = locked(&self.sessions).keys().copied().collect();
        for id in ids {
            self.end(id, Some("Moorline closed the session".to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ended_ids_are_remembered_up_to_a_limit() {
        let mut ended = Ended::default();
        let first = SessionId::new();
        ended.remember(first);
        ended.remember(first);
        assert_eq!(ended.order.len(), 1);
        for _ in 0..ENDED_REMEMBERED {
            ended.remember(SessionId::new());
        }
        assert!(!ended.ids.contains(&first));
        assert_eq!(ended.ids.len(), ENDED_REMEMBERED);
    }
}
