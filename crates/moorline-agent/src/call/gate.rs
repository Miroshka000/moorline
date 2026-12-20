use super::CallPlan;
use super::ask::ask;
use super::cancel::CancelRecord;
use crate::output::redacted;
use crate::sync::lock;
use chrono::Utc;
use moorline_api::agent::{
    AgentSettings, Approver, CallContext, Decision, DenyReason, PermissionRule, PolicyCall,
    evaluate,
};
use moorline_api::event::CoreEvent;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::{AuditLog, HostStore};
use moorline_api::{KError, KResult};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

/// How an authorized call got through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    ByPolicy,
    ByUser,
}

/// An authorized call on its way. Hand it to [`Gate::finish`]; dropped before that (the call was
/// cancelled while it ran), it audits the cancel.
pub struct Ticket {
    pass: Pass,
    cancel: CancelRecord,
}

/// Every call passes here: `evaluate` decides, a human answers when it asks, and the audit log
/// gets one record per call, refusals included.
pub struct Gate {
    pub(crate) hosts: Arc<dyn HostStore>,
    pub(crate) audit: Arc<dyn AuditLog>,
    pub(crate) approver: Arc<dyn Approver>,
    pub(crate) events: broadcast::Sender<CoreEvent>,
    /// "For N minutes" grants: client-bound rules kept in memory only.
    grants: Mutex<Vec<PermissionRule>>,
}

impl Gate {
    pub fn new(
        hosts: Arc<dyn HostStore>,
        audit: Arc<dyn AuditLog>,
        approver: Arc<dyn Approver>,
        events: broadcast::Sender<CoreEvent>,
    ) -> Self {
        Self {
            hosts,
            audit,
            approver,
            events,
            grants: Mutex::new(Vec::new()),
        }
    }

    /// Decides `plan`. A refusal, a denial or a timeout is audited here and returned as the error.
    pub async fn authorize(&self, cx: &CallContext, plan: &CallPlan) -> KResult<Ticket> {
        let settings = self.settings_with_grants().await?;
        let pass = match self.decide(&settings, cx, plan) {
            Decision::Allow => Pass::ByPolicy,
            Decision::Deny(reason) => return self.deny(cx, plan, &reason).await,
            Decision::Ask { grants, reasons } => {
                ask(self, cx, plan, &settings, grants, reasons).await?;
                Pass::ByUser
            }
        };
        let record = audit_record(cx, plan, AuditOutcome::Cancelled);
        Ok(Ticket {
            pass,
            cancel: CancelRecord::new(Arc::clone(&self.audit), record),
        })
    }

    /// A ticket for a call that needs no decision (a lookup of the caller's own job).
    pub fn pass(&self, cx: &CallContext, plan: &CallPlan) -> Ticket {
        let record = audit_record(cx, plan, AuditOutcome::Cancelled);
        Ticket {
            pass: Pass::ByPolicy,
            cancel: CancelRecord::new(Arc::clone(&self.audit), record),
        }
    }

    /// Refuses at once what the policy denies whatever else is learned about the call (a
    /// read-only host, a deny rule): no connection is opened for it.
    pub async fn precheck(&self, cx: &CallContext, plan: &CallPlan) -> KResult<()> {
        let settings = self.settings_with_grants().await?;
        match self.decide(&settings, cx, plan) {
            Decision::Deny(reason) => self.deny(cx, plan, &reason).await,
            Decision::Allow | Decision::Ask { .. } => Ok(()),
        }
    }

    /// Audits how a call that ran ended and hands its result back.
    pub async fn finish<T>(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        mut ticket: Ticket,
        result: KResult<T>,
    ) -> KResult<T> {
        ticket.cancel.disarm();
        let outcome = match (&result, ticket.pass) {
            (Err(error), _) => error_outcome(error),
            (Ok(_), Pass::ByUser) => AuditOutcome::ApprovedByUser,
            (Ok(_), Pass::ByPolicy) => AuditOutcome::Ok,
        };
        self.record(cx, plan, outcome).await;
        result
    }

    /// Audits a call refused before it ran and returns `error`.
    pub async fn refuse<T>(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        outcome: AuditOutcome,
        error: KError,
    ) -> KResult<T> {
        self.record(cx, plan, outcome).await;
        Err(error)
    }

    /// Audits a call that failed before the policy saw it (bad input, unknown host).
    pub async fn fail<T>(&self, cx: &CallContext, plan: &CallPlan, error: KError) -> KResult<T> {
        let outcome = error_outcome(&error);
        self.refuse(cx, plan, outcome, error).await
    }

    /// Appends the audit record. A failure is logged: the call's own result matters more to the
    /// caller, and the vault being locked shows in every other call too.
    pub async fn record(&self, cx: &CallContext, plan: &CallPlan, outcome: AuditOutcome) {
        if let Err(error) = self.audit.append(audit_record(cx, plan, outcome)).await {
            tracing::warn!(tool = %plan.tool, %error, "agent call not audited");
        }
    }

    /// Keeps "for N minutes" grants.
    pub(super) fn add_grants(&self, rules: impl IntoIterator<Item = PermissionRule>) {
        lock(&self.grants).extend(rules);
    }

    fn decide(&self, settings: &AgentSettings, cx: &CallContext, plan: &CallPlan) -> Decision {
        let call = PolicyCall {
            tool: plan.tool,
            client: cx.client.clone(),
            parts: plan.parts.clone(),
        };
        evaluate(settings, &call, Utc::now())
    }

    async fn deny<T>(&self, cx: &CallContext, plan: &CallPlan, reason: &DenyReason) -> KResult<T> {
        match reason {
            // Exactly like a host that does not exist.
            DenyReason::HostHidden => self.fail(cx, plan, KError::NotFound("host".into())).await,
            reason => {
                let error = KError::PolicyDenied(deny_text(reason));
                self.refuse(cx, plan, AuditOutcome::DeniedByPolicy, error)
                    .await
            }
        }
    }

    async fn settings_with_grants(&self) -> KResult<AgentSettings> {
        let mut settings = self.hosts.agent_settings().await?;
        let now = Utc::now();
        let mut grants = lock(&self.grants);
        grants.retain(|rule| rule.expires_at.is_none_or(|end| now < end));
        settings.rules.extend(grants.iter().cloned());
        Ok(settings)
    }
}

/// The record of one call; error messages are redacted like everything else in the log.
pub(super) fn audit_record(
    cx: &CallContext,
    plan: &CallPlan,
    outcome: AuditOutcome,
) -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: cx.client.clone(),
        tool: plan.tool.as_str().to_owned(),
        hosts: plan.hosts.iter().map(|host| host.id).collect(),
        args_summary: plan.args.clone(),
        outcome,
    }
}

fn error_outcome(error: &KError) -> AuditOutcome {
    match error {
        KError::Cancelled => AuditOutcome::Cancelled,
        error => AuditOutcome::Error {
            message: redacted(&error.to_string()),
        },
    }
}

fn deny_text(reason: &DenyReason) -> String {
    match reason {
        DenyReason::HostHidden => "host not found".to_owned(),
        DenyReason::Rule(rule) => format!("deny rule {rule}"),
        DenyReason::ReadOnly => "the host is read-only for agents".to_owned(),
        DenyReason::MoorlineFiles => "Moorline's own files are off limits".to_owned(),
    }
}
