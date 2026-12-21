//! Asking a human: the request goes to the `Approver`, waits at most `approval_timeout_secs`,
//! and is withdrawn on timeout or when the call is cancelled (its future dropped).

use super::CallPlan;
use super::gate::{Gate, audit_record};
use crate::sync::{locked, publish};
use chrono::Utc;
use moorline_api::agent::{
    AgentSettings, ApprovalDecision, ApprovalHost, ApprovalOutcome, ApprovalRequest, Approver,
    AskReason, CallContext, Grant,
};
use moorline_api::event::CoreEvent;
use moorline_api::ids::ApprovalId;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::AuditLog;
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Withdraws a request whose call was dropped while waiting, and audits the cancel.
struct Pending {
    id: ApprovalId,
    approver: Arc<dyn Approver>,
    audit: Arc<dyn AuditLog>,
    events: broadcast::Sender<CoreEvent>,
    /// `Some` until the wait ends one way or another.
    cancelled_record: Option<NewAuditEntry>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let Some(record) = self.cancelled_record.take() else {
            return;
        };
        self.approver.withdraw(self.id, ApprovalOutcome::Cancelled);
        resolved(&self.events, self.id, ApprovalOutcome::Cancelled);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            let audit = Arc::clone(&self.audit);
            // A failed append cannot be reported to a caller that is gone.
            runtime.spawn(async move { audit.append(record).await.map(drop) });
        }
    }
}

fn resolved(events: &broadcast::Sender<CoreEvent>, id: ApprovalId, outcome: ApprovalOutcome) {
    publish(events, CoreEvent::ApprovalResolved { id, outcome });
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
    publish(
        &gate.deps.events,
        CoreEvent::ApprovalRequested(request.clone()),
    );
    let mut pending = Pending {
        id,
        approver: Arc::clone(&gate.deps.approver),
        audit: Arc::clone(&gate.deps.audit),
        events: gate.deps.events.clone(),
        cancelled_record: Some(audit_record(cx, plan, AuditOutcome::Cancelled)),
    };
    let answer = tokio::time::timeout(
        Duration::from_secs(secs),
        gate.deps.approver.request(request),
    )
    .await;
    pending.cancelled_record = None;
    settle(gate, cx, plan, id, secs, answer.ok(), grants).await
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
    let events = &gate.deps.events;
    match answer {
        None => {
            gate.deps.approver.withdraw(id, ApprovalOutcome::TimedOut);
            resolved(events, id, ApprovalOutcome::TimedOut);
            let error = KError::ApprovalTimeout { secs };
            gate.refuse(cx, plan, AuditOutcome::ApprovalTimedOut, error)
                .await
        }
        Some(ApprovalDecision::Deny) => {
            resolved(events, id, ApprovalOutcome::Denied);
            gate.refuse(cx, plan, AuditOutcome::DeniedByUser, KError::UserDenied)
                .await
        }
        Some(decision) => {
            resolved(events, id, ApprovalOutcome::Approved);
            let kept = keep_grants(gate, cx, grants, decision).await;
            gate.audited(cx, plan, kept).await
        }
    }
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
        expires_at: Utc::now() + chrono::Duration::seconds(i64::try_from(secs).unwrap_or(i64::MAX)),
    }
}

/// "For N minutes" keeps client-bound rules in memory; "always" saves rules for every client.
async fn keep_grants(
    gate: &Gate,
    cx: &CallContext,
    grants: Vec<Grant>,
    decision: ApprovalDecision,
) -> KResult<()> {
    match decision {
        ApprovalDecision::AllowFor { minutes } => {
            let until = Utc::now() + chrono::Duration::minutes(i64::from(minutes));
            let rules = grants
                .into_iter()
                .map(|g| g.into_rule(Some(cx.client.clone()), Some(until)));
            locked(&gate.grants).extend(rules);
            Ok(())
        }
        ApprovalDecision::AllowAlways if !grants.is_empty() => {
            let mut stored = gate.deps.hosts.agent_settings().await?;
            stored
                .rules
                .extend(grants.into_iter().map(|g| g.into_rule(None, None)));
            gate.deps.hosts.set_agent_settings(stored).await
        }
        ApprovalDecision::AllowAlways | ApprovalDecision::AllowOnce | ApprovalDecision::Deny => {
            Ok(())
        }
    }
}
