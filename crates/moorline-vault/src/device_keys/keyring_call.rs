use crate::error::{VResult, VaultError};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

const RUNNING: u8 = 0;
const DONE: u8 = 1;
const ABANDONED: u8 = 2;

/// Device key store calls of one vault: each on its own thread, given up after `timeout`.
///
/// A plain thread, not `spawn_blocking`: a keyring that never answers would otherwise hold a
/// blocking-pool thread that the runtime waits for on shutdown, so the app could not quit. While
/// an abandoned call still hangs, new calls fail at once instead of stacking more stuck threads
/// (the unlock screen asks the keyring again each time it opens).
pub(crate) struct KeyringCalls {
    timeout: Duration,
    /// Calls given up on that have not returned yet.
    abandoned: Arc<AtomicUsize>,
}

impl KeyringCalls {
    pub(crate) fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            abandoned: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// `work` on a keyring thread; a `Keyring` error when it does not answer in time or an
    /// earlier call still hangs. A late answer is dropped.
    pub(crate) async fn run<T, F>(&self, work: F) -> VResult<T>
    where
        F: FnOnce() -> VResult<T> + Send + 'static,
        T: Send + 'static,
    {
        if self.abandoned.load(Ordering::Acquire) > 0 {
            return Err(VaultError::Keyring(
                "OS keyring: an earlier request has not answered yet".into(),
            ));
        }
        let state = Arc::new(AtomicU8::new(RUNNING));
        let (answer, answered) = oneshot::channel();
        let (thread_state, abandoned) = (Arc::clone(&state), Arc::clone(&self.abandoned));
        std::thread::Builder::new()
            .name("moorline-keyring".into())
            .spawn(move || {
                // The receiver is gone only after the timeout: nobody waits for this answer.
                let _late_answer_is_dropped = answer.send(work());
                if thread_state.swap(DONE, Ordering::AcqRel) == ABANDONED {
                    abandoned.fetch_sub(1, Ordering::AcqRel);
                }
            })
            .map_err(|error| VaultError::Internal(format!("keyring thread: {error}")))?;
        match tokio::time::timeout(self.timeout, answered).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(VaultError::Internal(
                "the keyring thread ended without an answer".into(),
            )),
            Err(_) => {
                let given_up =
                    state.compare_exchange(RUNNING, ABANDONED, Ordering::AcqRel, Ordering::Acquire);
                if given_up.is_ok() {
                    self.abandoned.fetch_add(1, Ordering::AcqRel);
                }
                Err(VaultError::Keyring(format!(
                    "OS keyring: no answer in {} ms",
                    self.timeout.as_millis()
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    const QUICK: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn an_answer_in_time_comes_through() {
        let calls = KeyringCalls::new(Duration::from_secs(5));
        assert_eq!(calls.run(|| Ok(7)).await.unwrap(), 7);
    }

    #[tokio::test]
    async fn a_panicking_call_is_an_internal_error() {
        let calls = KeyringCalls::new(Duration::from_secs(5));
        let panicked: VResult<()> = calls.run(|| panic!("keyring backend panicked")).await;
        assert!(
            matches!(panicked, Err(VaultError::Internal(_))),
            "{panicked:?}"
        );
    }

    #[tokio::test]
    async fn a_hanging_call_fails_the_next_ones_at_once_until_it_returns() {
        let calls = KeyringCalls::new(QUICK);
        let (release, released) = mpsc::channel::<()>();
        let (finished, has_finished) = mpsc::channel::<()>();
        let late = calls
            .run(move || {
                let _ = released.recv();
                let _ = finished.send(());
                Ok(())
            })
            .await;
        assert!(matches!(late, Err(VaultError::Keyring(_))), "{late:?}");

        let started = std::time::Instant::now();
        let refused = calls.run(|| Ok(1)).await;
        assert!(
            matches!(refused, Err(VaultError::Keyring(_))),
            "{refused:?}"
        );
        assert!(started.elapsed() < QUICK, "refused without waiting");

        release.send(()).unwrap();
        has_finished.recv().unwrap();
        // The thread clears its mark right after it answers.
        let mut answer = calls.run(|| Ok(2)).await;
        for _ in 0..100 {
            if answer.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            answer = calls.run(|| Ok(2)).await;
        }
        assert_eq!(answer.unwrap(), 2);
    }
}
