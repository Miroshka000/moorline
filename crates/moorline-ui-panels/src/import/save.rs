//! Saving what the wizard's preview has checked: hosts, the jump hosts they need, key files.

use super::plan::expand_home;
use super::view::{ImportEvent, ImportWizard};
use crate::common::Notice;
use crate::keys::key_file;
use gpui::Context;
use moorline_api::KResult;
use moorline_api::model::IdentityKind;
use rust_i18n::t;

impl ImportWizard {
    /// Saves the checked hosts (and the jump hosts they need) and key files.
    pub(super) fn import(&mut self, cx: &mut Context<Self>) {
        let Some(choice) = self.choice.as_ref().filter(|_| !self.busy) else {
            return;
        };
        let (hosts, added) = choice.hosts_to_save();
        let key_files: Vec<String> = choice
            .key_files_to_add()
            .iter()
            .map(|path| expand_home(path, self.home.as_deref()))
            .collect();
        let (store, identities) = (self.core.hosts.clone(), self.core.identities.clone());
        let kinds = self
            .runtime
            .spawn_blocking(move || Ok(key_file_kinds(key_files)));
        self.busy = true;
        let work = async move {
            let host_count = hosts.len();
            for host in hosts {
                store.upsert_host(host).await?;
            }
            let keys = kinds.await?;
            let key_count = keys.len();
            for (label, kind) in keys {
                identities.add_identity(label, kind, None, None).await?;
            }
            Ok((host_count, key_count))
        };
        self.runtime.run(cx, work, move |this, result, cx| {
            this.imported(result, &added, cx)
        });
        cx.notify();
    }

    /// After an import: how many hosts and keys were saved (and which jump hosts came along),
    /// or the error.
    fn imported(
        &mut self,
        result: KResult<(usize, usize)>,
        added: &[String],
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match result {
            Ok((hosts, keys)) => {
                self.choice = None;
                self.done = Some((hosts, keys));
                self.notice = (!added.is_empty()).then(|| {
                    let text = t!("import.jumps_added", hosts = added.join(", "));
                    Notice::info(text.into_owned())
                });
                cx.emit(ImportEvent::Imported { hosts, keys });
            }
            Err(error) => self.notice = Some(Notice::error(&error)),
        }
        cx.notify();
    }
}

/// A `KeyFile` identity for each path, named after the file; whether a passphrase protects it
/// is read from the file when it can be (a missing file is added as unprotected). Blocking.
fn key_file_kinds(paths: Vec<String>) -> Vec<(String, IdentityKind)> {
    paths
        .into_iter()
        .map(|path| {
            let has_passphrase = crate::keys::read_small(&path)
                .ok()
                .and_then(|bytes| key_file::inspect(&String::from_utf8_lossy(&bytes)).ok())
                .is_some_and(|info| info.encrypted);
            let label = crate::keys::default_label(&path);
            (
                label,
                IdentityKind::KeyFile {
                    path,
                    has_passphrase,
                },
            )
        })
        .collect()
}
