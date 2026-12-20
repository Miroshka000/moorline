use super::running::Running;
use super::table::{Entry, Removed, Table, Ticket};
use crate::session::locked;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardInfo, ForwardSpec, ForwardState};
use moorline_api::ids::ForwardId;
use moorline_api::{KError, KResult};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::broadcast;
use tokio::task::AbortHandle;

/// The forwards `list()` shows, in the order they were opened. A state change is published as
/// `ForwardState` while the table is locked, so events arrive in the order of the changes.
pub(crate) struct Registry {
    events: broadcast::Sender<CoreEvent>,
    table: Mutex<Table>,
    starts: AtomicU64,
}

impl Registry {
    pub(crate) fn new(events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            events,
            table: Mutex::default(),
            starts: AtomicU64::new(0),
        }
    }

    /// Lists `id` as `Starting`; `Conflict` when it is listed already.
    pub(crate) fn insert(&self, id: ForwardId, spec: ForwardSpec) -> KResult<Ticket> {
        let mut table = locked(&self.table);
        if table.closed {
            return Err(KError::Cancelled);
        }
        if table.lists(id) {
            return Err(KError::Conflict(format!("forward {id} is open already")));
        }
        let ticket = Ticket::new(id, self.starts.fetch_add(1, Ordering::Relaxed));
        table.entries.push(Entry {
            ticket: ticket.clone(),
            spec,
            state: ForwardState::Starting,
            running: None,
            expiry: None,
        });
        self.publish(id, ForwardState::Starting);
        Ok(ticket)
    }

    /// The timer that closes this start at `expires_at`; aborted at once when the start is gone.
    pub(crate) fn set_expiry(&self, ticket: &Ticket, expiry: AbortHandle) {
        match locked(&self.table).entry(ticket) {
            Some(entry) => entry.expiry = Some(expiry),
            None => expiry.abort(),
        }
    }

    /// Hands the runner to its forward and marks it `Listening`. The runner comes back when the
    /// forward was closed, or failed, while it was starting.
    pub(crate) fn attach(
        &self,
        ticket: &Ticket,
        bound_port: u16,
        running: Running,
    ) -> Result<(), Running> {
        let mut table = locked(&self.table);
        let Some(entry) = table
            .entry(ticket)
            .filter(|entry| entry.state == ForwardState::Starting)
        else {
            return Err(running);
        };
        let state = ForwardState::Listening { bound_port };
        entry.running = Some(running);
        entry.state = state.clone();
        self.publish(ticket.id, state);
        Ok(())
    }

    /// A new state for this start (no event when nothing changes or the start is gone).
    pub(crate) fn update(&self, ticket: &Ticket, state: ForwardState) {
        let mut table = locked(&self.table);
        if let Some(entry) = table.entry(ticket)
            && entry.state != state
        {
            entry.state = state.clone();
            self.publish(ticket.id, state);
        }
    }

    /// The session of this start ended: the forward stays listed as `Failed`. Returns its
    /// runner and lease, to be dropped outside the lock.
    pub(crate) fn session_ended(&self, ticket: &Ticket, error: String) -> Option<Running> {
        let mut table = locked(&self.table);
        let entry = table.entry(ticket)?;
        let state = ForwardState::Failed { error };
        entry.state = state.clone();
        self.publish(ticket.id, state);
        entry.running.take()
    }

    /// Takes `id` out of the table; the caller stops what runs and announces `Stopped`.
    pub(crate) fn take(&self, id: ForwardId) -> Option<Removed> {
        locked(&self.table).remove(id, |_| true)
    }

    /// Like [`Self::take`], for this start only.
    pub(crate) fn take_ticket(&self, ticket: &Ticket) -> Option<Removed> {
        locked(&self.table).remove_ticket(ticket)
    }

    /// Like [`Self::take`], only while `id` is `Failed`: a start racing with this one keeps
    /// what it started.
    pub(crate) fn take_failed(&self, id: ForwardId) -> Option<Removed> {
        locked(&self.table).remove(id, |entry| {
            matches!(entry.state, ForwardState::Failed { .. })
        })
    }

    pub(crate) fn is_listed(&self, id: ForwardId) -> bool {
        locked(&self.table).lists(id)
    }

    pub(crate) fn list(&self) -> Vec<ForwardInfo> {
        locked(&self.table)
            .entries
            .iter()
            .map(Entry::info)
            .collect()
    }

    /// Closes the table for good and takes everything out (the manager is dropped).
    pub(crate) fn close_all(&self) -> Vec<Removed> {
        let mut table = locked(&self.table);
        table.closed = true;
        table.entries.drain(..).map(Removed::from).collect()
    }

    pub(crate) fn publish(&self, forward: ForwardId, state: ForwardState) {
        // A bus without subscribers is normal; the state is in `list()` either way.
        let _no_subscribers = self.events.send(CoreEvent::ForwardState { forward, state });
    }
}
