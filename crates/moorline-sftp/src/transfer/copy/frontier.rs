//! [`Frontier`]: how far a file is written without gaps, from the acknowledged chunks.
//!
//! A written chunk keeps its slot in the file's window until the frontier passes it. So at most
//! a window of chunks lies beyond the frontier, written or not: a part interrupted at any moment
//! (cancel, crash) has holes only in its last window, which is what `Resume` skips back over.

use crate::sync::locked;
use crate::transfer::budget::Reservation;
use std::collections::BTreeMap;
use std::sync::Mutex;

pub(crate) struct Frontier {
    inner: Mutex<State>,
}

struct State {
    /// Everything below is written.
    contiguous: u64,
    /// Written ranges beyond `contiguous`: start → (end, the chunk's window slot).
    ahead: BTreeMap<u64, (u64, Reservation)>,
}

impl Frontier {
    pub(crate) fn new(start: u64) -> Self {
        Self {
            inner: Mutex::new(State {
                contiguous: start,
                ahead: BTreeMap::new(),
            }),
        }
    }

    /// Records that `[offset, offset + len)` is written; `held` is released once the frontier
    /// has passed it.
    pub(crate) fn mark(&self, offset: u64, len: u64, held: Reservation) {
        let released = {
            let mut guard = locked(&self.inner);
            let State { contiguous, ahead } = &mut *guard;
            ahead.insert(offset, (offset + len, held));
            let mut released = Vec::new();
            while let Some(entry) = ahead.first_entry() {
                if *entry.key() > *contiguous {
                    break;
                }
                let (end, held) = entry.remove();
                *contiguous = (*contiguous).max(end);
                released.push(held);
            }
            released
        };
        // Freed outside the lock: releasing a slot can wake a waiting reader.
        drop(released);
    }

    pub(crate) fn contiguous(&self) -> u64 {
        locked(&self.inner).contiguous
    }

    /// Forgets what was written beyond the gap (it is copied again) and returns its size.
    pub(crate) fn forget_ahead(&self) -> u64 {
        let ahead = std::mem::take(&mut locked(&self.inner).ahead);
        ahead.iter().map(|(start, (end, _))| end - start).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::budget::{MemoryBudget, reserve};
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    #[tokio::test]
    async fn the_frontier_moves_only_over_contiguous_writes_and_holds_slots_until_then() {
        let window = Arc::new(Semaphore::new(3));
        let budget = MemoryBudget::new(1000);
        let slot = || reserve(&window, &budget, 10);
        let frontier = Frontier::new(100);
        frontier.mark(110, 10, slot().await.unwrap());
        frontier.mark(130, 10, slot().await.unwrap());
        assert_eq!(frontier.contiguous(), 100);
        assert_eq!(
            window.available_permits(),
            1,
            "chunks beyond the gap keep their slots"
        );
        frontier.mark(100, 10, slot().await.unwrap());
        assert_eq!(frontier.contiguous(), 120);
        assert_eq!(window.available_permits(), 2);
        assert_eq!(frontier.forget_ahead(), 10);
        assert_eq!(window.available_permits(), 3);
        frontier.mark(120, 10, slot().await.unwrap());
        assert_eq!(frontier.contiguous(), 130, "forgotten writes do not count");
    }
}
