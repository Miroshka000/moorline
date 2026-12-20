//! Small concurrency helpers shared by the server and the client.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks `mutex`, taking the data over if another thread panicked while holding it: the maps it
/// guards stay consistent after any single insert or remove. Never held across `.await`.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
