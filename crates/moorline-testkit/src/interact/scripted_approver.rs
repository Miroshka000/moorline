use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome, ApprovalRequest, Approver};
use moorline_api::ids::ApprovalId;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::{Notify, oneshot};
use tokio::time::{Instant, timeout_at};

/// How [`ScriptedApprover`] answers one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalStep {
    /// Answer at once.
    Answer(ApprovalDecision),
    /// Answer after a while, unless the request is withdrawn first.
    After(Duration, ApprovalDecision),
    /// Never answer: the caller times out or is cancelled, then calls `withdraw`.
    Hang,
}

/// [`Approver`] that answers from a script (then a default) and records every request and every
/// `withdraw`, so tests can see a timed-out or cancelled approval leave the queue.
pub struct ScriptedApprover {
    default: ApprovalStep,
    script: Mutex<VecDeque<ApprovalStep>>,
    requests: Mutex<Vec<ApprovalRequest>>,
    withdrawn: Mutex<Vec<(ApprovalId, ApprovalOutcome)>>,
    /// Wakes a `Hang` or `After` request when it is withdrawn.
    pending: Mutex<HashMap<ApprovalId, oneshot::Sender<()>>>,
    changed: Notify,
}

impl ScriptedApprover {
    pub fn new(default: ApprovalStep) -> Self {
        Self {
            default,
            script: Mutex::new(VecDeque::new()),
            requests: Mutex::new(Vec::new()),
            withdrawn: Mutex::new(Vec::new()),
            pending: Mutex::new(HashMap::new()),
            changed: Notify::new(),
        }
    }

    pub fn allowing() -> Self {
        Self::new(ApprovalStep::Answer(ApprovalDecision::AllowOnce))
    }

    pub fn denying() -> Self {
        Self::new(ApprovalStep::Answer(ApprovalDecision::Deny))
    }

    pub fn hanging() -> Self {
        Self::new(ApprovalStep::Hang)
    }

    /// The next request is answered with `step` (steps queue up, then the default applies).
    pub fn push(&self, step: ApprovalStep) {
        locked(&self.script).push_back(step);
    }

    /// Every request so far, oldest first.
    pub fn requests(&self) -> Vec<ApprovalRequest> {
        locked(&self.requests).clone()
    }

    /// Every `withdraw` so far, oldest first.
    pub fn withdrawn(&self) -> Vec<(ApprovalId, ApprovalOutcome)> {
        locked(&self.withdrawn).clone()
    }

    /// Waits until at least `count` requests came in; `None` after `timeout`.
    pub async fn wait_for_requests(
        &self,
        count: usize,
        timeout: Duration,
    ) -> Option<Vec<ApprovalRequest>> {
        self.wait(timeout, || {
            let requests = locked(&self.requests);
            (requests.len() >= count).then(|| requests.clone())
        })
        .await
    }

    /// Waits until request `id` is withdrawn and returns why; `None` after `timeout`.
    pub async fn wait_withdrawn(
        &self,
        id: ApprovalId,
        timeout: Duration,
    ) -> Option<ApprovalOutcome> {
        self.wait(timeout, || {
            locked(&self.withdrawn)
                .iter()
                .find(|(withdrawn, _)| *withdrawn == id)
                .map(|(_, outcome)| *outcome)
        })
        .await
    }

    async fn wait<T>(&self, timeout: Duration, check: impl Fn() -> Option<T>) -> Option<T> {
        let deadline = Instant::now() + timeout;
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(found) = check() {
                return Some(found);
            }
            if timeout_at(deadline, notified).await.is_err() {
                return check();
            }
        }
    }
}

#[async_trait]
impl Approver for ScriptedApprover {
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision {
        let id = req.id;
        let step = locked(&self.script).pop_front().unwrap_or(self.default);
        let (tx, withdrawn) = oneshot::channel();
        locked(&self.pending).insert(id, tx);
        locked(&self.requests).push(req);
        self.changed.notify_waiters();
        let decision = match step {
            ApprovalStep::Answer(decision) => decision,
            ApprovalStep::After(delay, decision) => tokio::select! {
                () = tokio::time::sleep(delay) => decision,
                _ = withdrawn => ApprovalDecision::Deny,
            },
            ApprovalStep::Hang => {
                // Answering after a withdraw changes nothing: the caller has given up.
                let _gone = withdrawn.await;
                ApprovalDecision::Deny
            }
        };
        locked(&self.pending).remove(&id);
        decision
    }

    fn withdraw(&self, id: ApprovalId, outcome: ApprovalOutcome) {
        locked(&self.withdrawn).push((id, outcome));
        if let Some(waiting) = locked(&self.pending).remove(&id) {
            let _already_answered = waiting.send(());
        }
        self.changed.notify_waiters();
    }
}

/// The script stands in for the person, so the fake passes the `approver` conformance suite.
impl crate::conformance::ApprovalHuman for ScriptedApprover {
    fn answer_next(&self, decision: ApprovalDecision) {
        self.push(ApprovalStep::Answer(decision));
    }

    fn ignore_next(&self) {
        self.push(ApprovalStep::Hang);
    }
}
