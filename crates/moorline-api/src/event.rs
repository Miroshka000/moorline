//! Core event bus. `moorline-core` owns a `tokio::sync::broadcast::Sender<CoreEvent>`;
//! UI, agent and tests subscribe. Events are notifications only: anything that needs
//! an answer goes through [`crate::interact::Interaction`] instead.

use crate::ids::*;
use crate::model::AuditEntry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    SessionState {
        session: SessionId,
        host: HostId,
        state: SessionState,
    },
    ShellClosed {
        shell: ShellId,
        exit_status: Option<u32>,
    },
    Transfer(crate::sftp::TransferProgress),
    ForwardState {
        forward: ForwardId,
        state: crate::forward::ForwardState,
    },
    JobFinished {
        job: JobId,
    },
    ApprovalRequested(crate::agent::ApprovalRequest),
    ApprovalResolved {
        id: ApprovalId,
        approved: bool,
    },
    AuditAppended(AuditEntry),
    VaultLocked,
    VaultUnlocked,
    HostsChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SessionState {
    Connecting { via_jump: Option<HostId> },
    Authenticating,
    Connected,
    Reconnecting { attempt: u32 },
    Disconnected { reason: Option<String> },
}
