use moorline_api::{KError, KResult};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::task::JoinHandle;

/// Backend work running on the tokio runtime, awaited from a gpui task. A panic in the work
/// comes back as `KError::Internal` instead of tearing the window down.
pub struct CoreCall<T> {
    task: JoinHandle<KResult<T>>,
}

impl<T> CoreCall<T> {
    pub(super) fn new(task: JoinHandle<KResult<T>>) -> Self {
        Self { task }
    }
}

impl<T> Future for CoreCall<T> {
    type Output = KResult<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.task).poll(cx).map(|joined| {
            joined.unwrap_or_else(|e| Err(KError::Internal(format!("backend task failed: {e}"))))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn results_and_panics_come_back_as_results() {
        let ok = CoreCall::new(tokio::spawn(async { Ok::<_, KError>(7) }));
        assert_eq!(ok.await.ok(), Some(7));
        let panicked: CoreCall<()> = CoreCall::new(tokio::spawn(async { panic!("backend bug") }));
        assert!(matches!(panicked.await, Err(KError::Internal(_))));
    }
}
