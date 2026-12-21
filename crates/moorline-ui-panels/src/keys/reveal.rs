//! Showing and copying a saved password. It is on the screen, and in the clipboard, only for a
//! while; no message, event or log line has it.

use super::view::{KeyManager, KeyManagerEvent};
use crate::common::Notice;
use gpui::{App, ClipboardItem, Context, Task};
use moorline_api::KResult;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::secret::Secret;
use rust_i18n::t;
use std::time::Duration;

/// How long a password stays on the screen.
pub(super) const SHOWN_FOR: Duration = Duration::from_secs(30);
/// How long a copied one stays in the clipboard.
pub(super) const COPIED_FOR: Duration = Duration::from_secs(30);

/// The password on the screen. There is one at a time, and it is wiped from memory when it goes.
pub(super) struct ShownPassword {
    pub id: IdentityId,
    pub secret: Secret,
    _hides: Task<()>,
}

/// What the user wants with a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    See,
    Copy,
}

impl KeyManager {
    /// Whether the vault may hold something to show for `identity`: a password, or the passphrase
    /// of its key.
    pub(super) fn may_show(&self, identity: &Identity) -> bool {
        let kept = match &identity.kind {
            IdentityKind::Password => true,
            IdentityKind::StoredKey { has_passphrase, .. }
            | IdentityKind::KeyFile { has_passphrase, .. } => *has_passphrase,
            IdentityKind::Agent { .. } | IdentityKind::Certificate { .. } => false,
        };
        kept && self.passwords.is_some()
    }

    /// The password on the screen, when it is that of identity `id`.
    pub(super) fn shown_password(&self, id: IdentityId) -> Option<&Secret> {
        let shown = self.shown.as_ref().filter(|shown| shown.id == id)?;
        Some(&shown.secret)
    }

    /// Shows the password of `identity`, or hides it again.
    pub(super) fn toggle_password(&mut self, identity: &Identity, cx: &mut Context<Self>) {
        if self.shown_password(identity.id).is_some() {
            return self.hide_password(cx);
        }
        self.read_password(identity, Wish::See, cx);
    }

    /// Copies the password of `identity`; the clipboard forgets it after a while.
    pub(super) fn copy_password(&mut self, identity: &Identity, cx: &mut Context<Self>) {
        self.read_password(identity, Wish::Copy, cx);
    }

    /// Takes the password off the screen: its time is up, the page is left or the vault locked.
    pub fn hide_password(&mut self, cx: &mut Context<Self>) {
        if self.shown.take().is_some() {
            cx.notify();
        }
    }

    fn read_password(&mut self, identity: &Identity, wish: Wish, cx: &mut Context<Self>) {
        let Some(passwords) = self.passwords.clone() else {
            return;
        };
        let (id, label) = (identity.id, identity.label.clone());
        self.notice = None;
        self.runtime.run(
            cx,
            async move { passwords.read(id).await },
            move |this, read: KResult<Option<Secret>>, cx| {
                match (read, wish) {
                    (Ok(Some(secret)), Wish::See) => this.show(id, label, secret, cx),
                    (Ok(Some(secret)), Wish::Copy) => this.copied(label, secret, cx),
                    (Ok(None), _) => {
                        this.notice = Some(Notice::info(t!("keys.nothing_saved").into_owned()));
                    }
                    (Err(error), _) => this.notice = Some(Notice::error(&error)),
                }
                cx.notify();
            },
        );
    }

    fn show(&mut self, id: IdentityId, label: String, secret: Secret, cx: &mut Context<Self>) {
        let hides = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN_FOR).await;
            let _gone = this.update(cx, |this, cx| this.hide_password(cx));
        });
        self.shown = Some(ShownPassword {
            id,
            secret,
            _hides: hides,
        });
        cx.emit(KeyManagerEvent::PasswordShown { label });
    }

    fn copied(&mut self, label: String, secret: Secret, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(secret.expose().to_owned()));
        forget_in_clipboard(secret, cx);
        let seconds = COPIED_FOR.as_secs();
        let said = t!("keys.password_copied", seconds = seconds).into_owned();
        self.notice = Some(Notice::info(said));
        cx.emit(KeyManagerEvent::PasswordCopied { label });
    }
}

/// Empties the clipboard in a while, unless something else was copied since. This outlives the
/// page.
fn forget_in_clipboard(secret: Secret, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(COPIED_FOR).await;
        cx.update(|cx| {
            let copied = cx.read_from_clipboard().and_then(|item| item.text());
            if copied.as_deref() == Some(secret.expose()) {
                cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
            }
        });
    })
    .detach();
}
