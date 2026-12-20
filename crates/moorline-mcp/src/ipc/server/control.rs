use crate::AgentToken;
use std::sync::Arc;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Changes a running [`IpcServer`](super::IpcServer) from the app. Cheap to clone.
#[derive(Clone)]
pub struct ServerControl {
    pub(super) token: Arc<watch::Sender<TokenState>>,
    pub(super) shutdown: CancellationToken,
}

/// The token bridges must present, numbered so connections notice a rotation.
#[derive(Clone)]
pub(super) struct TokenState {
    pub(super) token: AgentToken,
    pub(super) generation: u64,
}

impl ServerControl {
    pub(super) fn new(token: AgentToken) -> Self {
        let (sender, _) = watch::channel(TokenState {
            token,
            generation: 0,
        });
        Self {
            token: Arc::new(sender),
            shutdown: CancellationToken::new(),
        }
    }

    /// New bridges must present `token` (from `AgentToken::rotate`); bridges that connected with
    /// an older one are disconnected and their running calls cancelled.
    pub fn set_token(&self, token: AgentToken) {
        self.token.send_modify(|state| {
            state.token = token;
            state.generation += 1;
        });
    }

    /// Stops serving: running calls are cancelled (pending approvals withdrawn), the endpoint is
    /// released and `serve` returns [`ServeEnd::ShutDown`](super::ServeEnd::ShutDown).
    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }
}
