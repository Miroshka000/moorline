use super::inner::Inner;
use super::table::Ticket;
use chrono::{DateTime, Utc};
use std::sync::Arc;
use tokio::task::AbortHandle;
use tracing::info;

impl Inner {
    /// Closes this start of the forward at `at`. The wall clock is read again after every
    /// sleep, so a clock set back does not close it early.
    pub(crate) fn schedule_expiry(
        self: &Arc<Self>,
        ticket: Ticket,
        at: DateTime<Utc>,
    ) -> AbortHandle {
        let inner = Arc::clone(self);
        tokio::spawn(async move {
            while let Ok(left) = (at - Utc::now()).to_std() {
                if left.is_zero() {
                    break;
                }
                tokio::time::sleep(left).await;
            }
            inner.expire(&ticket).await;
        })
        .abort_handle()
    }

    async fn expire(&self, ticket: &Ticket) {
        let Some(mut removed) = self.registry.take_ticket(ticket) else {
            return;
        };
        // This task is the expiry timer: aborting it would stop the teardown halfway.
        removed.expiry = None;
        info!(forward = %ticket.id, "forward expired");
        self.teardown(removed).await;
    }
}
