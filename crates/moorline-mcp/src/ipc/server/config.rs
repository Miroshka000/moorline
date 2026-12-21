use crate::AgentToken;
use crate::ipc::{HANDOVER_DRAIN, IpcEndpoint};
use std::time::Duration;

/// What [`IpcServer::bind`](super::IpcServer::bind) needs.
pub struct IpcServerConfig {
    /// `IpcEndpoint::for_current_user()` in the app.
    pub endpoint: IpcEndpoint,
    /// `AgentToken::load_or_create(config_dir)`; a rotated one goes to `ServerControl::set_token`.
    pub token: AgentToken,
    /// Reported to bridges in `HelloOk`.
    pub app_version: String,
    /// `--headless-agent`: hands the endpoint over to a GUI that asks for it. A GUI takes the
    /// endpoint over from a headless holder and refuses to hand it over itself.
    pub headless: bool,
}

/// Bounds of one server.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ServerLimits {
    /// The first frame, `Hello`, must arrive within this.
    pub(crate) hello_timeout: Duration,
    /// Calls one connection may run at once.
    pub(crate) calls_per_connection: usize,
    /// Connections served at once.
    pub(crate) connections: usize,
    /// How long a handing-over instance lets its calls in flight finish before cancelling them.
    pub(crate) handover_drain: Duration,
}

impl Default for ServerLimits {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(10),
            calls_per_connection: 64,
            connections: 32,
            handover_drain: HANDOVER_DRAIN,
        }
    }
}
