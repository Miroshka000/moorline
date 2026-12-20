//! Small helpers for shared state and the event bus.

use moorline_api::event::CoreEvent;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::broadcast;

/// Locks `mutex`, keeping the data if a thread panicked while holding it: the data stays
/// consistent because every critical section here is a few plain assignments. Never held
/// across `.await`.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Publishes on the core bus. A bus without subscribers is normal, so the `SendError` it
/// returns then carries no information.
pub(crate) fn publish(events: &broadcast::Sender<CoreEvent>, event: CoreEvent) {
    let _no_subscribers_is_fine = events.send(event);
}
