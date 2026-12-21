use super::host_line::LineState;
use moorline_api::event::SessionState;
use moorline_api::ids::HostId;
use moorline_api::ssh::SessionInfo;
use std::collections::HashMap;

impl From<&SessionState> for LineState {
    fn from(state: &SessionState) -> Self {
        match state {
            SessionState::Connected => Self::Live,
            SessionState::Disconnected { .. } => Self::Down,
            SessionState::Connecting { .. }
            | SessionState::Authenticating
            | SessionState::Reconnecting { .. } => Self::Busy,
        }
    }
}

/// The best session of every host that has one: live beats busy beats down.
pub fn best_sessions(sessions: Vec<SessionInfo>) -> HashMap<HostId, SessionInfo> {
    let mut best: HashMap<HostId, SessionInfo> = HashMap::new();
    for session in sessions {
        let shown = best.get(&session.host);
        let line = |session: &SessionInfo| LineState::from(&session.state);
        if shown.is_none_or(|shown| line(&session) > line(shown)) {
            best.insert(session.host, session);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::SessionId;

    fn session(host: HostId, state: SessionState) -> SessionInfo {
        SessionInfo {
            id: SessionId::new(),
            host,
            state,
            server_version: None,
            remote_os: None,
            connected_at: None,
        }
    }

    #[test]
    fn a_host_shows_its_best_session() {
        let (web, db) = (HostId::new(), HostId::new());
        let sessions = best_sessions(vec![
            session(web, SessionState::Reconnecting { attempt: 2 }),
            session(web, SessionState::Connected),
            session(db, SessionState::Disconnected { reason: None }),
            session(db, SessionState::Authenticating),
        ]);
        let line = |host: &HostId| {
            let session = sessions.get(host)?;
            Some(LineState::from(&session.state))
        };
        assert_eq!(line(&web), Some(LineState::Live));
        assert_eq!(line(&db), Some(LineState::Busy));
        assert_eq!(line(&HostId::new()), None);
    }
}
