//! The host editor: load, fill, check and save one host.

use super::form::{HostForm, HostProblem};
use super::inputs::Inputs;
use crate::actions::{Cancel, PANEL, Save};
use crate::common::{Choice, CoreRuntime, Notice};
use gpui::{
    Context, Div, EventEmitter, FocusHandle, InteractiveElement as _, Stateful, Subscription,
    Window,
};
use gpui_component::select::SelectEvent;

use moorline_api::agent::AgentMode;
use moorline_api::core::Core;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::{Group, Host, Identity};
use rust_i18n::t;

/// What the editor tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEditorEvent {
    /// The host was saved (new or changed).
    Saved(HostId),
    /// The host was deleted: the app closes the editor.
    Deleted(HostId),
    /// Cancel or Escape: the app closes the editor's tab.
    Closed,
}

/// Edits one saved host (or a new one): address and login, group and tags, jump chain, proxy
/// (its password kept as a `Password` identity), agent mode and agent forwarding, look.
pub struct HostEditor {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) focus: FocusHandle,
    /// The host being edited, as loaded (a fresh one for "new host").
    pub(super) base: Option<Host>,
    pub(super) is_new: bool,
    pub(super) hosts: Vec<Host>,
    pub(super) groups: Vec<Group>,
    pub(super) identities: Vec<Identity>,
    pub(super) inputs: Inputs,
    pub(super) problems: Vec<HostProblem>,
    /// "Bypass" was chosen and waits for the explicit confirmation.
    pub(super) confirm_bypass: bool,
    pub(super) confirm_delete: bool,
    pub(super) saving: bool,
    pub(super) notice: Option<Notice>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<HostEditorEvent> for HostEditor {}

impl HostEditor {
    /// `host`: the host to edit, `None` for a new one.
    pub fn new(
        core: Core,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = Inputs::new(window, cx);
        let subscriptions = vec![cx.subscribe_in(
            &inputs.jump_add,
            window,
            |this, _, event: &SelectEvent<Vec<Choice<HostId>>>, window, cx| {
                if let SelectEvent::Confirm(Some(jump)) = event
                    && !this.inputs.jump_hosts.contains(jump)
                {
                    this.inputs.jump_hosts.push(*jump);
                    this.refresh_jump_choices(window, cx);
                }
            },
        )];
        let mut editor = Self {
            core,
            runtime: CoreRuntime::current(),
            focus: cx.focus_handle(),
            base: None,
            is_new: host.is_none(),
            hosts: Vec::new(),
            groups: Vec::new(),
            identities: Vec::new(),
            inputs,
            problems: Vec::new(),
            confirm_bypass: false,
            confirm_delete: false,
            saving: false,
            notice: None,
            _subscriptions: subscriptions,
        };
        editor.load(host, window, cx);
        editor
    }

    pub(super) fn load(
        &mut self,
        host: Option<HostId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        let work = async move {
            let hosts = store.hosts().await?;
            let groups = store.groups().await?;
            let identities = identities.identities().await?;
            let default_mode = store.agent_settings().await?.default_mode;
            Ok((hosts, groups, identities, default_mode))
        };
        self.runtime
            .run_in(window, cx, work, move |this, result, window, cx| {
                match result {
                    Ok(loaded) => this.loaded(host, loaded, window, cx),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            });
    }

    /// Fills the editor with `host` (or a new host) from what was read.
    fn loaded(
        &mut self,
        host: Option<HostId>,
        (hosts, groups, identities, default_mode): Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let base = match host {
            Some(id) => hosts.iter().find(|h| h.id == id).cloned(),
            None => Some(new_host(default_mode)),
        };
        self.hosts = hosts;
        self.groups = groups;
        self.identities = identities;
        self.set_choices(window, cx);
        let Some(base) = base else {
            self.notice = Some(Notice::error_text(t!("hosts.gone").into_owned()));
            return;
        };
        self.inputs.fill(&HostForm::from_host(&base), window, cx);
        self.base = Some(base);
        self.refresh_jump_choices(window, cx);
    }

    pub(super) fn wire_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.key_context(PANEL)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(HostEditorEvent::Closed)))
    }
}

/// Everything the editor reads before it shows a host.
type Loaded = (Vec<Host>, Vec<Group>, Vec<Identity>, AgentMode);

/// A fresh host on port 22 in the agent mode the user chose for new hosts.
fn new_host(agent_mode: AgentMode) -> Host {
    let now = chrono::Utc::now();
    Host {
        id: HostId::new(),
        label: String::new(),
        address: String::new(),
        port: super::form::DEFAULT_SSH_PORT,
        username: String::new(),
        group: None::<GroupId>,
        tags: Vec::new(),
        identity: None,
        jump_hosts: Vec::new(),
        proxy: None,
        agent_forwarding: false,
        keepalive_secs: None,
        env: Default::default(),
        startup_command: None,
        pinned_snippets: Vec::new(),
        agent_mode,
        appearance: Default::default(),
        notes: String::new(),
        created_at: now,
        updated_at: now,
    }
}

impl gpui::Focusable for HostEditor {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}
