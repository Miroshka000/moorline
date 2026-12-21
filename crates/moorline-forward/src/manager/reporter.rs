use super::registry::Registry;
use super::table::Ticket;
use moorline_api::forward::ForwardState;
use std::sync::Arc;

/// How a runner tells the table about its forward.
#[derive(Clone)]
pub(crate) struct StateReporter {
    registry: Arc<Registry>,
    ticket: Ticket,
}

impl StateReporter {
    pub(crate) fn new(registry: Arc<Registry>, ticket: Ticket) -> Self {
        Self { registry, ticket }
    }

    pub(crate) fn set(&self, state: ForwardState) {
        self.registry.update(&self.ticket, state);
    }

    /// The session ended: the forward fails with `error` and lets go of its lease.
    pub(crate) fn session_ended(&self, error: String) {
        // The runner calling this is finishing; its handle and lease are dropped here.
        drop(self.registry.session_ended(&self.ticket, error));
    }
}
