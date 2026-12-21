//! Finding a snippet: the search field and which snippets match it.

use super::view::SnippetsPanel;
use gpui::{AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use moorline_api::model::Snippet;
use rust_i18n::t;

impl SnippetsPanel {
    /// Applies the search text, keeping the selected snippet selected if it still matches.
    pub(super) fn filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected().map(|snippet| snippet.id);
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut visible: Vec<usize> = (0..self.snippets.len())
            .filter(|index| matches_query(&self.snippets[*index], &query))
            .collect();
        visible.sort_by_key(|index| {
            let snippet = &self.snippets[*index];
            (!self.is_pinned(snippet.id), snippet.name.to_lowercase())
        });
        self.visible = visible;
        self.confirm_delete = None;
        self.cursor = selected
            .and_then(|id| self.visible.iter().position(|i| self.snippets[*i].id == id))
            .or_else(|| (!self.visible.is_empty()).then_some(0));
        self.rebuild_variables(window, cx);
        cx.notify();
    }
}

/// The search field; typing in it filters the list.
pub(super) fn search_box(
    window: &mut Window,
    cx: &mut Context<SnippetsPanel>,
) -> (Entity<InputState>, Subscription) {
    let placeholder = t!("snippets.search").into_owned();
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let subscription = cx.subscribe_in(
        &search,
        window,
        |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(window, cx);
            }
        },
    );
    (search, subscription)
}

fn matches_query(snippet: &Snippet, query: &str) -> bool {
    query.is_empty()
        || snippet.name.to_lowercase().contains(query)
        || snippet.description.to_lowercase().contains(query)
        || snippet.body.to_lowercase().contains(query)
        || snippet
            .tags
            .iter()
            .any(|tag| tag.to_lowercase().contains(query))
}
