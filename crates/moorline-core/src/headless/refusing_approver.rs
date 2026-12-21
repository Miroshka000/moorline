use async_trait::async_trait;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome, ApprovalRequest, Approver};
use moorline_api::ids::ApprovalId;

/// Headless approvals: no one sees a question, so every call that needs one is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct RefusingApprover;

#[async_trait]
impl Approver for RefusingApprover {
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision {
        // The tool and client only: `detail` may carry a command with secrets in it. The client
        // names itself, so it is logged escaped.
        let (tool, client) = (req.tool, req.client);
        tracing::info!(%tool, ?client, "headless: refused a call that needs approval");
        ApprovalDecision::Deny
    }

    /// Nothing is ever pending.
    fn withdraw(&self, _id: ApprovalId, _outcome: ApprovalOutcome) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::agent::{ToolClass, ToolName};

    fn request() -> ApprovalRequest {
        ApprovalRequest {
            id: ApprovalId::new(),
            client: "claude-code".into(),
            tool: ToolName::Exec,
            hosts: Vec::new(),
            local_paths: Vec::new(),
            class: ToolClass::Exec,
            summary: "run make deploy".into(),
            detail: "make deploy".into(),
            reasons: Vec::new(),
            grantable: true,
            expires_at: chrono::Utc::now(),
        }
    }

    #[tokio::test]
    async fn every_request_is_denied() {
        assert_eq!(
            RefusingApprover.request(request()).await,
            ApprovalDecision::Deny
        );
        RefusingApprover.withdraw(ApprovalId::new(), ApprovalOutcome::TimedOut);
    }
}
