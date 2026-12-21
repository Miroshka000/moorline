//! What the user does with the selected snippet: fill in, paste, pin, delete.

use super::template::{self, FillError, Piece};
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

    /// The values typed for the variables of the selected snippet.
    fn values(&self, cx: &Context<Self>) -> BTreeMap<String, String> {
        self.variables
            .iter()
            .map(|(name, input)| (name.clone(), input.read(cx).value().to_string()))
            .collect()
    }

    /// The selected snippet as it stands, for the preview.
    pub(super) fn preview(&self, cx: &Context<Self>) -> Vec<Piece> {
        self.selected()
            .map(|snippet| template::preview(&snippet.body, &self.values(cx)))
            .unwrap_or_default()
    }

    /// The body with the variables filled in.
    fn filled(&self, cx: &Context<Self>) -> Option<Result<String, FillError>> {
        let snippet = self.selected()?;
        Some(template::fill(&snippet.body, &self.values(cx)))
    }

    /// Runs only for a host: the panel of all hosts pastes into whichever terminal the app
    /// picks, and that one may be another host than the user thinks of, so Enter stays theirs.
    pub(super) fn can_run(&self) -> bool {
        self.host_id.is_some()
    }

    /// Pastes the filled snippet (and presses Enter when `run` and the panel is a host's).
    pub(super) fn paste(&mut self, run: bool, cx: &mut Context<Self>) {
        let run = run && self.can_run();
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

    /// Pins `id` to the panel's host, or unpins it. The host is read again first, so the
    /// change lands on its current version.
    pub(super) fn toggle_pin(
        &mut self,
        id: SnippetId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = self.host.as_ref().map(|host| host.id) else {
            return;
        };
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move {
                let mut host = store.host(host).await?;
                match host.pinned_snippets.iter().position(|pinned| *pinned == id) {
                    Some(position) => {
                        host.pinned_snippets.remove(position);
                    }
                    None => host.pinned_snippets.push(id),
                }
                store.upsert_host(host).await
            },
            |this, result, window, cx| {
                if let Err(error) = result {
                    this.notice = Some(Notice::error(&error));
                }
                this.reload(window, cx);
            },
        );
    }

    /// Deletes the snippet the user confirmed (by id: the list may have moved since).
    pub(super) fn delete(&mut self, id: SnippetId, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_delete = None;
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
