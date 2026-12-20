//! Search in scrollback and screen: plain text or regex, with or without case. Enter goes to
//! the older match and Shift+Enter to the newer one; output arriving while the bar is open
//! searches again.

use super::TerminalView;
use super::keyboard::viewport_of;
use crate::search::SearchResults;
use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use rust_i18n::t;
use std::time::Duration;

/// Wait after typing (or output) before searching again.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);

pub(super) struct SearchBar {
    pub input: Entity<InputState>,
    pub case_sensitive: bool,
    pub regex: bool,
    pub results: SearchResults,
    /// The query the results are for.
    pub query: String,
    pending: Option<Task<()>>,
    _subscription: Subscription,
}

impl TerminalView {
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.search {
            let input = search.input.clone();
            input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let selected = self
            .model
            .lock()
            .selection_text()
            .filter(|text| !text.is_empty() && !text.contains('\n'));
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(t!("search.placeholder"));
            if let Some(text) = &selected {
                input.set_value(text.clone(), window, cx);
            }
            input
        });
        let subscription = cx.subscribe_in(&input, window, Self::on_search_input);
        input.update(cx, |input, cx| input.focus(window, cx));
        self.search = Some(SearchBar {
            input,
            case_sensitive: false,
            regex: false,
            results: SearchResults::default(),
            query: String::new(),
            pending: None,
            _subscription: subscription,
        });
        if selected.is_some() {
            self.run_search(cx);
        }
        cx.notify();
    }

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn on_search_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => self.schedule_search(window, cx),
            InputEvent::PressEnter { shift, .. } => self.step_search(!*shift, cx),
            _ => {}
        }
    }

    /// Searches again shortly (after typing, or when output changed the text).
    pub(super) fn schedule_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.pending = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            if this.update(cx, |this, cx| this.run_search(cx)).is_err() {
                tracing::debug!("terminal closed before its search ran");
            }
        }));
    }

    /// Runs the query over scrollback and screen; a new query jumps to its newest match.
    pub(super) fn run_search(&mut self, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.pending = None;
        let query = search.input.read(cx).value().to_string();
        let (found, viewport) = {
            let model = self.model.lock();
            let found = if query.is_empty() {
                Vec::new()
            } else {
                model.search(&query, search.regex, search.case_sensitive)
            };
            (found, viewport_of(model.as_ref()))
        };
        let previous = search.results.current();
        search.results = SearchResults::new(&found, viewport);
        let same_query = search.query == query;
        if same_query && let Some(previous) = previous {
            search.results.reselect(previous);
        }
        search.query = query;
        if !same_query {
            self.reveal_current_match();
        }
        cx.notify();
    }

    /// Steps to the older (`older`) or newer match and scrolls it into view.
    pub(super) fn step_search(&mut self, older: bool, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if older {
            search.results.previous();
        } else {
            search.results.next();
        }
        self.reveal_current_match();
        cx.notify();
    }

    fn reveal_current_match(&mut self) {
        let Some(current) = self.search.as_ref().and_then(|s| s.results.current()) else {
            return;
        };
        let mut model = self.model.lock();
        let viewport = viewport_of(model.as_ref());
        if !viewport.contains(current.start.0) {
            model.scroll_to(viewport.offset_showing(current.start.0));
        }
    }

    pub(super) fn toggle_search_option(&mut self, regex: bool, cx: &mut Context<Self>) {
        if let Some(search) = self.search.as_mut() {
            if regex {
                search.regex = !search.regex;
            } else {
                search.case_sensitive = !search.case_sensitive;
            }
            search.query.clear();
            self.run_search(cx);
        }
    }
}
