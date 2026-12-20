//! What the audit log keeps of a call, and the texts of refusals.

use super::CallPlan;
use crate::output::redacted;
use chrono::Utc;
use moorline_api::KError;
use moorline_api::agent::{CallContext, DenyReason};
use moorline_api::model::{AuditOutcome, NewAuditEntry};

/// The record of one call; error messages are redacted like everything else in the log.
pub fn audit_record(cx: &CallContext, plan: &CallPlan, outcome: AuditOutcome) -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: cx.client.clone(),
        tool: plan.tool.as_str().to_owned(),
        hosts: plan.hosts.iter().map(|host| host.id).collect(),
        args_summary: plan.args.clone(),
        outcome,
    }
}

pub fn error_outcome(error: &KError) -> AuditOutcome {
    match error {
        KError::Cancelled => AuditOutcome::Cancelled,
        error => AuditOutcome::Error {
            message: redacted(&error.to_string()),
        },
    }
}

pub fn deny_text(reason: &DenyReason) -> String {
    match reason {
        DenyReason::HostHidden => "host not found".to_owned(),
        DenyReason::Rule(rule) => format!("deny rule {rule}"),
        DenyReason::ReadOnly => "the host is read-only for agents".to_owned(),
        DenyReason::MoorlineFiles => "Moorline's own files are off limits".to_owned(),
    }
}
