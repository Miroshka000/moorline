use crate::VaultGate;
use crate::fixtures::Fixtures;
use crate::sync::{locked, publish};
use async_trait::async_trait;
use moorline_api::agent::AgentSettings;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, GroupId, HostId, SnippetId};
use moorline_api::model::{Group, Host, Snippet};
use moorline_api::store::{AgentSettingsChange, HostStore};
use moorline_api::{KError, KResult};
use std::collections::BTreeMap;
use std::sync::Mutex;
use tokio::sync::broadcast;

#[derive(Default)]
struct Data {
    hosts: BTreeMap<HostId, Host>,
    groups: BTreeMap<GroupId, Group>,
    snippets: BTreeMap<SnippetId, Snippet>,
    forwards: BTreeMap<ForwardId, ForwardSpec>,
    agent_settings: AgentSettings,
}

/// In-memory [`HostStore`]. Lists come sorted as the `host_store` conformance suite requires;
/// host and group changes publish `HostsChanged`, agent settings `AgentSettingsChanged`.
pub struct FakeHostStore {
    gate: VaultGate,
    events: broadcast::Sender<CoreEvent>,
    data: Mutex<Data>,
}

impl FakeHostStore {
    pub fn new(gate: VaultGate, events: broadcast::Sender<CoreEvent>, fixtures: &Fixtures) -> Self {
        let data = Data {
            hosts: fixtures.hosts.iter().map(|h| (h.id, h.clone())).collect(),
            groups: fixtures.groups.iter().map(|g| (g.id, g.clone())).collect(),
            snippets: fixtures
                .snippets
                .iter()
                .map(|s| (s.id, s.clone()))
                .collect(),
            forwards: fixtures.forwards.iter().cloned().collect(),
            agent_settings: fixtures.agent_settings.clone(),
        };
        Self {
            gate,
            events,
            data: Mutex::new(data),
        }
    }

    /// Runs `f` on the data once the vault is unlocked.
    fn with<T>(&self, f: impl FnOnce(&mut Data) -> KResult<T>) -> KResult<T> {
        self.gate.check()?;
        f(&mut locked(&self.data))
    }

    /// Runs a change and then publishes `event`.
    fn change(
        &self,
        event: Option<CoreEvent>,
        f: impl FnOnce(&mut Data) -> KResult<()>,
    ) -> KResult<()> {
        self.with(f)?;
        if let Some(event) = event {
            publish(&self.events, event);
        }
        Ok(())
    }
}

fn missing(what: &str, id: impl std::fmt::Display) -> KError {
    KError::NotFound(format!("{what} {id}"))
}

/// Removes `id` or answers `NotFound`.
fn remove<K: Ord + Copy + std::fmt::Display, V>(
    map: &mut BTreeMap<K, V>,
    id: K,
    what: &str,
) -> KResult<()> {
    map.remove(&id).map(drop).ok_or_else(|| missing(what, id))
}

#[async_trait]
impl HostStore for FakeHostStore {
    async fn hosts(&self) -> KResult<Vec<Host>> {
        self.with(|d| {
            let mut hosts: Vec<Host> = d.hosts.values().cloned().collect();
            hosts.sort_by_key(|h| (h.label.to_lowercase(), h.id));
            Ok(hosts)
        })
    }

    async fn host(&self, id: HostId) -> KResult<Host> {
        self.with(|d| d.hosts.get(&id).cloned().ok_or_else(|| missing("host", id)))
    }

    async fn upsert_host(&self, host: Host) -> KResult<()> {
        self.change(Some(CoreEvent::HostsChanged), |d| {
            d.hosts.insert(host.id, host);
            Ok(())
        })
    }

    async fn delete_host(&self, id: HostId) -> KResult<()> {
        self.change(Some(CoreEvent::HostsChanged), |d| {
            remove(&mut d.hosts, id, "host")
        })
    }

    async fn groups(&self) -> KResult<Vec<Group>> {
        self.with(|d| {
            let mut groups: Vec<Group> = d.groups.values().cloned().collect();
            groups.sort_by_key(|g| (g.sort_index, g.name.to_lowercase(), g.id));
            Ok(groups)
        })
    }

    async fn upsert_group(&self, group: Group) -> KResult<()> {
        self.change(Some(CoreEvent::HostsChanged), |d| {
            d.groups.insert(group.id, group);
            Ok(())
        })
    }

    async fn delete_group(&self, id: GroupId) -> KResult<()> {
        self.change(Some(CoreEvent::HostsChanged), |d| {
            remove(&mut d.groups, id, "group")
        })
    }

    async fn snippets(&self) -> KResult<Vec<Snippet>> {
        self.with(|d| {
            let mut snippets: Vec<Snippet> = d.snippets.values().cloned().collect();
            snippets.sort_by_key(|s| (s.name.to_lowercase(), s.id));
            Ok(snippets)
        })
    }

    async fn upsert_snippet(&self, snippet: Snippet) -> KResult<()> {
        self.change(None, |d| {
            d.snippets.insert(snippet.id, snippet);
            Ok(())
        })
    }

    async fn delete_snippet(&self, id: SnippetId) -> KResult<()> {
        self.change(None, |d| remove(&mut d.snippets, id, "snippet"))
    }

    async fn forwards(&self) -> KResult<Vec<(ForwardId, ForwardSpec)>> {
        self.with(|d| Ok(d.forwards.iter().map(|(id, s)| (*id, s.clone())).collect()))
    }

    async fn upsert_forward(&self, id: ForwardId, spec: ForwardSpec) -> KResult<()> {
        self.change(None, |d| {
            d.forwards.insert(id, spec);
            Ok(())
        })
    }

    async fn delete_forward(&self, id: ForwardId) -> KResult<()> {
        self.change(None, |d| remove(&mut d.forwards, id, "forward"))
    }

    async fn agent_settings(&self) -> KResult<AgentSettings> {
        self.with(|d| Ok(d.agent_settings.clone()))
    }

    async fn set_agent_settings(&self, settings: AgentSettings) -> KResult<()> {
        self.change(Some(CoreEvent::AgentSettingsChanged), |d| {
            d.agent_settings = settings;
            Ok(())
        })
    }

    async fn update_agent_settings(&self, change: AgentSettingsChange) -> KResult<AgentSettings> {
        let updated = self.with(|d| {
            change(&mut d.agent_settings);
            Ok(d.agent_settings.clone())
        })?;
        publish(&self.events, CoreEvent::AgentSettingsChanged);
        Ok(updated)
    }
}
