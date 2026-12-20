//! Copying a public key: stored with the identity, or read from the key file's `.pub`.

use super::import;
use super::view::KeyManager;
use crate::common::Notice;
use gpui::{ClipboardItem, Context};
use moorline_api::model::{Identity, IdentityKind};
use rust_i18n::t;

impl KeyManager {
    /// Copies the public key of `identity` (reading a key file's `.pub` when needed).
    pub(super) fn copy_public_key(&mut self, identity: &Identity, cx: &mut Context<Self>) {
        match &identity.kind {
            IdentityKind::StoredKey { public_key, .. }
            | IdentityKind::Certificate { public_key, .. } => {
                self.write_clipboard(public_key.clone(), cx)
            }
            IdentityKind::KeyFile { path, .. } => {
                let path = path.clone();
                let read = self
                    .runtime
                    .spawn_blocking(move || import::public_key_of_file(&path));
                self.runtime.run(cx, read, |this, result, cx| {
                    match result {
                        Ok(line) => this.write_clipboard(line, cx),
                        Err(error) => this.notice = Some(Notice::error(&error)),
                    }
                    cx.notify();
                });
            }
            IdentityKind::Password | IdentityKind::Agent { .. } => {}
        }
        cx.notify();
    }

    pub(super) fn write_clipboard(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = Some(Notice::info(t!("keys.copied").into_owned()));
    }
}
