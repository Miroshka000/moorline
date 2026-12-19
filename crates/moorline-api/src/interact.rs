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
}

#[async_trait]
pub trait Interaction: Send + Sync + 'static {
    async fn confirm_host_key(&self, q: HostKeyQuestion) -> HostKeyDecision;
    /// keyboard-interactive / password / key passphrase. `None` = user cancelled.
    async fn prompt(&self, q: PromptQuestion) -> Option<Vec<crate::secret::Secret>>;
}
