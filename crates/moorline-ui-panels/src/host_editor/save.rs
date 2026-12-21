//! Saving and deleting the edited host.

use super::form::HostForm;
use super::replaced_identity::{Replaced, forget_replaced};
use super::view::{HostEditor, HostEditorEvent};
use crate::common::Notice;
use crate::keys::proxy_identity;
use chrono::Utc;
use gpui::{Context, Window};
use moorline_api::ids::{HostId, IdentityId};
use moorline_api::model::{Host, IdentityKind, ProxySpec};
use moorline_api::secret::Secret;
use moorline_api::store::{HostStore, IdentityStore};
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::sync::Arc;

/// Everything a save needs off the UI thread.
struct SaveJob {
    store: Arc<dyn HostStore>,
    identities: Arc<dyn IdentityStore>,
    form: HostForm,
    /// The host as the editor loaded it (the one saved when it is new).
    base: Host,
    is_new: bool,
    others: Vec<Host>,
    /// A newly typed proxy password and the label of its identity.
    proxy_password: Option<(String, Secret)>,
    /// A newly typed sign-in password and the label of its identity.
    login_password: Option<(String, Secret)>,
    /// Labels the editor gives this host's proxy and sign-in password identities, before and
    /// after a rename: the ones a new password replaces.
    proxy_labels: [String; 2],
    login_labels: [String; 2],
}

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
        let job = self.save_job(form, base, &checked, cx);
        self.saving = true;
        self.runtime
            .run_in(window, cx, job.run(), |this, result, window, cx| {
                this.saved(result, window, cx)
            });
        cx.notify();
    }

    /// The save of the checked host `checked`, with the passwords typed in the editor.
    fn save_job(&self, form: HostForm, base: Host, checked: &Host, cx: &Context<Self>) -> SaveJob {
        let password = self.inputs.proxy_password.read(cx).value().to_string();
        let label = t!("hosts.proxy_password_label", host = checked.label).into_owned();
        let proxy_password = (!password.is_empty() && form.proxy.kind.is_server())
            .then(|| (label, Secret::new(password)));
        let login_password = typed_secret(&self.inputs.password, cx).map(|secret| {
            let label = t!("hosts.password_label", host = checked.label).into_owned();
            (label, secret)
        });
        let (old, new) = (base.label.as_str(), checked.label.as_str());
        let proxy_labels = [old, new].map(|host| t!("hosts.proxy_password_label", host = host));
        let login_labels = [old, new].map(|host| t!("hosts.password_label", host = host));
        SaveJob {
            store: self.core.hosts.clone(),
            identities: self.core.identities.clone(),
            form,
            base,
            is_new: self.is_new,
            others: self.hosts.clone(),
            proxy_password,
            login_password,
            proxy_labels: proxy_labels.map(|label| label.into_owned()),
            login_labels: login_labels.map(|label| label.into_owned()),
        }
    }

    /// After a save: the editor shows the saved host (without the typed password) or the error.
    fn saved(&mut self, result: KResult<HostId>, window: &mut Window, cx: &mut Context<Self>) {
        self.saving = false;
        match result {
            Ok(id) => {
                self.notice = Some(Notice::info(t!("hosts.saved").into_owned()));
                self.is_new = false;
                for typed in [&self.inputs.proxy_password, &self.inputs.password] {
                    typed.update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.emit(HostEditorEvent::Saved(id));
                self.load(Some(id), window, cx);
            }
            Err(error) => self.notice = Some(Notice::error(&error)),
        }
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

impl SaveJob {
    /// Applies the form to the host as stored now, saves the typed passwords, then the host;
    /// a password identity the editor made for this host before and a new one replaced goes.
    async fn run(self) -> KResult<HostId> {
        let current = match self.store.host(self.base.id).await {
            Ok(current) if !self.is_new => current,
            Ok(_) | Err(KError::NotFound(_)) => self.base,
            Err(error) => return Err(error),
        };
        let mut host = (self.form)
            .apply(current, &self.others, Utc::now())
            .map_err(|_| KError::Conflict(t!("hosts.changed_meanwhile").into_owned()))?;
        let (old_login, old_proxy) = (host.identity, proxy_identity(&host));
        if let Some((label, password)) = self.proxy_password {
            let id = (self.identities)
                .add_identity(label, IdentityKind::Password, None, Some(password))
                .await?;
            set_proxy_identity(&mut host, id);
        }
        if let Some((label, password)) = self.login_password {
            let id = (self.identities)
                .add_identity(label, IdentityKind::Password, None, Some(password))
                .await?;
            host.identity = Some(id);
        }
        self.store.upsert_host(host.clone()).await?;
        let replaced = [
            Replaced {
                old: old_proxy,
                labels: &self.proxy_labels,
            },
            Replaced {
                old: old_login,
                labels: &self.login_labels,
            },
        ];
        forget_replaced(self.identities.as_ref(), &host, &self.others, &replaced).await;
        Ok(host.id)
    }
}

/// Points the host's SOCKS5 or HTTP proxy at its password identity.
fn set_proxy_identity(host: &mut Host, id: IdentityId) {
    if let Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) = host.proxy.as_mut() {
        server.identity = Some(id);
    }
}

/// What was typed into a password field, `None` when it is empty.
fn typed_secret(
    input: &gpui::Entity<gpui_component::input::InputState>,
    cx: &gpui::App,
) -> Option<Secret> {
    let typed = input.read(cx).value().to_string();
    (!typed.is_empty()).then(|| Secret::new(typed))
}
