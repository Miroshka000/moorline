//! What the user does with the selected snippet: fill in, paste, pin, delete.

use super::template::{self, FillError};
use super::view::{SnippetsEvent, SnippetsPanel, fill_error_text};
use crate::common::Notice;
use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::input::InputState;
use moorline_api::ids::SnippetId;
use std::collections::BTreeMap;

impl SnippetsPanel {
    /// One input per variable; values typed for a name survive switching snippets.
    pub(super) fn rebuild_variables(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = self
            .selected()
            .map(|s| template::variables(&s.body))
            .unwrap_or_default();
        let mut old: BTreeMap<String, Entity<InputState>> = self.variables.drain(..).collect();
        self.variables = names
            .into_iter()
            .map(|name| {
                let input = old.remove(&name).unwrap_or_else(|| {
                    cx.new(|cx| InputState::new(window, cx).placeholder(name.clone()))
                });
                (name, input)
            })
            .collect();
    }

    /// The body with the variables filled in.
    pub(super) fn filled(&self, cx: &Context<Self>) -> Option<Result<String, FillError>> {
        let snippet = self.selected()?;
        let values: BTreeMap<String, String> = self
            .variables
            .iter()
            .map(|(name, input)| (name.clone(), input.read(cx).value().to_string()))
            .collect();
        Some(template::fill(&snippet.body, &values))
    }

    /// Pastes the filled snippet (and presses Enter when `run`).
    pub(super) fn paste(&mut self, run: bool, cx: &mut Context<Self>) {
        match self.filled(cx) {
            Some(Ok(text)) => {
                self.notice = None;
                cx.emit(SnippetsEvent::Paste { text, run });
            }
            Some(Err(error)) => self.notice = Some(Notice::error_text(fill_error_text(&error))),
            None => {}
        }
        cx.notify();
    }

    pub(super) fn toggle_pin(
        &mut self,
        id: SnippetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut host) = self.host.clone() else {
            return;
        };
        if let Some(position) = host.pinned_snippets.iter().position(|pinned| *pinned == id) {
            host.pinned_snippets.remove(position);
        } else {
            host.pinned_snippets.push(id);
        }
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { store.upsert_host(host).await },
            |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                this.reload(window, cx);
            },
        );
    }

    pub(super) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected().map(|s| s.id) else {
            return;
        };
        self.confirm_delete = false;
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { store.delete_snippet(id).await },
            |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                this.reload(window, cx);
            },
        );
    }
}
