//! The host editor: load, fill, check and save one host.

use super::form::{HostForm, HostProblem};
use super::inputs::Inputs;
use super::proxy::ProxyType;
use crate::actions::{Cancel, PANEL, Save};
use crate::common::{Choice, CoreRuntime, Notice, host_title, sorted_hosts};
use gpui::{
    Context, Div, EventEmitter, FocusHandle, InteractiveElement as _, Stateful, Subscription,
    Window,
};
use gpui_component::select::SelectEvent;
use moorline_api::KResult;
use moorline_api::agent::AgentMode;
use moorline_api::core::Core;
use moorline_api::ids::{GroupId, HostId, IdentityId};
use moorline_api::model::{Group, Host, Identity, IdentityKind, ProxySpec};
use moorline_api::secret::Secret;
use rust_i18n::t;

/// What the editor tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEditorEvent {
    Saved(HostId),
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

    fn load(&mut self, host: Option<HostId>, window: &mut Window, cx: &mut Context<Self>) {
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        self.runtime.run_in(
            window,
            cx,
            async move {
                let hosts = store.hosts().await?;
                let groups = store.groups().await?;
                let identities = identities.identities().await?;
                let default_mode = store.agent_settings().await?.default_mode;
                Ok((hosts, groups, identities, default_mode))
            },
            move |this, result: KResult<Loaded>, window, cx| {
                match result {
                    Ok((hosts, groups, identities, default_mode)) => {
                        let base = match host {
                            Some(id) => hosts.iter().find(|h| h.id == id).cloned(),
                            None => Some(new_host(default_mode)),
                        };
                        this.hosts = hosts;
                        this.groups = groups;
                        this.identities = identities;
                        this.set_choices(window, cx);
                        match base {
                            Some(base) => {
                                let form = HostForm::from_host(&base);
                                this.inputs.fill(&form, window, cx);
                                this.base = Some(base);
                                this.refresh_jump_choices(window, cx);
                            }
                            None => {
                                this.notice =
                                    Some(Notice::error_text(t!("hosts.gone").into_owned()))
                            }
                        }
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
    }

    fn set_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut groups = vec![Choice::new(None, t!("hosts.no_group").into_owned())];
        groups.extend(
            self.groups
                .iter()
                .map(|g| Choice::new(Some(g.id), g.name.clone())),
        );
        let mut logins = vec![Choice::new(None, t!("hosts.login_auto").into_owned())];
        logins.extend(
            self.identities
                .iter()
                .map(|i| Choice::new(Some(i.id), i.label.clone())),
        );
        let mut passwords = vec![Choice::new(
            None,
            t!("hosts.proxy_no_password").into_owned(),
        )];
        passwords.extend(
            self.identities
                .iter()
                .filter(|i| matches!(i.kind, IdentityKind::Password))
                .map(|i| Choice::new(Some(i.id), i.label.clone())),
        );
        self.inputs
            .group
            .update(cx, |select, cx| select.set_items(groups, window, cx));
        self.inputs
            .identity
            .update(cx, |select, cx| select.set_items(logins, window, cx));
        self.inputs
            .proxy_identity
            .update(cx, |select, cx| select.set_items(passwords, window, cx));
    }

    /// Hosts that can still be added to the jump chain: not this one, not already in it.
    pub(super) fn refresh_jump_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this_host = self.base.as_ref().map(|h| h.id);
        let choices: Vec<Choice<HostId>> = sorted_hosts(&self.hosts)
            .into_iter()
            .filter(|h| Some(h.id) != this_host && !self.inputs.jump_hosts.contains(&h.id))
            .map(|h| Choice::new(h.id, host_title(h)))
            .collect();
        self.inputs.jump_add.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_index(None, window, cx);
        });
        cx.notify();
    }

    pub(super) fn host_label(&self, id: HostId) -> String {
        self.hosts.iter().find(|h| h.id == id).map_or_else(
            || t!("hosts.deleted_host").into_owned(),
            |h| h.label.clone(),
        )
    }

    pub(super) fn move_jump(&mut self, index: usize, up: bool, cx: &mut Context<Self>) {
        let jumps = &mut self.inputs.jump_hosts;
        let other = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1).filter(|i| *i < jumps.len())
        };
        if let Some(other) = other {
            jumps.swap(index, other);
            cx.notify();
        }
    }

    pub(super) fn remove_jump(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index < self.inputs.jump_hosts.len() {
            self.inputs.jump_hosts.remove(index);
            self.refresh_jump_choices(window, cx);
        }
    }

    /// Chooses an agent mode; "Bypass" only after the explicit confirmation.
    pub(super) fn choose_mode(&mut self, mode: AgentMode, confirmed: bool, cx: &mut Context<Self>) {
        if mode == AgentMode::Bypass && !confirmed && self.inputs.agent_mode != AgentMode::Bypass {
            self.confirm_bypass = true;
        } else {
            self.inputs.agent_mode = mode;
            self.confirm_bypass = false;
        }
        cx.notify();
    }

    pub(super) fn set_proxy_type(&mut self, kind: ProxyType, cx: &mut Context<Self>) {
        self.inputs.proxy_type = kind;
        cx.notify();
    }

    /// Checks the form; if it is right, saves the proxy password (if a new one was typed) and
    /// the host.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base) = self.base.clone() else {
            return;
        };
        let form = self.inputs.read(cx);
        let mut host = match form.apply(base, &self.hosts, chrono::Utc::now()) {
            Ok(host) => host,
            Err(problems) => {
                self.problems = problems;
                self.notice = Some(Notice::error_text(t!("hosts.fix_fields").into_owned()));
                cx.notify();
                return;
            }
        };
        self.problems.clear();
        let password = self.inputs.proxy_password.read(cx).value().to_string();
        let new_password =
            (!password.is_empty() && form.proxy.kind.is_server()).then(|| Secret::new(password));
        let label = t!("hosts.proxy_password_label", host = host.label).into_owned();
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        self.saving = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                if let Some(password) = new_password {
                    let id = identities
                        .add_identity(label, IdentityKind::Password, None, Some(password))
                        .await?;
                    set_proxy_identity(&mut host, id);
                }
                let id = host.id;
                store.upsert_host(host).await?;
                Ok(id)
            },
            |this, result, window, cx| {
                this.saving = false;
                match result {
                    Ok(id) => {
                        this.notice = Some(Notice::info(t!("hosts.saved").into_owned()));
                        this.is_new = false;
                        this.inputs
                            .proxy_password
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.emit(HostEditorEvent::Saved(id));
                        this.load(Some(id), window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub(super) fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.base.as_ref().map(|h| h.id) else {
            return;
        };
        let store = self.core.hosts.clone();
        self.confirm_delete = false;
        self.runtime.run(
            cx,
            async move { store.delete_host(id).await },
            move |this, result, cx| {
                match result {
                    Ok(()) => cx.emit(HostEditorEvent::Deleted(id)),
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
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

fn set_proxy_identity(host: &mut Host, id: IdentityId) {
    if let Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) = host.proxy.as_mut() {
        server.identity = Some(id);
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
