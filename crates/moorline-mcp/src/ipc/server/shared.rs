use super::config::ServerLimits;
use super::control::TokenState;
use super::in_flight::InFlight;
use moorline_api::agent::AgentService;
use std::sync::Arc;
use tokio::sync::watch;

/// Where a server is in its life. It only moves forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    Serving,
    /// A GUI asked for the endpoint: new requests are refused, calls in flight finish.
    HandingOver,
    /// Connections close; calls still running are cancelled.
    Closing,
}

/// What every connection of one server shares.
pub(super) struct Shared {
    pub(super) agent: Arc<dyn AgentService>,
    pub(super) app_version: String,
    pub(super) headless: bool,
    pub(super) limits: ServerLimits,
    pub(super) token: watch::Receiver<TokenState>,
    pub(super) phase: watch::Sender<Phase>,
    pub(super) in_flight: Arc<InFlight>,
}

impl Shared {
    pub(super) fn phase(&self) -> Phase {
        *self.phase.borrow()
    }

    pub(super) fn advance(&self, to: Phase) {
        self.phase.send_if_modified(|phase| {
            let forward = *phase < to;
            if forward {
                *phase = to;
            }
            forward
        });
    }
}

/// Resolves once `phase` reaches `at_least` (or the server is gone).
pub(super) async fn reached(phase: &mut watch::Receiver<Phase>, at_least: Phase) {
    // An error means the sender, and with it the server, is gone: that also ends a wait.
    let _ = phase.wait_for(|phase| *phase >= at_least).await;
}
