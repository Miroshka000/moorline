//! Asking a human. The app implements [`Approver`] with its approval bar; headless mode
//! answers [`ApprovalDecision::Deny`] to everything.

use super::ToolName;
use super::policy::{AgentMode, AskReason, ToolClass};
use crate::ids::{ApprovalId, HostId};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A host as shown in an approval request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalHost {
    pub id: HostId,
    pub label: String,
    pub mode: AgentMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalRequest {
    pub id: ApprovalId,
    pub client: String,
    pub tool: ToolName,
    /// Every host the call touches (both ends of a transfer).
    pub hosts: Vec<ApprovalHost>,
    /// Files on this machine the call reads or writes.
    pub local_paths: Vec<String>,
    /// The strictest class among the call's parts.
    pub class: ToolClass,
    /// One-line human summary, e.g. "restart nginx.service on prod-1".
    pub summary: String,
    /// Exact command / path / payload preview shown in the bar. The bar shows it whole (scrolling,
    /// never cut short) with control, bidi and zero-width characters escaped (`\n`, `\u{202e}`),
    /// so what the user approves is what runs.
    pub detail: String,
    /// Why it asks beyond the mode, from [`super::Decision::Ask`]: shown as a list.
    pub reasons: Vec<AskReason>,
    /// Offer "for 10 minutes" and "always" (see [`super::Decision::Ask`]).
    pub grantable: bool,
    /// Withdrawn at this moment if nobody answered (`AgentSettings::approval_timeout_secs`).
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ApprovalDecision {
    Deny,
    AllowOnce,
    /// Allow this exact call (same client, tool, host and subject) for N minutes (UI offers 10/60).
    AllowFor {
        minutes: u32,
    },
    /// Save an allow rule for this exact call, for every client.
    AllowAlways,
}

/// How a request ended. Shown in the UI and written to the audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOutcome {
    Approved,
    Denied,
    /// Nobody answered within `approval_timeout_secs`.
    TimedOut,
    /// The MCP client gave up on the call (IPC `Cancel`).
    Cancelled,
}

#[async_trait]
pub trait Approver: Send + Sync + 'static {
    /// Show the request and wait for a human. The caller bounds the wait with
    /// `AgentSettings::approval_timeout_secs` and then calls [`Approver::withdraw`].
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision;
    /// Remove a pending request from the UI: it timed out or its call was cancelled.
    fn withdraw(&self, id: ApprovalId, outcome: ApprovalOutcome);
}
