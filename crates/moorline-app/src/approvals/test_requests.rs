//! Approval requests for tests, shaped like the ones the agent service sends.

use chrono::{Duration, Utc};
use moorline_api::agent::{
    AgentMode, ApprovalHost, ApprovalRequest, AskReason, ToolClass, ToolName,
};
use moorline_api::ids::{ApprovalId, HostId};

/// An `exec` request for `command` on `web-2` that expires in 45 seconds.
pub fn request(command: &str, grantable: bool) -> ApprovalRequest {
    ApprovalRequest {
        id: ApprovalId::new(),
        client: "claude-code".to_owned(),
        tool: ToolName::Exec,
        hosts: vec![ApprovalHost {
            id: HostId::new(),
            label: "web-2".to_owned(),
            mode: AgentMode::Ask,
        }],
        local_paths: Vec::new(),
        class: if grantable {
            ToolClass::Exec
        } else {
            ToolClass::Dangerous
        },
        summary: "run a command on web-2".to_owned(),
        detail: command.to_owned(),
        reasons: if grantable {
            Vec::new()
        } else {
            vec![AskReason::Dangerous]
        },
        grantable,
        expires_at: Utc::now() + Duration::seconds(45),
    }
}
