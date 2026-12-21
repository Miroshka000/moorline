//! The forwards panel: saved and running forwards, start, stop, add, delete.

use super::form_view::FormInputs;
use super::rows::{ForwardRow, merge};
use super::start::start_forward;
use super::traffic::Traffic;
use crate::common::{BusEvent, CoreRuntime, Notice, listen};
use gpui::{Context, FocusHandle, Task, Window};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::Host;
use std::time::{Duration, Instant};

/// How often the counters of running forwards are read again (they send no events).
const COUNTER_REFRESH: Duration = Duration::from_secs(2);

/// Hosts and saved forwards, read together.
type Loaded = (Vec<Host>, Vec<(ForwardId, ForwardSpec)>);

/// Port forwards of one host (or of all hosts): saved ones from the vault and running ones
/// from the forward manager, agent forwards included (marked, with their expiry).
pub struct ForwardsPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    pub(super) list_focus: FocusHandle,
    /// `None` shows every host's forwards.
    pub(super) host: Option<HostId>,
    pub(super) hosts: Vec<Host>,
    pub(super) saved: Vec<(ForwardId, ForwardSpec)>,
    pub(super) rows: Vec<ForwardRow>,
    pub(super) traffic: Traffic,
    pub(super) cursor: Option<usize>,
    pub(super) form: Option<FormInputs>,
    pub(super) notice: Option<Notice>,
    pub(super) confirm_delete: Option<ForwardId>,
    _bus: Task<()>,
    _ticker: Task<()>,
}

impl ForwardsPanel {
    /// The forwards of `host`, or of every host for `None`.
    pub fn new(
        core: Core,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let bus = listen(
            &core,
            window,
            cx,
            |this: &mut Self, event, _, cx| match event {
                BusEvent::Core(CoreEvent::ForwardState { .. }) => this.refresh_live(cx),
                BusEvent::Core(CoreEvent::HostsChanged | CoreEvent::VaultUnlocked)
                | BusEvent::Resync => this.reload(cx),
                BusEvent::Core(_) => {}
            },
        );
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            host,
            hosts: Vec::new(),
            saved: Vec::new(),
            rows: Vec::new(),
            traffic: Traffic::default(),
            cursor: None,
            form: None,
            notice: None,
            confirm_delete: None,
            _bus: bus,
            _ticker: counter_ticker(cx),
        };
        panel.reload(cx);
        panel
    }

    /// Reads hosts and saved forwards again.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        let store = self.core.hosts.clone();
        self.runtime.run(
            cx,
            async move { Ok((store.hosts().await?, store.forwards().await?)) },
            |this, result: KResult<Loaded>, cx| {
                match result {
                    Ok((hosts, saved)) => {
                        this.hosts = hosts;
                        this.saved = saved;
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                this.refresh_live(cx);
            },
        );
    }

    /// Joins the saved forwards with what runs now (`list()` is a cheap read).
    pub(super) fn refresh_live(&mut self, cx: &mut Context<Self>) {
        let live = self.core.forwards.list();
        self.traffic.note(&live, Instant::now());
        let mut rows = merge(self.saved.clone(), live);
        if let Some(host) = self.host {
            rows.retain(|row| row.host() == host);
        }
        self.rows = rows;
        self.cursor = self.cursor.filter(|index| *index < self.rows.len());
        cx.notify();
    }

    pub(super) fn host_label(&self, id: HostId) -> String {
        self.hosts
            .iter()
            .find(|host| host.id == id)
            .map_or_else(|| id.to_string(), |host| host.label.clone())
    }

    /// Starts the row's forward; a saved one keeps its vault id where the manager allows it.
    pub(super) fn start(&mut self, row: &ForwardRow, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let (saved, spec) = (row.saved, row.spec.clone());
        let previous = row.live.as_ref().map(|live| live.id);
        self.runtime.run(
            cx,
            async move { Ok(start_forward(&core, saved, previous, spec).await) },
            |this, result, cx| {
                this.notice = match result {
                    Ok(started) => started.err().map(|error| error.notice()),
                    Err(error) => Some(Notice::error(&error)),
                };
                this.refresh_live(cx);
            },
        );
    }

    pub(super) fn stop(&mut self, id: ForwardId, cx: &mut Context<Self>) {
        let forwards = self.core.forwards.clone();
        self.runtime.run(
            cx,
            async move { forwards.close(id).await },
            |this, result, cx| {
                this.notice = result.err().map(|error| Notice::error(&error));
                this.refresh_live(cx);
            },
        );
    }

    /// Stops the forward if it runs, then removes it from the vault.
    pub(super) fn delete(&mut self, row: &ForwardRow, cx: &mut Context<Self>) {
        let (forwards, store) = (self.core.forwards.clone(), self.core.hosts.clone());
        let live = row
            .is_running()
            .then(|| row.live.as_ref().map(|l| l.id))
            .flatten();
        let saved = row.saved;
        self.confirm_delete = None;
        self.runtime.run(
            cx,
            async move {
                if let Some(id) = live {
                    forwards.close(id).await?;
                }
                if let Some(id) = saved {
                    store.delete_forward(id).await?;
                }
                Ok(())
            },
            |this, result, cx| {
                this.notice = result.err().map(|error| Notice::error(&error));
                this.reload(cx);
            },
        );
    }
}

/// Reads the counters of running forwards every [`COUNTER_REFRESH`] while the panel lives.
fn counter_ticker(cx: &mut Context<ForwardsPanel>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(COUNTER_REFRESH).await;
            if this.update(cx, |this, cx| this.refresh_live(cx)).is_err() {
                return;
            }
        }
    })
}

impl gpui::Focusable for ForwardsPanel {
    /// The list while it has rows (arrows, Delete), the panel otherwise (Ctrl+N, Ctrl+R).
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        if self.rows.is_empty() {
            self.focus.clone()
        } else {
            self.list_focus.clone()
        }
    }
}
