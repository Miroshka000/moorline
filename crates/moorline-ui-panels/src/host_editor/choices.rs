//! The editor's choices: dropdowns (group, login, proxy password), the jump chain, the proxy
//! type and the agent mode.

use super::proxy::ProxyType;
use super::view::HostEditor;
use crate::common::{Choice, host_title, sorted_hosts};
use gpui::{Context, Window};
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use moorline_api::model::IdentityKind;
use rust_i18n::t;

impl HostEditor {
    pub(super) fn set_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
}
