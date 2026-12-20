//! What forwards know about sessions: the phase of each session a forward runs on (fed from
//! `SessionState` events) and which hosts are online (for autostart).

mod online;
mod phase;
mod phases;

pub(crate) use online::*;
pub(crate) use phase::*;
pub(crate) use phases::*;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks `mutex`; a panic elsewhere while it was held leaves plain bookkeeping behind, so the
/// data is used as it is. Never held across `.await`.
pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
