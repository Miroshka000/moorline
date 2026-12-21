use async_trait::async_trait;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::secret::Secret;

/// Headless questions: an unknown or changed host key is rejected, never trusted; passwords,
/// passphrases and forwarded-agent signatures are refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct RefusingInteraction;

#[async_trait]
impl Interaction for RefusingInteraction {
    async fn confirm_host_key(&self, q: HostKeyQuestion) -> HostKeyDecision {
        let (host, endpoint) = (q.host, q.endpoint);
        tracing::info!(%host, ?endpoint, "headless: rejected a host key nobody can check");
        HostKeyDecision::Reject
    }

    async fn prompt(&self, q: PromptQuestion) -> Option<Vec<Secret>> {
        let host = q.host;
        tracing::info!(%host, "headless: cancelled a password prompt");
        None
    }

    async fn confirm_agent_signature(&self, q: AgentSignQuestion) -> AgentSignDecision {
        let host = q.forwarding_host;
        tracing::info!(%host, "headless: refused a forwarded-agent signature");
        AgentSignDecision::Deny
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;

    #[tokio::test]
    async fn nothing_is_trusted_answered_or_signed() {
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
        let prompt = PromptQuestion {
            host: HostId::new(),
            name: String::new(),
            instructions: String::new(),
            prompts: vec![("Password: ".into(), false)],
            initiator: None,
        };
        assert!(RefusingInteraction.prompt(prompt).await.is_none());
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
