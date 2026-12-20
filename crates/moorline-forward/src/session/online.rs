use super::locked;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::SessionInfo;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Hosts with a live session (connected or reconnecting). A host comes online with its first
/// one: more sessions to it (transfers open their own) and reconnects do not count again, so a
/// saved forward the user closed stays closed until the host has been offline.
#[derive(Default)]
pub(crate) struct OnlineHosts {
    live: Mutex<HashMap<HostId, HashSet<SessionId>>>,
}

impl OnlineHosts {
    /// A `SessionState` event; true when it brought `host` online.
    pub(crate) fn apply(&self, host: HostId, session: SessionId, state: &SessionState) -> bool {
        let mut live = locked(&self.live);
        match state {
            SessionState::Connected => {
                let sessions = live.entry(host).or_default();
                let first = sessions.is_empty();
                sessions.insert(session) && first
            }
            SessionState::Disconnected { .. } => {
                if let Some(sessions) = live.get_mut(&host) {
                    sessions.remove(&session);
                    if sessions.is_empty() {
                        live.remove(&host);
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// Rebuilds the table from `sessions` (after missed events); returns the hosts that came
    /// online meanwhile.
    pub(crate) fn resync(&self, sessions: &[SessionInfo]) -> Vec<HostId> {
        let mut fresh: HashMap<HostId, HashSet<SessionId>> = HashMap::new();
        for info in sessions.iter().filter(|info| {
            matches!(
                info.state,
                SessionState::Connected | SessionState::Reconnecting { .. }
            )
        }) {
            fresh.entry(info.host).or_default().insert(info.id);
        }
        let mut live = locked(&self.live);
        let came_online = fresh
            .keys()
            .filter(|host| !live.contains_key(host))
            .copied()
            .collect();
        *live = fresh;
        came_online
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONNECTED: SessionState = SessionState::Connected;

    fn disconnected() -> SessionState {
        SessionState::Disconnected { reason: None }
    }

    #[test]
    fn only_the_first_session_brings_a_host_online() {
        let online = OnlineHosts::default();
        let host = HostId::new();
        let (first, second) = (SessionId::new(), SessionId::new());
        assert!(online.apply(host, first, &CONNECTED));
        assert!(!online.apply(host, second, &CONNECTED));
        // A reconnect of a session already counted.
        assert!(!online.apply(host, first, &SessionState::Reconnecting { attempt: 1 }));
        assert!(!online.apply(host, first, &CONNECTED));
        assert!(!online.apply(host, first, &disconnected()));
        assert!(!online.apply(host, second, &disconnected()));
        assert!(
            online.apply(host, first, &CONNECTED),
            "offline, then online"
        );
    }

    #[test]
    fn resync_reports_hosts_that_came_online() {
        let online = OnlineHosts::default();
        let (known, new) = (HostId::new(), HostId::new());
        online.apply(known, SessionId::new(), &CONNECTED);
        let info = |host, state| SessionInfo {
            id: SessionId::new(),
            host,
            state,
            server_version: None,
            remote_os: None,
            connected_at: None,
        };
        let sessions = [
            info(known, CONNECTED),
            info(new, SessionState::Reconnecting { attempt: 2 }),
            info(HostId::new(), SessionState::Authenticating),
        ];
        assert_eq!(online.resync(&sessions), vec![new]);
        assert!(online.resync(&sessions).is_empty());
    }
}
