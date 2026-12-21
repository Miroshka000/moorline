//! What keeps a session up: every lease and every open channel holds the same [`Hold`].

use std::sync::{Arc, Weak};
use tokio::sync::Notify;

/// One shared hold on a session.
pub(crate) type Hold = Arc<LeaseHold>;

/// Shared by all leases and channels of a session; when the last one goes, the session's
/// supervisor is woken to start the idle countdown.
pub(crate) struct LeaseHold {
    pub(super) released: Weak<Notify>,
}

impl Drop for LeaseHold {
    fn drop(&mut self) {
        if let Some(released) = self.released.upgrade() {
            released.notify_one();
        }
    }
}

/// A hold that belongs to no session, for unit tests of things that store one.
#[cfg(test)]
pub(crate) fn test_hold() -> Hold {
    Arc::new(LeaseHold {
        released: Weak::new(),
    })
}
