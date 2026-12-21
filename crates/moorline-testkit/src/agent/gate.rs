//! Every fake agent call passes here: `evaluate` decides, a human is asked when needed (with
//! the timeout, `withdraw` on timeout or cancel, grants), and the audit log gets one record.

use super::approval::ask;
use super::{CallPlan, FakeAgentDeps};
use crate::sync::locked;
use chrono::Utc;
use moorline_api::agent::{
    AgentSettings, CallContext, Decision, DenyReason, PermissionRule, PolicyCall, evaluate,
};
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::{KError, KResult};
use std::sync::Mutex;

/// Policy, approvals and audit of the fake agent.
pub(super) struct Gate {
    pub(super) deps: FakeAgentDeps,
    /// "For N minutes" grants: rules bound to a client, kept in memory only.
    pub(super) grants: Mutex<Vec<PermissionRule>>,
}

/// How an authorized call got through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pass {
    ByPolicy,
    ByUser,
}

impl Gate {
    /// Decides `plan`; a refusal is audited here and returned as the error.
    pub(super) async fn authorize(&self, cx: &CallContext, plan: &CallPlan) -> KResult<Pass> {
        let settings = self.settings_with_grants().await;
        let settings = self.audited(cx, plan, settings).await?;
        let call = PolicyCall {
            tool: plan.tool,
            client: cx.client.clone(),
            parts: plan.parts.clone(),
        };
        match evaluate(&settings, &call, Utc::now()) {
            Decision::Allow => Ok(Pass::ByPolicy),
            Decision::Deny(DenyReason::HostHidden) => {
                let error = KError::NotFound("host".into());
                self.refuse(
                    cx,
                    plan,
                    AuditOutcome::Error {
                        message: error.to_string(),
                    },
                    error,
                )
                .await
            }
            Decision::Deny(reason) => {
                let error = KError::PolicyDenied(deny_text(&reason));
                self.refuse(cx, plan, AuditOutcome::DeniedByPolicy, error)
                    .await
            }
            Decision::Ask { grants, reasons } => {
                ask(self, cx, plan, &settings, grants, reasons).await?;
                Ok(Pass::ByUser)
            }
        }
    }

    /// Audits how a call that ran ended and hands its result back.
    pub(super) async fn finish<T>(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        pass: Pass,
        result: KResult<T>,
    ) -> KResult<T> {
        let outcome = match (&result, pass) {
            (Err(error), _) => AuditOutcome::Error {
                message: error.to_string(),
            },
            (Ok(_), Pass::ByUser) => AuditOutcome::ApprovedByUser,
            (Ok(_), Pass::ByPolicy) => AuditOutcome::Ok,
        };
        self.audit(cx, plan, outcome).await?;
        result
    }

    /// Hands `result` back; an error is audited first, so calls that fail before the policy
    /// decides (a store, a session) still leave a record.
    pub(super) async fn audited<T>(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        result: KResult<T>,
    ) -> KResult<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) => {
                let message = error.to_string();
                self.refuse(cx, plan, AuditOutcome::Error { message }, error)
                    .await
            }
        }
    }

    /// Audits a call refused before or by the policy and returns `error`.
    pub(super) async fn refuse<T>(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        outcome: AuditOutcome,
        error: KError,
    ) -> KResult<T> {
        self.audit(cx, plan, outcome).await?;
        Err(error)
    }

    pub(super) async fn audit(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        outcome: AuditOutcome,
    ) -> KResult<()> {
        self.deps
            .audit
            .append(audit_record(cx, plan, outcome))
            .await
            .map(drop)
    }

    async fn settings_with_grants(&self) -> KResult<AgentSettings> {
        let mut settings = self.deps.hosts.agent_settings().await?;
        let now = Utc::now();
        let mut grants = locked(&self.grants);
        grants.retain(|rule| rule.expires_at.is_none_or(|end| now < end));
        settings.rules.extend(grants.iter().cloned());
        Ok(settings)
    }
}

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
        args_summary: plan.args_summary.clone(),
        outcome,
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
