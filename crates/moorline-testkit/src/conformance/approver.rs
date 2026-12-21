//! `approver`: the approval bar, or what stands in for it. Rules: the person's answer reaches the
//! waiting call as given; a request nobody answers keeps waiting until `withdraw`, then ends
//! `Deny` at once; requests are independent: answering one leaves another waiting; `withdraw` of
//! an unknown or answered id does nothing; a call dropped while waiting does not hold up later
//! ones. With nobody to ask (headless) every request is `Deny` at once.

use super::WAIT;
use moorline_api::agent::{
    ApprovalDecision, ApprovalOutcome, ApprovalRequest, Approver, ToolClass, ToolName,
};
use moorline_api::ids::ApprovalId;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

const SUITE: &str = "approver";
/// How long the suite lets a request sit to see that it is still waiting.
const SHOWN: Duration = Duration::from_millis(100);

/// The person in front of the approver: answers requests in the order they are shown.
pub trait ApprovalHuman: Send + Sync {
    /// The next request shown gets `decision`.
    fn answer_next(&self, decision: ApprovalDecision);
    /// The next request shown is left unanswered.
    fn ignore_next(&self);
}

/// Runs the `approver` suite; `human` is `None` for an approver nobody looks at.
pub async fn approver(approver: &dyn Approver, human: Option<&dyn ApprovalHuman>) {
    let Some(human) = human else {
        nobody_there(approver).await;
        return;
    };
    answers(approver, human).await;
    withdrawn(approver, human).await;
    independent(approver, human).await;
    dropped(approver, human).await;
    stray_withdraws(approver, human).await;
}

fn request(grantable: bool) -> ApprovalRequest {
    ApprovalRequest {
        id: ApprovalId::new(),
        client: "conformance".into(),
        tool: ToolName::Exec,
        hosts: Vec::new(),
        local_paths: Vec::new(),
        class: ToolClass::Exec,
        summary: "run uptime".into(),
        detail: "uptime".into(),
        reasons: Vec::new(),
        grantable,
        expires_at: chrono::Utc::now() + chrono::Duration::seconds(60),
    }
}

type Waiting<'a> = Pin<Box<dyn Future<Output = ApprovalDecision> + Send + 'a>>;

/// Polls `waiting` for [`SHOWN`]; panics if it ended.
async fn still_waiting(waiting: &mut Waiting<'_>, what: &str) {
    if let Ok(decision) = tokio::time::timeout(SHOWN, waiting).await {
        panic!("{SUITE}: {what}: ended with {decision:?} though nobody answered");
    }
}

async fn ends(waiting: Waiting<'_>, what: &str) -> ApprovalDecision {
    tokio::time::timeout(WAIT, waiting)
        .await
        .unwrap_or_else(|_| panic!("{SUITE}: {what}: still waiting after {WAIT:?}"))
}

async fn nobody_there(approver: &dyn Approver) {
    let decision = ends(approver.request(request(true)), "nobody there").await;
    assert_eq!(
        decision,
        ApprovalDecision::Deny,
        "{SUITE}: with nobody there a request is denied"
    );
    approver.withdraw(ApprovalId::new(), ApprovalOutcome::TimedOut);
}

async fn answers(approver: &dyn Approver, human: &dyn ApprovalHuman) {
    for decision in [
        ApprovalDecision::AllowOnce,
        ApprovalDecision::AllowFor { minutes: 10 },
        ApprovalDecision::AllowAlways,
        ApprovalDecision::Deny,
    ] {
        human.answer_next(decision);
        let got = ends(approver.request(request(true)), "an answer").await;
        assert_eq!(got, decision, "{SUITE}: the answer reaches the call");
    }
}

async fn withdrawn(approver: &dyn Approver, human: &dyn ApprovalHuman) {
    human.ignore_next();
    let req = request(true);
    let id = req.id;
    let mut waiting = approver.request(req);
    still_waiting(&mut waiting, "an unanswered request").await;
    approver.withdraw(id, ApprovalOutcome::TimedOut);
    let decision = ends(waiting, "a withdrawn request").await;
    assert_eq!(
        decision,
        ApprovalDecision::Deny,
        "{SUITE}: a withdrawn request ends Deny"
    );
}

async fn independent(approver: &dyn Approver, human: &dyn ApprovalHuman) {
    human.ignore_next();
    human.answer_next(ApprovalDecision::AllowOnce);
    let first = request(true);
    let first_id = first.id;
    let mut first = approver.request(first);
    still_waiting(&mut first, "the first of two requests").await;
    let second = ends(approver.request(request(true)), "the second of two").await;
    assert_eq!(
        second,
        ApprovalDecision::AllowOnce,
        "{SUITE}: a later request is answered while an earlier one waits"
    );
    still_waiting(&mut first, "the first after the second was answered").await;
    approver.withdraw(first_id, ApprovalOutcome::Cancelled);
    ends(first, "the first, withdrawn").await;
}

async fn dropped(approver: &dyn Approver, human: &dyn ApprovalHuman) {
    human.ignore_next();
    let req = request(true);
    let id = req.id;
    let mut waiting = approver.request(req);
    still_waiting(&mut waiting, "a request about to be dropped").await;
    drop(waiting);
    approver.withdraw(id, ApprovalOutcome::Cancelled);
    human.answer_next(ApprovalDecision::AllowOnce);
    let next = ends(approver.request(request(true)), "after a dropped call").await;
    assert_eq!(
        next,
        ApprovalDecision::AllowOnce,
        "{SUITE}: a dropped call does not hold up the next request"
    );
}

async fn stray_withdraws(approver: &dyn Approver, human: &dyn ApprovalHuman) {
    human.answer_next(ApprovalDecision::AllowOnce);
    let req = request(false);
    let answered = req.id;
    ends(approver.request(req), "a request to withdraw later").await;
    approver.withdraw(answered, ApprovalOutcome::TimedOut);
    approver.withdraw(ApprovalId::new(), ApprovalOutcome::TimedOut);
    human.answer_next(ApprovalDecision::Deny);
    let next = ends(approver.request(request(true)), "after stray withdraws").await;
    assert_eq!(
        next,
        ApprovalDecision::Deny,
        "{SUITE}: stray withdraws change nothing"
    );
}
