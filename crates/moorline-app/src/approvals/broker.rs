use async_trait::async_trait;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome, ApprovalRequest, Approver};
use moorline_api::ids::ApprovalId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{mpsc, oneshot};

/// What the approval feed shows next.
#[derive(Debug, Clone)]
pub enum FeedUpdate {
    Added(ApprovalRequest),
    /// The request left the feed: answered here, timed out or cancelled by the client.
    Removed {
        id: ApprovalId,
        outcome: ApprovalOutcome,
    },
}

struct Pending {
    reply: oneshot::Sender<ApprovalDecision>,
    grantable: bool,
}

/// The app's [`Approver`]: agent requests wait here until the user answers in the feed or the
/// agent service withdraws them. The feed learns about both through [`FeedUpdate`]s.
pub struct ApprovalBroker {
    pending: Mutex<HashMap<ApprovalId, Pending>>,
    updates: mpsc::UnboundedSender<FeedUpdate>,
}

impl ApprovalBroker {
    /// The broker and the stream the feed reads.
    pub fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<FeedUpdate>) {
        let (updates, feed) = mpsc::unbounded_channel();
        let broker = Self {
            pending: Mutex::new(HashMap::new()),
            updates,
        };
        (Arc::new(broker), feed)
    }

    /// The user's answer. "For N minutes" and "always" turn into a plain allow for a request
    /// that offered no grant. `false` when the request is gone (withdrawn or answered).
    pub fn answer(&self, id: ApprovalId, decision: ApprovalDecision) -> bool {
        let Some(pending) = self.lock().remove(&id) else {
            return false;
        };
        let decision = match decision {
            ApprovalDecision::AllowFor { .. } | ApprovalDecision::AllowAlways
                if !pending.grantable =>
            {
                ApprovalDecision::AllowOnce
            }
            other => other,
        };
        let outcome = match decision {
            ApprovalDecision::Deny => ApprovalOutcome::Denied,
            _ => ApprovalOutcome::Approved,
        };
        // The caller may have given up a moment ago; then the answer changes nothing.
        let delivered = pending.reply.send(decision).is_ok();
        self.publish(FeedUpdate::Removed { id, outcome });
        delivered
    }

    /// Requests waiting for an answer.
    pub fn pending_count(&self) -> usize {
        self.lock().len()
    }

    fn publish(&self, update: FeedUpdate) {
        // Without a feed (the window is closing) there is nobody to show it to: requests
        // already waiting are answered "deny" when the broker drops their reply senders.
        let _closed = self.updates.send(update);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<ApprovalId, Pending>> {
        // The map stays consistent even if a holder panicked: every operation is one insert
        // or one remove.
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Approver for ApprovalBroker {
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision {
        let (reply, answer) = oneshot::channel();
        let pending = Pending {
            reply,
            grantable: req.grantable,
        };
        self.lock().insert(req.id, pending);
        self.publish(FeedUpdate::Added(req));
        // A dropped sender means the request was withdrawn or the app is closing.
        answer.await.unwrap_or(ApprovalDecision::Deny)
    }

    fn withdraw(&self, id: ApprovalId, outcome: ApprovalOutcome) {
        if self.lock().remove(&id).is_some() {
            self.publish(FeedUpdate::Removed { id, outcome });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::test_requests::request;
    use std::time::Duration;

    async fn added(feed: &mut mpsc::UnboundedReceiver<FeedUpdate>) -> ApprovalRequest {
        match tokio::time::timeout(Duration::from_secs(5), feed.recv()).await {
            Ok(Some(FeedUpdate::Added(req))) => req,
            other => panic!("expected a new request, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn the_users_answer_reaches_the_waiting_call() {
        let (broker, mut feed) = ApprovalBroker::new();
        let waiting = tokio::spawn({
            let broker = Arc::clone(&broker);
            async move { broker.request(request("uptime", true)).await }
        });
        let shown = added(&mut feed).await;
        assert!(broker.answer(shown.id, ApprovalDecision::AllowFor { minutes: 10 }));
        assert_eq!(
            waiting.await.ok(),
            Some(ApprovalDecision::AllowFor { minutes: 10 })
        );
        assert!(matches!(
            feed.recv().await,
            Some(FeedUpdate::Removed {
                outcome: ApprovalOutcome::Approved,
                ..
            })
        ));
        assert_eq!(broker.pending_count(), 0);
    }

    #[tokio::test]
    async fn grants_are_not_given_for_a_request_that_offered_none() {
        let (broker, mut feed) = ApprovalBroker::new();
        let waiting = tokio::spawn({
            let broker = Arc::clone(&broker);
            async move { broker.request(request("rm -rf /srv/www", false)).await }
        });
        let shown = added(&mut feed).await;
        broker.answer(shown.id, ApprovalDecision::AllowAlways);
        assert_eq!(waiting.await.ok(), Some(ApprovalDecision::AllowOnce));
    }

    #[tokio::test]
    async fn a_withdrawn_request_leaves_the_feed_and_ignores_late_answers() {
        let (broker, mut feed) = ApprovalBroker::new();
        let waiting = tokio::spawn({
            let broker = Arc::clone(&broker);
            async move { broker.request(request("uptime", true)).await }
        });
        let shown = added(&mut feed).await;
        broker.withdraw(shown.id, ApprovalOutcome::TimedOut);
        assert_eq!(waiting.await.ok(), Some(ApprovalDecision::Deny));
        assert!(matches!(
            feed.recv().await,
            Some(FeedUpdate::Removed {
                outcome: ApprovalOutcome::TimedOut,
                ..
            })
        ));
        assert!(!broker.answer(shown.id, ApprovalDecision::AllowOnce));
        broker.withdraw(shown.id, ApprovalOutcome::Cancelled);
        assert!(feed.try_recv().is_err(), "a second withdraw shows nothing");
    }

    #[tokio::test]
    async fn deny_is_reported_as_denied() {
        let (broker, mut feed) = ApprovalBroker::new();
        let waiting = tokio::spawn({
            let broker = Arc::clone(&broker);
            async move { broker.request(request("uptime", true)).await }
        });
        let shown = added(&mut feed).await;
        broker.answer(shown.id, ApprovalDecision::Deny);
        assert_eq!(waiting.await.ok(), Some(ApprovalDecision::Deny));
        assert!(matches!(
            feed.recv().await,
            Some(FeedUpdate::Removed {
                outcome: ApprovalOutcome::Denied,
                ..
            })
        ));
    }
}
