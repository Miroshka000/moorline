use super::inner::Inner;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::{HostId, SessionId};
use std::sync::Arc;
use tokio::sync::broadcast::{self, error::RecvError};
use tracing::debug;

/// Follows the core bus for the manager's lifetime: session phases for running forwards, and
/// autostart for hosts that come online. Missed events are made up from `sessions()`.
pub(crate) async fn follow_sessions(inner: Arc<Inner>, mut events: broadcast::Receiver<CoreEvent>) {
    inner.resync();
    loop {
        match events.recv().await {
            Ok(CoreEvent::SessionState {
                session,
                host,
                state,
            }) => inner.on_session_state(session, host, &state),
            Ok(_) => {}
            Err(RecvError::Lagged(missed)) => {
                debug!(missed, "the event bus lagged; reading sessions again");
                inner.resync();
            }
            Err(RecvError::Closed) => return,
        }
    }
}

impl Inner {
    fn on_session_state(self: &Arc<Self>, session: SessionId, host: HostId, state: &SessionState) {
        self.phases.apply(session, state);
        if self.online.apply(host, session, state) {
            self.autostart(host);
        }
    }

    fn resync(self: &Arc<Self>) {
        let sessions = self.sessions.sessions();
        self.phases.resync(&sessions);
        for host in self.online.resync(&sessions) {
            self.autostart(host);
        }
    }
}
