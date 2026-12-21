use super::{agent_settings, cascade};
use crate::db::{Table, records};
use crate::vault::SqliteVault;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::agent::AgentSettings;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, GroupId, HostId, SnippetId};
use moorline_api::model::{Group, Host, Snippet};
use moorline_api::store::{AgentSettingsChange, HostStore};

/// Lists come sorted as the conformance suite requires: hosts and snippets by name without case,
/// groups by `sort_index` and name, then id. Host and group changes publish `HostsChanged`,
/// agent settings `AgentSettingsChanged`.
#[async_trait]
impl HostStore for SqliteVault {
    async fn hosts(&self) -> KResult<Vec<Host>> {
        let mut hosts: Vec<Host> = self.all(Table::Hosts).await?;
        hosts.sort_by_key(|h| (h.label.to_lowercase(), h.id));
        Ok(hosts)
    }

    async fn host(&self, id: HostId) -> KResult<Host> {
        Ok(self.one(Table::Hosts, "host", id).await?)
    }

    async fn upsert_host(&self, host: Host) -> KResult<()> {
        self.store(Table::Hosts, host.id, host).await?;
        self.publish(CoreEvent::HostsChanged);
        Ok(())
    }

    async fn delete_host(&self, id: HostId) -> KResult<()> {
        self.with_records(move |conn, cipher| cascade::delete_host(conn, cipher, id))
            .await?;
        self.publish(CoreEvent::HostsChanged);
        Ok(())
    }

    async fn groups(&self) -> KResult<Vec<Group>> {
        let mut groups: Vec<Group> = self.all(Table::Groups).await?;
        groups.sort_by_key(|g| (g.sort_index, g.name.to_lowercase(), g.id));
        Ok(groups)
    }

    async fn upsert_group(&self, group: Group) -> KResult<()> {
        self.store(Table::Groups, group.id, group).await?;
        self.publish(CoreEvent::HostsChanged);
        Ok(())
    }

    async fn delete_group(&self, id: GroupId) -> KResult<()> {
        self.with_records(move |conn, cipher| cascade::delete_group(conn, cipher, id))
            .await?;
        self.publish(CoreEvent::HostsChanged);
        Ok(())
    }

    async fn snippets(&self) -> KResult<Vec<Snippet>> {
        let mut snippets: Vec<Snippet> = self.all(Table::Snippets).await?;
        snippets.sort_by_key(|s| (s.name.to_lowercase(), s.id));
        Ok(snippets)
    }

    async fn upsert_snippet(&self, snippet: Snippet) -> KResult<()> {
        Ok(self.store(Table::Snippets, snippet.id, snippet).await?)
    }

    async fn delete_snippet(&self, id: SnippetId) -> KResult<()> {
        Ok(self.remove(Table::Snippets, "snippet", id).await?)
    }

    async fn forwards(&self) -> KResult<Vec<(ForwardId, ForwardSpec)>> {
        let rows = self
            .with_records(|conn, cipher| {
                records::list::<ForwardSpec>(conn, cipher, Table::Forwards)
            })
            .await?;
        // The row id is bound into each record's AAD, so it is as trustworthy as the record.
        Ok(rows
            .into_iter()
            .filter_map(|(row, spec)| match uuid::Uuid::parse_str(&row) {
                Ok(id) => Some((ForwardId(id), spec)),
                Err(_) => {
                    tracing::warn!(%row, "skipping a saved forward whose id is not a UUID");
                    None
                }
            })
            .collect())
    }

    async fn upsert_forward(&self, id: ForwardId, spec: ForwardSpec) -> KResult<()> {
        Ok(self.store(Table::Forwards, id, spec).await?)
    }

    async fn delete_forward(&self, id: ForwardId) -> KResult<()> {
        Ok(self.remove(Table::Forwards, "forward", id).await?)
    }

    /// The defaults until the user saves settings (a new vault saves them). A missing, deleted
    /// or damaged record is an error, never the defaults: the user's deny rules must not vanish
    /// quietly.
    async fn agent_settings(&self) -> KResult<AgentSettings> {
        Ok(self
            .with_records(|conn, cipher| agent_settings::load(conn, cipher))
            .await?)
    }

    async fn set_agent_settings(&self, settings: AgentSettings) -> KResult<()> {
        self.with_records(move |conn, cipher| agent_settings::save(conn, cipher, &settings))
            .await?;
        self.publish(CoreEvent::AgentSettingsChanged);
        Ok(())
    }

    async fn update_agent_settings(&self, change: AgentSettingsChange) -> KResult<AgentSettings> {
        let settings = self
            .with_records(move |conn, cipher| agent_settings::update(conn, cipher, change))
            .await?;
        self.publish(CoreEvent::AgentSettingsChanged);
        Ok(settings)
    }
}
