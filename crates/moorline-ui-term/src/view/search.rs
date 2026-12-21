//! The search bar's state: open and close it, typing, stepping between matches, the case and
//! regex switches. Enter goes to the older match and Shift+Enter to the newer one. Searches
//! themselves run in the background (`search_run.rs`).

use super::TerminalView;
use super::search_run::SEARCH_DEBOUNCE;
use crate::search::{SearchQuery, SearchResults, Viewport};
use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use rust_i18n::t;

pub(super) struct SearchBar {
    pub input: Entity<InputState>,
    pub case_sensitive: bool,
    pub regex: bool,
    pub results: SearchResults,
    /// The query the results are for.
    pub results_for: Option<SearchQuery>,
    /// The search waiting for its debounce or running; dropping it stops it.
    pub pending: Option<Task<()>>,
    /// Output changed the text while a search ran: search again when it is done.
    pub stale: bool,
    _subscription: Subscription,
}

impl SearchBar {
    /// The text the shown results are for (empty before the first search).
    pub fn results_text(&self) -> &str {
        self.results_for
            .as_ref()
            .map_or("", |query| query.text.as_str())
    }

    pub fn query(&self, cx: &gpui::App) -> SearchQuery {
        SearchQuery {
            text: self.input.read(cx).value().to_string(),
            regex: self.regex,
            case_sensitive: self.case_sensitive,
        }
    }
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
            results_for: None,
            pending: None,
            stale: false,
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
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => self.start_search(SEARCH_DEBOUNCE, cx),
            InputEvent::PressEnter { shift, .. } => self.step_search(!*shift, cx),
            _ => {}
        }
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

    pub(super) fn reveal_current_match(&mut self) {
        let Some(current) = self.search.as_ref().and_then(|s| s.results.current()) else {
            return;
        };
        let mut model = self.model.lock();
        let viewport = Viewport::of(model.as_ref());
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
            self.run_search(cx);
        }
    }
}
