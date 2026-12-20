//! Questions the core must ask a human. The app implements this with dialogs;
//! the headless MCP fallback implements it by refusing (never auto-trusting).

use crate::ids::HostId;
use async_trait::async_trait;

#[derive(Debug, Clone)]
pub struct HostKeyQuestion {
    pub host: HostId,
    pub endpoint: String,
    pub key_type: String,
    pub fingerprint: String,
    /// `Some(old_fingerprint)` when the key CHANGED — UI must show a loud warning.
    pub changed_from: Option<String>,
    /// MCP client whose tool call opened this connection; `None` = the user.
    pub initiator: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyDecision {
    TrustAndSave,
    TrustOnce,
    Reject,
}

#[derive(Debug, Clone)]
pub struct PromptQuestion {
    pub host: HostId,
    pub name: String,
    pub instructions: String,
    /// (prompt text, echo?)
    pub prompts: Vec<(String, bool)>,
    /// MCP client whose tool call caused this prompt; `None` = the user.
    pub initiator: Option<String>,
}

/// A program on `forwarding_host` asked the forwarded agent to sign with one of the user's keys.
#[derive(Debug, Clone)]
pub struct AgentSignQuestion {
    /// The host whose session carries the forwarded agent channel.
    pub forwarding_host: HostId,
    pub key_label: String,
    /// `SHA256:...`
    pub key_fingerprint: String,
    /// Host key fingerprint of the destination, when the client sent `session-bind@openssh.com`.
    pub destination: Option<String>,
    /// AI agents may run commands on `forwarding_host` (its mode is above `ReadOnly`).
    pub agent_can_exec: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSignDecision {
    Allow,
    /// Allow this key from this host for N minutes.
    AllowFor {
        minutes: u32,
    },
    Deny,
}

#[async_trait]
pub trait Interaction: Send + Sync + 'static {
    async fn confirm_host_key(&self, q: HostKeyQuestion) -> HostKeyDecision;
    /// keyboard-interactive / password / key passphrase. `None` = user cancelled.
    async fn prompt(&self, q: PromptQuestion) -> Option<Vec<crate::secret::Secret>>;
    /// A signature through the forwarded agent. Asked by `moorline-ssh`, which serves the
    /// forwarded agent channel itself, wherever agents can run commands on the host (and
    /// everywhere if `AgentSettings::confirm_all_agent_signatures`).
    async fn confirm_agent_signature(&self, q: AgentSignQuestion) -> AgentSignDecision;
}
