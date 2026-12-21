//! Saved passwords on the keys page: looking at one goes into the journal (its name, never the
//! password), and it goes off the screen when the page is left.

use super::{PaneContent, Workspace, WorkspaceTab};
use crate::agent_modes::{PASSWORD_COPIED_TOOL, PASSWORD_SHOWN_TOOL, record_use_of_password};
use crate::services::Services;
use gpui::{Context, Entity, Window};
use moorline_ui_panels::{KeyManager, KeyManagerEvent};

impl Workspace {
    pub(super) fn on_keys_event(
        &mut self,
        _: &Entity<KeyManager>,
        event: &KeyManagerEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tool, label) = match event {
            KeyManagerEvent::PasswordShown { label } => (PASSWORD_SHOWN_TOOL, label.clone()),
            KeyManagerEvent::PasswordCopied { label } => (PASSWORD_COPIED_TOOL, label.clone()),
            KeyManagerEvent::Added(_) => return,
        };
        let core = Services::core(cx);
        Services::spawn(cx, async move {
            if let Err(error) = record_use_of_password(&core, tool, label).await {
                tracing::warn!(%error, "the use of a password is not in the journal");
            }
        });
    }

    /// Another tab was opened: no password stays on a page nobody looks at.
    pub(super) fn hide_passwords(&self, cx: &mut Context<Self>) {
        let pages = self.tabs.iter().filter_map(WorkspaceTab::focused);
        let managers: Vec<Entity<KeyManager>> = pages
            .filter_map(PaneContent::page)
            .filter_map(|page| page.downcast())
            .collect();
        for manager in managers {
            manager.update(cx, |manager, cx| manager.hide_password(cx));
        }
    }
}
