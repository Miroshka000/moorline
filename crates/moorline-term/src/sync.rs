//! Locking that survives a poisoned mutex: every critical section here only copies or moves
//! plain data, so the value is still consistent after a panic elsewhere.

use std::sync::{Mutex, MutexGuard, PoisonError};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
