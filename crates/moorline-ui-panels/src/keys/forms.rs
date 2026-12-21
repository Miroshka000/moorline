//! The two forms above the key list: a new key and an imported key file.

use super::found::FoundKey;
use super::import;
use super::texts::import_error_text;
use super::view::{KeyForm, KeyManager, KeyManagerEvent};
use crate::common::{Notice, pick_file_into};
use gpui::{Context, Window};
use moorline_api::ids::IdentityId;
use moorline_api::secret::Secret;
use moorline_api::{KError, KResult};
use rust_i18n::t;

impl KeyManager {
    pub(super) fn open_form(&mut self, form: KeyForm, window: &mut Window, cx: &mut Context<Self>) {
        self.form = form;
        self.generated = None;
        self.notice = None;
        for input in [&self.label_input, &self.passphrase_input] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        let first = match form {
            KeyForm::Import => &self.path_input,
            KeyForm::Generate | KeyForm::None => &self.label_input,
        };
        first.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = KeyForm::None;
        self.confirm_delete = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    /// Enter in a field of the open form.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.form {
            KeyForm::Generate => self.generate(cx),
            KeyForm::Import => self.import(window, cx),
            KeyForm::None => {}
        }
    }

    /// Generates an ed25519 key in the vault and shows its public half.
    pub(super) fn generate(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let label = self.label_input.read(cx).value().trim().to_owned();
        let label = if label.is_empty() {
            t!("keys.default_label").into_owned()
        } else {
            label
        };
        let identities = self.core.identities.clone();
        self.busy = true;
        self.runtime.run(
            cx,
            async move { identities.generate_key(label).await },
            |this, result, cx| {
                this.busy = false;
                match result {
                    Ok((id, public_key)) => {
                        this.form = KeyForm::None;
                        this.generated =
                            Some((t!("keys.generated").into_owned().into(), public_key));
                        this.notice = None;
                        cx.emit(KeyManagerEvent::Added(id));
                        this.reload(cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
    }

    /// Reads the chosen key file (off the UI thread) and adds it to the vault.
    pub(super) fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path_input.read(cx).value().trim().to_owned();
        if self.busy || path.is_empty() {
            if path.is_empty() {
                self.notice = Some(Notice::error_text(t!("keys.path_missing").into_owned()));
                cx.notify();
            }
            return;
        }
        let label = self.label_input.read(cx).value().to_string();
        let passphrase = self.passphrase_input.read(cx).value();
        let passphrase = (!passphrase.is_empty()).then(|| Secret::new(passphrase.to_string()));
        let store_copy = self.store_copy;
        let identities = self.core.identities.clone();
        let prepared = self.runtime.spawn_blocking(move || {
            import::prepare(&path, &label, store_copy)
                .map_err(|error| KError::Invalid(import_error_text(&error)))
        });
        self.busy = true;
        let work = async move {
            let key = prepared.await?;
            identities
                .add_identity(key.label, key.kind, key.private_key, passphrase)
                .await
        };
        self.runtime
            .run_in(window, cx, work, |this, result, window, cx| {
                this.imported(result, window, cx)
            });
    }

    /// Copies keys found in `~/.ssh` into the vault, one after another; what cannot be added is
    /// named, the rest goes in. A key with a passphrase asks for it on connect.
    pub(super) fn add_found(&mut self, keys: Vec<FoundKey>, cx: &mut Context<Self>) {
        if self.busy || keys.is_empty() {
            return;
        }
        self.busy = true;
        let identities = self.core.identities.clone();
        let runtime = self.runtime.clone();
        let work = async move {
            let mut added = Vec::new();
            for key in keys {
                let prepared = runtime.spawn_blocking(move || {
                    import::prepare(&key.path, &key.name, true)
                        .map_err(|error| KError::Invalid(import_error_text(&error)))
                });
                let result = match prepared.await {
                    Ok(key) => {
                        let secret = None;
                        identities
                            .add_identity(key.label, key.kind, key.private_key, secret)
                            .await
                    }
                    Err(error) => Err(error),
                };
                added.push(result);
            }
            Ok(added)
        };
        self.runtime.run(cx, work, |this, added, cx| {
            this.busy = false;
            let added: KResult<Vec<IdentityId>> =
                added.and_then(|results| results.into_iter().collect());
            this.notice = Some(match added {
                Ok(ids) => {
                    let text = t!("keys.added", count = ids.len()).into_owned();
                    ids.into_iter()
                        .for_each(|id| cx.emit(KeyManagerEvent::Added(id)));
                    Notice::info(text)
                }
                Err(error) => Notice::error(&error),
            });
            this.reload(cx);
        });
        cx.notify();
    }

    /// After an import: the new key in the list (the passphrase field emptied) or the error.
    fn imported(
        &mut self,
        result: KResult<IdentityId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match result {
            Ok(id) => {
                self.form = KeyForm::None;
                // The passphrase is in the vault now; the field does not keep it.
                self.passphrase_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.notice = Some(Notice::info(t!("keys.imported").into_owned()));
                cx.emit(KeyManagerEvent::Added(id));
                self.reload(cx);
            }
            Err(KError::Invalid(text)) => self.notice = Some(Notice::error_text(text)),
            Err(error) => self.notice = Some(Notice::error(&error)),
        }
        cx.notify();
    }

    pub(super) fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        pick_file_into(self.path_input.clone(), window, cx, |_, _, _| {});
    }
}
