//! A connect timeout that does not count the time a human takes to answer a question.

use moorline_api::{KError, KResult};
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// How often the clock looks whether a question is open.
const TICK: Duration = Duration::from_millis(100);

/// Shared by everything one connect does. [`Self::human`] marks the time a question to the user
/// is open; [`Self::limit`] fails the connect once the remaining time passes `budget`.
#[derive(Clone, Default)]
pub(crate) struct ConnectClock {
    open_questions: Arc<AtomicUsize>,
}

struct Asking(Arc<AtomicUsize>);

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ConnectClock {
    /// Runs `question` (a dialog) without spending the connect budget.
    pub(crate) async fn human<F: Future>(&self, question: F) -> F::Output {
        self.open_questions.fetch_add(1, Ordering::SeqCst);
        let _asking = Asking(Arc::clone(&self.open_questions));
        question.await
    }

    fn asking(&self) -> bool {
        self.open_questions.load(Ordering::SeqCst) > 0
    }

    /// Runs `work`; fails with `Timeout` once it has spent `budget` outside of questions.
    pub(crate) async fn limit<T>(
        &self,
        budget: Duration,
        work: impl Future<Output = KResult<T>>,
    ) -> KResult<T> {
        let mut work = std::pin::pin!(work);
        let mut ticks = tokio::time::interval(TICK);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut spent = Duration::ZERO;
        loop {
            tokio::select! {
                out = &mut work => return out,
                _ = ticks.tick() => {
                    if !self.asking() {
                        spent += TICK;
                    }
                    if spent > budget {
                        return Err(KError::Timeout { secs: budget.as_secs().max(1) });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_budget_runs_out_outside_of_questions() {
        let clock = ConnectClock::default();
        let slow = clock.limit(Duration::from_secs(1), async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(())
        });
        assert!(matches!(slow.await, Err(KError::Timeout { secs: 1 })));
    }

    #[tokio::test(start_paused = true)]
    async fn time_spent_on_a_question_does_not_count() {
        let clock = ConnectClock::default();
        let asker = clock.clone();
        let answered = clock.limit(Duration::from_secs(1), async move {
            asker
                .human(tokio::time::sleep(Duration::from_secs(10)))
                .await;
            Ok(7)
        });
        assert_eq!(answered.await.unwrap(), 7);
    }
}
