//! Asking a human: the request goes to the `Approver` and waits at most
//! `approval_timeout_secs`; then it is withdrawn (`TimedOut`) and the call fails with
//! `ApprovalTimeout`. When the call is cancelled while waiting (its future dropped), the request
//! is withdrawn with `Cancelled`.

use super::cancel::CancelRecord;
use super::record::audit_record;
use super::{CallPlan, Gate};
use crate::sync::publish;
use chrono::Utc;
use moorline_api::agent::{
    AgentSettings, ApprovalDecision, ApprovalHost, ApprovalOutcome, ApprovalRequest, Approver,
    AskReason, CallContext, Grant,
};
use moorline_api::event::CoreEvent;
use moorline_api::ids::ApprovalId;
use moorline_api::model::AuditOutcome;
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Longest "allow for N minutes" kept: a day.
const MAX_GRANT_MINUTES: u32 = 24 * 60;

/// Withdraws the request of a call dropped while it waits, and audits the cancel.
struct Pending {
    id: ApprovalId,
    approver: Arc<dyn Approver>,
    events: broadcast::Sender<CoreEvent>,
    record: CancelRecord,
    waiting: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.waiting {
            self.approver.withdraw(self.id, ApprovalOutcome::Cancelled);
            resolved(&self.events, self.id, ApprovalOutcome::Cancelled);
        }
    }
}

pub(super) async fn ask(
    gate: &Gate,
    cx: &CallContext,
    plan: &CallPlan,
    settings: &AgentSettings,
    grants: Vec<Grant>,
    reasons: Vec<AskReason>,
) -> KResult<()> {
    let secs = u64::from(settings.approval_timeout_secs);
    let request = request(cx, plan, secs, !grants.is_empty(), reasons);
    let id = request.id;
    publish(&gate.events, CoreEvent::ApprovalRequested(request.clone()));
    let mut pending = Pending {
        id,
        approver: Arc::clone(&gate.approver),
        events: gate.events.clone(),
        record: CancelRecord::new(
            Arc::clone(&gate.audit),
            audit_record(cx, plan, AuditOutcome::Cancelled),
        ),
        waiting: true,
    };
    let answer = tokio::time::timeout(Duration::from_secs(secs), gate.approver.request(request))
        .await
        .ok();
    pending.waiting = false;
    pending.record.disarm();
    settle(gate, cx, plan, id, secs, answer, grants).await
}

/// Acts on the human's answer (`None`: nobody answered in time).
async fn settle(
    gate: &Gate,
    cx: &CallContext,
    plan: &CallPlan,
    id: ApprovalId,
    secs: u64,
    answer: Option<ApprovalDecision>,
    grants: Vec<Grant>,
) -> KResult<()> {
    match answer {
        None => {
            gate.approver.withdraw(id, ApprovalOutcome::TimedOut);
            resolved(&gate.events, id, ApprovalOutcome::TimedOut);
            let error = KError::ApprovalTimeout { secs };
            gate.refuse(cx, plan, AuditOutcome::ApprovalTimedOut, error)
                .await
        }
        Some(ApprovalDecision::Deny) => {
            resolved(&gate.events, id, ApprovalOutcome::Denied);
            gate.refuse(cx, plan, AuditOutcome::DeniedByUser, KError::UserDenied)
                .await
        }
        Some(decision) => {
            keep_grants(gate, cx, grants, decision).await;
            resolved(&gate.events, id, ApprovalOutcome::Approved);
            Ok(())
        }
    }
}

fn resolved(events: &broadcast::Sender<CoreEvent>, id: ApprovalId, outcome: ApprovalOutcome) {
    publish(events, CoreEvent::ApprovalResolved { id, outcome });
}

fn request(
    cx: &CallContext,
    plan: &CallPlan,
    secs: u64,
    grantable: bool,
    reasons: Vec<AskReason>,
) -> ApprovalRequest {
    let hosts = plan
        .hosts
        .iter()
        .map(|host| ApprovalHost {
            id: host.id,
            label: host.label.clone(),
            mode: host.agent_mode,
        })
        .collect();
    let wait = chrono::Duration::seconds(i64::try_from(secs).unwrap_or(i64::MAX));
    ApprovalRequest {
        id: ApprovalId::new(),
        client: cx.client.clone(),
        tool: plan.tool,
        hosts,
        local_paths: plan.local_paths.clone(),
        class: plan.class,
        summary: plan.summary.clone(),
        detail: plan.detail.clone(),
        reasons,
        grantable,
        expires_at: Utc::now()
            .checked_add_signed(wait)
            .unwrap_or(chrono::DateTime::<Utc>::MAX_UTC),
    }
}

/// "For N minutes" keeps client-bound rules in memory; "always" saves rules for every client.
/// A grant that cannot be saved is logged: the user approved this call, so it still runs.
async fn keep_grants(
    gate: &Gate,
    cx: &CallContext,
    grants: Vec<Grant>,
    decision: ApprovalDecision,
) {
    if grants.is_empty() {
        return;
    }
    match decision {
        ApprovalDecision::AllowFor { minutes } => {
            let minutes = minutes.clamp(1, MAX_GRANT_MINUTES);
            let until = Utc::now() + chrono::Duration::minutes(i64::from(minutes));
            gate.add_grants(
                grants
                    .into_iter()
                    .map(|g| g.into_rule(Some(cx.client.clone()), Some(until))),
            );
        }
        ApprovalDecision::AllowAlways => {
            // One transaction: a rule the user saves in the app meanwhile is not overwritten.
            let rules: Vec<_> = grants
                .into_iter()
                .map(|g| g.into_rule(None, None))
                .collect();
            let saved = gate
                .hosts
                .update_agent_settings(Box::new(move |stored| stored.rules.extend(rules)))
                .await;
            if let Err(error) = saved {
                tracing::warn!(%error, "an \"always\" grant was not saved");
            }
        }
        ApprovalDecision::AllowOnce | ApprovalDecision::Deny => {}
    }
}
