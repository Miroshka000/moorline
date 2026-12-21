//! The known hosts panel: its state, loading and forgetting a key.

use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{App, Context, FocusHandle, Focusable, Task, Window};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::HostId;
use moorline_api::model::{Host, KnownHost};
use rust_i18n::t;
use std::collections::HashMap;

/// Every trusted host key (`KnownHosts::list`): address, saved host, key type and fingerprint.
/// Forgetting a place asks first; the next connection to it asks about its key again.
pub struct KnownHostsPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    pub(super) entries: Vec<KnownHost>,
    /// Labels of saved hosts, for the "host" column.
    pub(super) labels: HashMap<HostId, String>,
    pub(super) loaded: bool,
    pub(super) cursor: Option<usize>,
    /// The row waiting for "forget this key?".
    pub(super) confirm_forget: Option<usize>,
    pub(super) notice: Option<Notice>,
    /// Bumped on every reload, so a slow answer never overwrites a newer one.
    generation: u64,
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
                BusEvent::Core(_) => {}
            },
        );
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            entries: Vec::new(),
            labels: HashMap::new(),
            loaded: false,
            cursor: None,
            confirm_forget: None,
            notice: None,
            generation: 0,
            _bus: bus,
        };
        panel.reload(cx);
        panel
    }

    /// The keys shown, in `KnownHosts::list` order.
    pub fn entries(&self) -> &[KnownHost] {
        &self.entries
    }

    /// Reads the known keys and the host labels again.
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
                self.labels = hosts.into_iter().map(|h| (h.id, h.label)).collect();
                self.entries = entries;
                self.cursor = self.cursor.filter(|at| *at < self.entries.len());
                self.confirm_forget = self.confirm_forget.filter(|at| *at < self.entries.len());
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
        self.labels.clear();
        self.cursor = None;
        self.confirm_forget = None;
        cx.notify();
    }

    /// The saved host of `entry`, or `None` for a quick connection or an imported key.
    pub(super) fn host_label(&self, entry: &KnownHost) -> Option<&str> {
        entry
            .host
            .and_then(|id| self.labels.get(&id))
            .map(String::as_str)
    }

    /// Asks "forget this key?" under the row at `index`.
    pub(super) fn ask_forget(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.entries.len() {
            self.cursor = Some(index);
            self.confirm_forget = Some(index);
            cx.notify();
        }
    }

    /// Forgets every key of the row's place (`KnownHosts::remove`), then reloads.
    pub(super) fn forget(&mut self, index: usize, cx: &mut Context<Self>) {
        self.confirm_forget = None;
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        let known = self.core.known_hosts.clone();
        let (host, endpoint) = (entry.host, entry.endpoint.clone());
        let work = async move { known.remove(host, &endpoint).await };
        self.runtime.run(cx, work, move |this, result, cx| {
            this.notice = Some(match result {
                Ok(()) => Notice::info(
                    t!("known_hosts.forgotten", endpoint = entry.endpoint).into_owned(),
                ),
                Err(error) => Notice::error(&error),
            });
            this.reload(cx);
        });
        cx.notify();
    }
}
