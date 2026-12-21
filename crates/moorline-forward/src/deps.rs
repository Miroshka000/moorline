use moorline_api::event::CoreEvent;
use moorline_api::ssh::SessionManager;
use moorline_api::store::HostStore;
use std::sync::Arc;
use tokio::sync::broadcast;

/// What [`crate::SshForwardManager`] needs from the rest of the core.
pub struct ForwardDeps {
    /// Sessions, `direct-tcpip` channels and `tcpip-forward` requests.
    pub sessions: Arc<dyn SessionManager>,
    /// Hosts to check in `open`, and the saved forwards started when a host comes online.
    pub hosts: Arc<dyn HostStore>,
    /// The core event bus: `ForwardState` goes out, `SessionState` comes in.
    pub events: broadcast::Sender<CoreEvent>,
}
