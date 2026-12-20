//! Saving and deleting the edited host.

use super::view::{HostEditor, HostEditorEvent};
use crate::common::Notice;
use gpui::{Context, Window};
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, IdentityKind, ProxySpec};
use moorline_api::secret::Secret;
use rust_i18n::t;

impl HostEditor {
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
}

/// Points the host's SOCKS5 or HTTP proxy at its password identity.
fn set_proxy_identity(host: &mut Host, id: IdentityId) {
    if let Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) = host.proxy.as_mut() {
        server.identity = Some(id);
    }
}
