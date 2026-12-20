use crate::services::{EventHub, HubEvent, Services};
use gpui::{Context, Entity, EventEmitter, Subscription, Task};
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, SnippetId};
use moorline_api::model::{Group, Host, Snippet};

/// The directory has new contents.
#[derive(Debug, Clone)]
pub struct DirectoryChanged;

/// Hosts, groups and snippets from the vault, shared by the sidebar, tabs, palette and status
/// bar. Reloads when the vault opens or the hosts change; empties when the vault locks.
pub struct HostDirectory {
    hosts: Vec<Host>,
    groups: Vec<Group>,
    snippets: Vec<Snippet>,
    _loading: Option<Task<()>>,
    _events: Subscription,
}

impl EventEmitter<DirectoryChanged> for HostDirectory {}

struct Contents {
    hosts: Vec<Host>,
    groups: Vec<Group>,
    snippets: Vec<Snippet>,
}

impl HostDirectory {
    /// The directory, loading from the vault now and after every change.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let hub = Services::global(cx).events.clone();
        let events =
            cx.subscribe(
                &hub,
                |this, _: Entity<EventHub>, event: &HubEvent, cx| match event {
                    HubEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
                    | HubEvent::Resync => this.reload(cx),
                    HubEvent::Core(CoreEvent::VaultLocked) => this.clear(cx),
                    HubEvent::Core(_) => {}
                },
            );
        let mut directory = Self {
            hosts: Vec::new(),
            groups: Vec::new(),
            snippets: Vec::new(),
            _loading: None,
            _events: events,
        };
        directory.reload(cx);
        directory
    }

    /// Every saved host.
    pub fn hosts(&self) -> &[Host] {
        &self.hosts
    }

    /// Every host group.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Every snippet.
    pub fn snippets(&self) -> &[Snippet] {
        &self.snippets
    }

    /// The host with `id`.
    pub fn host(&self, id: HostId) -> Option<&Host> {
        self.hosts.iter().find(|host| host.id == id)
    }

    /// The snippet with `id`.
    pub fn snippet(&self, id: SnippetId) -> Option<&Snippet> {
        self.snippets.iter().find(|snippet| snippet.id == id)
    }

    /// Reads hosts, groups and snippets from the vault again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let core = Services::core(cx);
        let load = Services::call(cx, async move {
            Ok(Contents {
                hosts: core.hosts.hosts().await?,
                groups: core.hosts.groups().await?,
                snippets: core.hosts.snippets().await?,
            })
        });
        self._loading = Some(cx.spawn(async move |this, cx| {
            let loaded = load.await;
            let _gone = this.update(cx, |this, cx| this.apply(loaded, cx));
        }));
    }

    fn apply(&mut self, loaded: KResult<Contents>, cx: &mut Context<Self>) {
        match loaded {
            Ok(contents) => {
                self.hosts = contents.hosts;
                self.groups = contents.groups;
                self.snippets = contents.snippets;
            }
            // Locked or not created yet: nothing to show until the vault opens.
            Err(error) => {
                tracing::debug!(%error, "host directory not loaded");
                self.hosts.clear();
                self.groups.clear();
                self.snippets.clear();
            }
        }
        cx.emit(DirectoryChanged);
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.hosts.clear();
        self.groups.clear();
        self.snippets.clear();
        cx.emit(DirectoryChanged);
        cx.notify();
    }
}
