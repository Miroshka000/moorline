use super::{SessionPhase, locked};
use moorline_api::event::SessionState;
use moorline_api::ids::SessionId;
use moorline_api::ssh::SessionInfo;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::watch;

/// Phases of the sessions forwards run on. Only watched sessions are tracked: a forward starts
/// watching with the session's current state, events move it on from there.
#[derive(Default)]
pub(crate) struct SessionPhases {
    watched: Mutex<HashMap<SessionId, watch::Sender<SessionPhase>>>,
}

impl SessionPhases {
    /// Follows `session`, which is in `current` state now (from `SessionManager::sessions`).
    pub(crate) fn watch(
        &self,
        session: SessionId,
        current: Option<&SessionState>,
    ) -> watch::Receiver<SessionPhase> {
        let mut watched = locked(&self.watched);
        // Sessions no forward follows any more.
        watched.retain(|_, phase| !phase.is_closed());
        watched
            .entry(session)
            .or_insert_with(|| watch::channel(SessionPhase::from_state(current)).0)
            .subscribe()
    }

    /// A `SessionState` event.
    pub(crate) fn apply(&self, session: SessionId, state: &SessionState) {
        if let Some(phase) = locked(&self.watched).get(&session) {
            advance(phase, state);
        }
    }

    /// After missed events: every watched session moves to its state in `sessions` (a session
    /// that is not there has ended).
    pub(crate) fn resync(&self, sessions: &[SessionInfo]) {
        let gone = SessionState::Disconnected { reason: None };
        for (id, phase) in locked(&self.watched).iter() {
            let state = sessions
                .iter()
                .find(|info| info.id == *id)
                .map_or(&gone, |info| &info.state);
            advance(phase, state);
        }
    }
}

fn advance(phase: &watch::Sender<SessionPhase>, state: &SessionState) {
    phase.send_if_modified(|current| match current.next(state) {
        Some(next) => {
            *current = next;
            true
        }
        None => false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Link;
    use moorline_api::ids::HostId;

    fn info(id: SessionId, state: SessionState) -> SessionInfo {
        SessionInfo {
            id,
            host: HostId::new(),
            state,
            server_version: None,
            remote_os: None,
            connected_at: None,
        }
    }

    #[test]
    fn events_move_watched_sessions_only() {
        let phases = SessionPhases::default();
        let (watched, other) = (SessionId::new(), SessionId::new());
        let rx = phases.watch(watched, Some(&SessionState::Connected));
        phases.apply(watched, &SessionState::Reconnecting { attempt: 1 });
        phases.apply(other, &SessionState::Reconnecting { attempt: 1 });
        assert_eq!(rx.borrow().link, Link::Down);
        phases.apply(watched, &SessionState::Connected);
        assert_eq!(rx.borrow().generation, 1);
        assert_eq!(locked(&phases.watched).len(), 1);
    }

    #[test]
    fn resync_ends_sessions_that_are_gone() {
        let phases = SessionPhases::default();
        let (kept, gone) = (SessionId::new(), SessionId::new());
        let kept_rx = phases.watch(kept, Some(&SessionState::Reconnecting { attempt: 1 }));
        let gone_rx = phases.watch(gone, Some(&SessionState::Connected));
        phases.resync(&[info(kept, SessionState::Connected)]);
        assert_eq!(kept_rx.borrow().link, Link::Up);
        assert_eq!(kept_rx.borrow().generation, 1);
        assert!(matches!(gone_rx.borrow().link, Link::Ended(_)));
    }

    #[test]
    fn sessions_nobody_watches_are_forgotten() {
        let phases = SessionPhases::default();
        drop(phases.watch(SessionId::new(), Some(&SessionState::Connected)));
        let _kept = phases.watch(SessionId::new(), Some(&SessionState::Connected));
        assert_eq!(locked(&phases.watched).len(), 1);
    }
}
