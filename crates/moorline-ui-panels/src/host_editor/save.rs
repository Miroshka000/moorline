//! Saving and deleting the edited host.

use super::view::{HostEditor, HostEditorEvent};
use crate::common::Notice;
use chrono::Utc;
use gpui::{Context, Window};
use moorline_api::KError;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, IdentityKind, ProxySpec};
use moorline_api::secret::Secret;
use rust_i18n::t;

impl HostEditor {
    /// Checks the form; if it is right, saves the proxy password (if a new one was typed) and
    /// the host. The form goes onto the host as the vault has it now, so what other places
    /// changed meanwhile (pinned snippets, an agent mode set from the tab) is kept.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(base) = self.base.clone().filter(|_| !self.saving) else {
            return;
        };
        let form = self.inputs.read(cx);
        let checked = match form.apply(base.clone(), &self.hosts, Utc::now()) {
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
        let label = t!("hosts.proxy_password_label", host = checked.label).into_owned();
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        let (others, is_new) = (self.hosts.clone(), self.is_new);
        self.saving = true;
        self.runtime.run_in(
            window,
            cx,
            async move {
                let current = match store.host(base.id).await {
                    Ok(current) if !is_new => current,
                    Ok(_) | Err(KError::NotFound(_)) => base,
                    Err(error) => return Err(error),
                };
                let mut host = form
                    .apply(current, &others, Utc::now())
                    .map_err(|_| KError::Conflict(t!("hosts.changed_meanwhile").into_owned()))?;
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
}

/// Points the host's SOCKS5 or HTTP proxy at its password identity.
fn set_proxy_identity(host: &mut Host, id: IdentityId) {
    if let Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) = host.proxy.as_mut() {
        server.identity = Some(id);
    }
}
