//! The forwards panel: saved and running forwards, start, stop, add, delete.

use super::form_view::FormInputs;
use super::rows::{ForwardRow, merge};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, Save, SelectNext, SelectPrevious,
};
use crate::common::{BusEvent, CoreRuntime, Notice, listen, step_cursor};
use gpui::{Context, Div, FocusHandle, InteractiveElement as _, Stateful, Task, Window};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::Host;
use std::time::Duration;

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
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(COUNTER_REFRESH).await;
                if this.update(cx, |this, cx| this.refresh_live(cx)).is_err() {
                    return;
                }
            }
        });
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle(),
            host,
            hosts: Vec::new(),
            saved: Vec::new(),
            rows: Vec::new(),
            cursor: None,
            form: None,
            notice: None,
            confirm_delete: None,
            _bus: bus,
            _ticker: ticker,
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

    pub(super) fn start(&mut self, spec: ForwardSpec, cx: &mut Context<Self>) {
        let forwards = self.core.forwards.clone();
        self.runtime.run(
            cx,
            async move { forwards.open(spec).await },
            |this, result, cx| {
                this.notice = result.err().map(|error| Notice::error(&error));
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

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.cursor = step_cursor(self.cursor, delta, self.rows.len());
        self.confirm_delete = None;
        cx.notify();
    }

    /// Enter on a row: start it if stopped, stop it if running.
    fn toggle_selected(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.cursor.and_then(|i| self.rows.get(i)).cloned() else {
            return;
        };
        match (&row.live, row.is_running()) {
            (Some(live), true) => self.stop(live.id, cx),
            _ => self.start(row.spec, cx),
        }
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewItem, window, cx| this.open_form(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.submit(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.close_form(window, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.reload(cx)))
    }

    pub(super) fn wire_list_actions(
        &self,
        list: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        list.key_context(LIST)
            .track_focus(&self.list_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.toggle_selected(cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.confirm_delete = this
                    .cursor
                    .and_then(|i| this.rows.get(i))
                    .and_then(|row| row.saved);
                cx.notify();
            }))
    }
}
