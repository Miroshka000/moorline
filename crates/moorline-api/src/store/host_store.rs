use crate::KResult;
use crate::agent::AgentSettings;
use crate::forward::ForwardSpec;
use crate::ids::{ForwardId, GroupId, HostId, SnippetId};
use crate::model::{Group, Host, Snippet};
use async_trait::async_trait;

/// A change to the agent settings, applied by [`HostStore::update_agent_settings`].
pub type AgentSettingsChange = Box<dyn FnOnce(&mut AgentSettings) + Send>;

#[async_trait]
pub trait HostStore: Send + Sync + 'static {
    async fn hosts(&self) -> KResult<Vec<Host>>;
    async fn host(&self, id: HostId) -> KResult<Host>;
    async fn upsert_host(&self, host: Host) -> KResult<()>;
    async fn delete_host(&self, id: HostId) -> KResult<()>;
    async fn groups(&self) -> KResult<Vec<Group>>;
    async fn upsert_group(&self, g: Group) -> KResult<()>;
    async fn delete_group(&self, id: GroupId) -> KResult<()>;
    async fn snippets(&self) -> KResult<Vec<Snippet>>;
    async fn upsert_snippet(&self, s: Snippet) -> KResult<()>;
    async fn delete_snippet(&self, id: SnippetId) -> KResult<()>;
    async fn forwards(&self) -> KResult<Vec<(ForwardId, ForwardSpec)>>;
    async fn upsert_forward(&self, id: ForwardId, spec: ForwardSpec) -> KResult<()>;
    async fn delete_forward(&self, id: ForwardId) -> KResult<()>;
    /// Agent permissions (default mode, rules, sensitive paths). Encrypted like every record,
    /// so only an unlocked vault — never an agent tool — can change them.
    async fn agent_settings(&self) -> KResult<AgentSettings>;
    async fn set_agent_settings(&self, settings: AgentSettings) -> KResult<()>;
    /// Applies `change` to the stored settings in one write transaction and returns the result:
    /// the app's settings page, an agent's "always" grant and a headless process never lose each
    /// other's change. Publishes `AgentSettingsChanged` like [`Self::set_agent_settings`].
    async fn update_agent_settings(&self, change: AgentSettingsChange) -> KResult<AgentSettings>;
}
