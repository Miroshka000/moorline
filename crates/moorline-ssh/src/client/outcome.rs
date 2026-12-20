//! What a hop's handler hands back: the handshake's result and the channels the server may open.

use super::RemoteForwards;
use crate::agent_forward::ForwardedAgent;
use crate::sync::locked;
use moorline_api::KError;
use std::sync::{Arc, Mutex};

/// What the handshake learned, read by the connect code after russh is done with it.
#[derive(Default)]
pub(crate) struct HandshakeOutcome {
    pub(super) rejection: Mutex<Option<KError>>,
    pub(super) server_version: Mutex<Option<String>>,
}

impl HandshakeOutcome {
    /// Why the host key was refused, if it was.
    pub(crate) fn take_rejection(&self) -> Option<KError> {
        locked(&self.rejection).take()
    }

    pub(crate) fn server_version(&self) -> String {
        locked(&self.server_version).clone().unwrap_or_default()
    }
}

/// Channels the server may open towards the last hop of a connection; shared by its handler
/// and its `Connection`.
#[derive(Clone)]
pub(crate) struct ServerChannels {
    pub forwards: Arc<RemoteForwards>,
    /// Present when the host forwards the agent.
    pub agent: Option<Arc<ForwardedAgent>>,
}
