//! Small helpers shared by the whole crate.

use moorline_api::event::CoreEvent;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio::sync::broadcast;

/// Locks a mutex that is never held across `.await`. A panic in another holder does not poison
/// the data for the rest of the session: every holder leaves it consistent between statements.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Publishes on the core bus. Nobody listening is normal (the UI may not be up), so the
/// `SendError` that means exactly that is dropped.
pub fn publish(events: &broadcast::Sender<CoreEvent>, event: CoreEvent) {
    let _no_subscribers_is_fine = events.send(event);
}
