//! The memory a copy may hold: chunks in flight per file and bytes over all transfers.

use moorline_api::{KError, KResult};
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Bytes of file data the engine holds in memory at once over all transfers (chunks read and
/// not yet written). Together with `TRANSFER_REQUESTS_IN_FLIGHT` per file it bounds memory no
/// matter how many files run at once.
pub const TRANSFER_MEMORY_BUDGET: usize = 48 * 1024 * 1024;

/// The engine-wide byte budget.
#[derive(Clone)]
pub(crate) struct MemoryBudget {
    bytes: Arc<Semaphore>,
}

impl MemoryBudget {
    pub(crate) fn new(bytes: usize) -> Self {
        Self {
            bytes: Arc::new(Semaphore::new(bytes)),
        }
    }
}

/// The right to hold one chunk: a slot of its file's window and its bytes of the budget.
/// Released when the chunk has been written.
#[derive(Debug)]
pub(crate) struct Reservation {
    _slot: OwnedSemaphorePermit,
    _bytes: OwnedSemaphorePermit,
}

/// Waits for a slot in `window` and `len` bytes of `budget`.
pub(crate) async fn reserve(
    window: &Arc<Semaphore>,
    budget: &MemoryBudget,
    len: u32,
) -> KResult<Reservation> {
    let closed = |_| KError::Internal("the transfer window closed".to_owned());
    let slot = Arc::clone(window).acquire_owned().await.map_err(closed)?;
    let bytes = Arc::clone(&budget.bytes)
        .acquire_many_owned(len)
        .await
        .map_err(closed)?;
    Ok(Reservation {
        _slot: slot,
        _bytes: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn reservations_wait_for_both_limits() {
        let window = Arc::new(Semaphore::new(2));
        let budget = MemoryBudget::new(100);
        let first = reserve(&window, &budget, 60).await.unwrap();
        let blocked =
            tokio::time::timeout(Duration::from_millis(50), reserve(&window, &budget, 60));
        assert!(
            blocked.await.is_err(),
            "the byte budget holds the second chunk"
        );
        drop(first);
        let second = reserve(&window, &budget, 60).await.unwrap();
        let third = reserve(&window, &budget, 10).await.unwrap();
        let blocked = tokio::time::timeout(Duration::from_millis(50), reserve(&window, &budget, 1));
        assert!(blocked.await.is_err(), "the window holds the third chunk");
        drop((second, third));
    }
}
