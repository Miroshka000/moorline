//! Small helpers every fake uses.

use moorline_api::event::CoreEvent;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::broadcast;

/// Locks `mutex`, recovering the data if another thread panicked while holding it: a fake keeps
/// serving the rest of a test instead of cascading panics. Never held across `.await`.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Publishes on the core bus. A bus without subscribers is normal (nobody listens yet), so the
/// `SendError` that `broadcast` returns then carries no information.
pub(crate) fn publish(events: &broadcast::Sender<CoreEvent>, event: CoreEvent) {
    let _no_subscribers_is_fine = events.send(event);
}
