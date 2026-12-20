use super::running::Running;
use crate::relay::Traffic;
use moorline_api::forward::{ForwardInfo, ForwardSpec, ForwardState};
use moorline_api::ids::ForwardId;
use std::sync::Arc;
use tokio::task::AbortHandle;

/// One start of a forward. A saved forward that is started again gets a new ticket, so a late
/// report from the runner or timer of an earlier start cannot touch it.
#[derive(Debug, Clone)]
pub(crate) struct Ticket {
    pub(crate) id: ForwardId,
    start: u64,
    pub(crate) traffic: Arc<Traffic>,
}

impl Ticket {
    pub(super) fn new(id: ForwardId, start: u64) -> Self {
        Self {
            id,
            start,
            traffic: Arc::default(),
        }
    }

    fn is(&self, other: &Ticket) -> bool {
        self.id == other.id && self.start == other.start
    }
}

/// A listed forward.
pub(super) struct Entry {
    pub(super) ticket: Ticket,
    pub(super) spec: ForwardSpec,
    pub(super) state: ForwardState,
    pub(super) running: Option<Running>,
    pub(super) expiry: Option<AbortHandle>,
}

impl Entry {
    pub(super) fn info(&self) -> ForwardInfo {
        let traffic = &self.ticket.traffic;
        ForwardInfo {
            id: self.ticket.id,
            spec: self.spec.clone(),
            state: self.state.clone(),
            active_connections: traffic.active_connections(),
            bytes_in: traffic.bytes_in(),
            bytes_out: traffic.bytes_out(),
        }
    }
}

/// The listed forwards, in the order they were opened.
#[derive(Default)]
pub(super) struct Table {
    pub(super) entries: Vec<Entry>,
    /// The manager is gone: nothing new may start.
    pub(super) closed: bool,
}

impl Table {
    pub(super) fn entry(&mut self, ticket: &Ticket) -> Option<&mut Entry> {
        self.entries
            .iter_mut()
            .find(|entry| entry.ticket.is(ticket))
    }

    pub(super) fn lists(&self, id: ForwardId) -> bool {
        self.entries.iter().any(|entry| entry.ticket.id == id)
    }

    /// Takes out the forward `id`, when `also` accepts it.
    pub(super) fn remove(
        &mut self,
        id: ForwardId,
        also: impl Fn(&Entry) -> bool,
    ) -> Option<Removed> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.ticket.id == id && also(entry))?;
        Some(self.entries.remove(index).into())
    }

    /// Takes out this start of a forward.
    pub(super) fn remove_ticket(&mut self, ticket: &Ticket) -> Option<Removed> {
        self.remove(ticket.id, |entry| entry.ticket.is(ticket))
    }
}

/// A forward taken out of the table, with whatever still runs for it.
pub(crate) struct Removed {
    pub(crate) id: ForwardId,
    pub(crate) running: Option<Running>,
    pub(crate) expiry: Option<AbortHandle>,
}

impl From<Entry> for Removed {
    fn from(entry: Entry) -> Self {
        Self {
            id: entry.ticket.id,
            running: entry.running,
            expiry: entry.expiry,
        }
    }
}
