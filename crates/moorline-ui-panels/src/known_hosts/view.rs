//! The known hosts panel: its state, loading and forgetting a key.

use super::search::search_box;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{App, Context, Entity, FocusHandle, Focusable, Subscription, Task, Window};
use gpui_component::input::InputState;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::HostId;
use moorline_api::model::{Host, KnownHost};
use rust_i18n::t;
use std::collections::HashMap;

/// Where a key is trusted: the saved host (if any) and the address, as `KnownHosts::remove`
/// takes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub host: Option<HostId>,
    pub endpoint: String,
}

impl Place {
    /// The place of `entry`.
    pub fn of(entry: &KnownHost) -> Self {
        Self {
            host: entry.host,
            endpoint: entry.endpoint.clone(),
        }
    }
}

/// Every trusted host key (`KnownHosts::list`): address, saved host, key type and fingerprint.
/// Forgetting a place asks first; the next connection to it asks about its key again.
pub struct KnownHostsPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) entries: Vec<KnownHost>,
    /// The saved hosts, for the "host" column.
    hosts: HashMap<HostId, Host>,
    pub(super) search: Entity<InputState>,
    pub(super) loaded: bool,
    pub(super) cursor: Option<usize>,
    /// The place waiting for "forget its keys?": a reload may move rows, the place stays.
    pub(super) confirm_forget: Option<Place>,
    pub(super) notice: Option<Notice>,
    /// Bumped on every reload, so a slow answer never overwrites a newer one.
    generation: u64,
    _searching: Subscription,
    _bus: Task<()>,
}

impl Focusable for KnownHostsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list_focus.clone()
    }
}

impl KnownHostsPanel {
    /// Every known key, reloaded when the vault opens, hosts change or a session connects (a
    /// key the user just trusted shows up).
    pub fn new(core: Core, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, _, cx| match event {
                BusEvent::Core(CoreEvent::VaultLocked) => this.clear(cx),
                BusEvent::Core(
                    CoreEvent::HostsChanged
                    | CoreEvent::VaultUnlocked
                    | CoreEvent::SessionState {
                        state: SessionState::Connected,
                        ..
                    },
                )
                | BusEvent::Resync => this.reload(cx),
                // The lines of the hosts.
                BusEvent::Core(CoreEvent::SessionState { .. }) => cx.notify(),
                BusEvent::Core(_) => {}
            },
        );
        let (search, searching) = search_box(window, cx);
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            entries: Vec::new(),
            hosts: HashMap::new(),
            search,
            loaded: false,
            cursor: None,
            confirm_forget: None,
            notice: None,
            generation: 0,
            _searching: searching,
            _bus: bus,
        };
        panel.reload(cx);
        panel
    }

    /// The keys shown, in `KnownHosts::list` order.
    pub fn entries(&self) -> &[KnownHost] {
        &self.entries
    }

    /// Reads the known keys and the saved hosts again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let (known, hosts) = (self.core.known_hosts.clone(), self.core.hosts.clone());
        let work = async move {
            let entries = known.list().await?;
            let hosts = hosts.hosts().await?;
            Ok((entries, hosts))
        };
        self.runtime.run(cx, work, move |this, result, cx| {
            if generation == this.generation {
                this.show(result, cx);
            }
        });
    }

    fn show(&mut self, result: KResult<(Vec<KnownHost>, Vec<Host>)>, cx: &mut Context<Self>) {
        self.loaded = true;
        match result {
            Ok((entries, hosts)) => {
                self.hosts = hosts.into_iter().map(|host| (host.id, host)).collect();
                self.entries = entries;
                self.cursor = self.cursor.filter(|at| *at < self.entries.len());
                let listed = |place: &Place| self.entries.iter().any(|e| Place::of(e) == *place);
                self.confirm_forget = self.confirm_forget.take().filter(listed);
            }
            Err(error) => {
                self.entries.clear();
                self.cursor = None;
                self.confirm_forget = None;
                self.notice = Some(Notice::error(&error));
            }
        }
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.hosts.clear();
        self.cursor = None;
        self.confirm_forget = None;
        cx.notify();
    }

    /// The saved host of `entry`, or `None` for a quick connection or an imported key.
    pub(super) fn saved_host(&self, entry: &KnownHost) -> Option<&Host> {
        entry.host.and_then(|id| self.hosts.get(&id))
    }

    pub(super) fn host_label(&self, entry: &KnownHost) -> Option<&str> {
        self.saved_host(entry).map(|host| host.label.as_str())
    }

    /// Asks "forget its keys?" about the place of the row at `index`.
    pub(super) fn ask_forget(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get(index) {
            self.cursor = Some(index);
            self.confirm_forget = Some(Place::of(entry));
            cx.notify();
        }
    }

    /// Forgets every key of `place` (`KnownHosts::remove`), then reloads.
    pub(super) fn forget(&mut self, place: Place, cx: &mut Context<Self>) {
        self.confirm_forget = None;
        let known = self.core.known_hosts.clone();
        let (host, endpoint) = (place.host, place.endpoint.clone());
        let work = async move { known.remove(host, &endpoint).await };
        self.runtime.run(cx, work, move |this, result, cx| {
            this.notice = Some(match result {
                Ok(()) => Notice::info(
                    t!("known_hosts.forgotten", endpoint = place.endpoint).into_owned(),
                ),
                Err(error) => Notice::error(&error),
            });
            this.reload(cx);
        });
        cx.notify();
    }
}
