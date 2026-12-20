//! The forwards panel: saved and running forwards, start, stop, add, delete.

use super::form::{DEFAULT_BIND_ADDR, ForwardField, ForwardForm, ForwardType};
use super::rows::{ForwardRow, merge};
use crate::actions::{
    Cancel, Delete, LIST, NewItem, Open, PANEL, Refresh, Save, SelectNext, SelectPrevious,
};
use crate::common::{BusEvent, Choice, CoreRuntime, Notice, host_title, listen, sorted_hosts};
use gpui::{
    AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, Stateful, Task,
    Window,
};
use gpui_component::IndexPath;
use gpui_component::input::InputState;
use gpui_component::select::SelectState;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::Host;
use rust_i18n::t;
use std::time::Duration;

/// How often the counters of running forwards are read again (they send no events).
const COUNTER_REFRESH: Duration = Duration::from_secs(2);

pub(super) type HostSelect = SelectState<Vec<Choice<HostId>>>;
/// Hosts and saved forwards, read together.
type Loaded = (Vec<Host>, Vec<(ForwardId, ForwardSpec)>);

/// The "new forward" form's inputs.
pub(super) struct FormInputs {
    pub host: Entity<HostSelect>,
    pub kind: ForwardType,
    pub bind_addr: Entity<InputState>,
    pub bind_port: Entity<InputState>,
    pub target_host: Entity<InputState>,
    pub target_port: Entity<InputState>,
    pub label: Entity<InputState>,
    pub auto_start: bool,
    pub save: bool,
    pub errors: Vec<ForwardField>,
}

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

    pub(super) fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choices: Vec<Choice<HostId>> = sorted_hosts(&self.hosts)
            .into_iter()
            .map(|host| Choice::new(host.id, host_title(host)))
            .collect();
        let selected = self
            .host
            .and_then(|host| choices.iter().position(|c| c.value == host))
            .map(IndexPath::new);
        let input = |placeholder: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let form = FormInputs {
            host: cx.new(|cx| SelectState::new(choices, selected, window, cx)),
            kind: ForwardType::Local,
            bind_addr: input(DEFAULT_BIND_ADDR.to_owned(), window, cx),
            bind_port: input(t!("forwards.port_placeholder").into_owned(), window, cx),
            target_host: input(
                t!("forwards.target_host_placeholder").into_owned(),
                window,
                cx,
            ),
            target_port: input(t!("forwards.port_placeholder").into_owned(), window, cx),
            label: input(t!("forwards.label_placeholder").into_owned(), window, cx),
            auto_start: false,
            save: true,
            errors: Vec::new(),
        };
        form.bind_port
            .update(cx, |input, cx| input.focus(window, cx));
        self.form = Some(form);
        self.notice = None;
        cx.notify();
    }

    pub(super) fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.confirm_delete = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    /// Checks the form, then saves and/or starts the forward.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_mut() else {
            return;
        };
        let text =
            |input: &Entity<InputState>, cx: &Context<Self>| input.read(cx).value().to_string();
        let typed = ForwardForm {
            host: form.host.read(cx).selected_value().copied(),
            kind: form.kind,
            bind_addr: text(&form.bind_addr, cx),
            bind_port: text(&form.bind_port, cx),
            target_host: text(&form.target_host, cx),
            target_port: text(&form.target_port, cx),
            label: text(&form.label, cx),
            auto_start: form.auto_start && form.save,
        };
        let spec = match typed.to_spec() {
            Ok(spec) => spec,
            Err(errors) => {
                form.errors = errors;
                cx.notify();
                return;
            }
        };
        let save = form.save;
        let (store, forwards) = (self.core.hosts.clone(), self.core.forwards.clone());
        self.runtime.run_in(
            window,
            cx,
            async move {
                if save {
                    store.upsert_forward(ForwardId::new(), spec.clone()).await?;
                }
                forwards.open(spec).await.map(drop)
            },
            |this, result, window, cx| {
                match result {
                    Ok(()) => this.close_form(window, cx),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                this.reload(cx);
            },
        );
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.rows.len();
        if len > 0 {
            self.cursor = Some(match self.cursor {
                None => 0,
                Some(current) => current.saturating_add_signed(delta).min(len - 1),
            });
            self.confirm_delete = None;
            cx.notify();
        }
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
