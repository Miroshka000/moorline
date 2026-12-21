//! Creating and editing a snippet inline.

use super::view::{SnippetEditor, SnippetsPanel};
use crate::common::Notice;
use gpui::{App, AppContext as _, Context, Window};
use gpui_component::input::{InputState, TextareaState};
use moorline_api::ids::SnippetId;
use moorline_api::model::Snippet;
use rust_i18n::t;

/// Rows the body editor shows before it scrolls.
const BODY_ROWS: usize = 4;

impl SnippetsPanel {
    /// Opens the editor for `id`, or for a new snippet.
    pub(super) fn open_editor(
        &mut self,
        id: Option<SnippetId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = id
            .and_then(|id| self.snippets.iter().find(|s| s.id == id))
            .cloned();
        let value = |pick: fn(&Snippet) -> String| existing.as_ref().map(pick).unwrap_or_default();
        let name = value(|s| s.name.clone());
        let description = value(|s| s.description.clone());
        let tags = value(|s| s.tags.join(", "));
        let body = value(|s| s.body.clone());
        let editor = SnippetEditor {
            id: id.unwrap_or_default(),
            name: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(t!("snippets.name_placeholder").into_owned())
                    .default_value(name)
            }),
            description: cx.new(|cx| InputState::new(window, cx).default_value(description)),
            tags: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(t!("snippets.tags_placeholder").into_owned())
                    .default_value(tags)
            }),
            body: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(BODY_ROWS)
                    .placeholder(t!("snippets.body_placeholder").into_owned())
                    .default_value(body)
            }),
        };
        editor.name.update(cx, |input, cx| input.focus(window, cx));
        self.editor = Some(editor);
        self.notice = None;
        cx.notify();
    }

    pub(super) fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        self.confirm_delete = None;
        window.focus(&self.list_focus, cx);
        cx.notify();
    }

    /// Saves the editor's snippet (a name and a body are required).
    pub(super) fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(snippet) = editor.snippet(cx) else {
            let text = t!("snippets.name_and_body").into_owned();
            self.notice = Some(Notice::error_text(text));
            cx.notify();
            return;
        };
        let store = self.core.hosts.clone();
        self.runtime.run_in(
            window,
            cx,
            async move { store.upsert_snippet(snippet).await },
            |this, result, window, cx| {
                match result {
                    Ok(()) => {
                        this.notice = Some(Notice::info(t!("snippets.saved").into_owned()));
                        this.close_editor(window, cx);
                    }
                    Err(error) => this.notice = Some(Notice::error(&error)),
                }
                this.reload(window, cx);
            },
        );
    }
}

impl SnippetEditor {
    /// The snippet as typed, if it has a name and a body.
    fn snippet(&self, cx: &App) -> Option<Snippet> {
        let name = self.name.read(cx).value().trim().to_owned();
        let body = self.body.read(cx).value().trim_end().to_owned();
        if name.is_empty() || body.trim().is_empty() {
            return None;
        }
        let tags = (self.tags.read(cx).value().split([',', ' ']))
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect();
        Some(Snippet {
            id: self.id,
            name,
            body,
            description: self.description.read(cx).value().trim().to_owned(),
            tags,
        })
    }
}
