use moorline_mcp::AgentToken;
use moorline_mcp::ipc::ServerControl;
use std::sync::{Arc, OnceLock};
use tokio::sync::watch;

/// Reaches the bridge server once it is bound: a rotated token takes effect without a restart,
/// and closing the window stops the server or the wait for it.
#[derive(Clone)]
pub struct BridgeControl {
    server: Arc<OnceLock<ServerControl>>,
    closing: Arc<watch::Sender<bool>>,
}

impl Default for BridgeControl {
    fn default() -> Self {
        Self {
            server: Arc::default(),
            closing: Arc::new(watch::channel(false).0),
        }
    }
}

impl BridgeControl {
    /// Bridges must present `token` from now on; those holding the old one are refused.
    pub fn set_token(&self, token: AgentToken) {
        if let Some(server) = self.server.get() {
            server.set_token(token);
        }
    }

    /// Stops serving, or waiting to serve (the window is closing).
    pub fn shutdown(&self) {
        self.closing.send_replace(true);
        if let Some(server) = self.server.get() {
            server.shutdown();
        }
    }

    /// Whether this window serves agents.
    pub fn is_serving(&self) -> bool {
        self.server.get().is_some()
    }

    /// Changes to `true` when the window closes.
    pub(super) fn closing(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    /// Hands the bound server to the control; `false` when it must not serve (started twice, or
    /// the window closed while it was binding, in which case it is shut down here).
    pub(super) fn attach(&self, server: ServerControl) -> bool {
        if self.server.set(server).is_err() {
            tracing::warn!("the agent bridge was started twice; the second one stops");
            return false;
        }
        if *self.closing.borrow() {
            self.shutdown();
            return false;
        }
        true
    }
}
