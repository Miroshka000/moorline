use async_trait::async_trait;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome, ApprovalRequest, Approver};
use moorline_api::ids::ApprovalId;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::secret::Secret;

/// Headless approvals: nobody can see a question, so everything that needs one is refused.
pub struct RefusingApprover;

#[async_trait]
impl Approver for RefusingApprover {
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision {
        tracing::info!(tool = %req.tool, "headless: refused a call that needs approval");
        ApprovalDecision::Deny
    }

    fn withdraw(&self, _id: ApprovalId, _outcome: ApprovalOutcome) {}
}

/// Headless questions: unknown host keys are rejected, never trusted; prompts and forwarded-agent
/// signatures are refused.
pub struct RefusingInteraction;

#[async_trait]
impl Interaction for RefusingInteraction {
    async fn confirm_host_key(&self, _q: HostKeyQuestion) -> HostKeyDecision {
        HostKeyDecision::Reject
    }

    async fn prompt(&self, _q: PromptQuestion) -> Option<Vec<Secret>> {
        None
    }

    async fn confirm_agent_signature(&self, _q: AgentSignQuestion) -> AgentSignDecision {
        AgentSignDecision::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::test_requests::request;
    use moorline_api::ids::HostId;

    #[tokio::test]
    async fn nothing_is_ever_allowed_or_trusted() {
        assert_eq!(
            RefusingApprover.request(request("uptime", true)).await,
            ApprovalDecision::Deny
        );
        let key = HostKeyQuestion {
            host: HostId::new(),
            endpoint: "web-1:22".into(),
            key_type: "ssh-ed25519".into(),
            fingerprint: "SHA256:abc".into(),
            changed_from: None,
            initiator: Some("claude-code".into()),
        };
        assert_eq!(
            RefusingInteraction.confirm_host_key(key).await,
            HostKeyDecision::Reject
        );
        let sign = AgentSignQuestion {
            forwarding_host: HostId::new(),
            key_label: "deploy".into(),
            key_fingerprint: "SHA256:def".into(),
            destination: None,
            agent_can_exec: true,
        };
        assert_eq!(
            RefusingInteraction.confirm_agent_signature(sign).await,
            AgentSignDecision::Deny
        );
    }
}
