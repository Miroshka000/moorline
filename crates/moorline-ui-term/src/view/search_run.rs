//! Running the search bar's query in the background (`crate::search::scan`) and showing what
//! it found. Output arriving while the bar is open searches again once the running search is
//! done.

use super::TerminalView;
use crate::search::{AbsMatch, SearchQuery, SearchResults, Viewport, scan};
use gpui::Context;
use std::time::{Duration, Instant};

/// Wait after typing (or output) before searching again.
pub(super) const SEARCH_DEBOUNCE: Duration = Duration::from_millis(120);

impl TerminalView {
    /// Output changed the text: search again, after the search that is running.
    pub(super) fn search_output_changed(&mut self, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if search.pending.is_some() {
            search.stale = true;
        } else {
            self.start_search(SEARCH_DEBOUNCE, cx);
        }
    }

    /// Searches right away, dropping a search that is still running.
    pub(super) fn run_search(&mut self, cx: &mut Context<Self>) {
        self.start_search(Duration::ZERO, cx);
    }

    /// Searches for the bar's query after `delay`, in the background; a new search replaces
    /// one that has not finished.
    pub(super) fn start_search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.stale = false;
        let query = search.query(cx);
        let model = self.model.clone();
        search.pending = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let started = Instant::now();
            let found = cx
                .background_executor()
                .spawn(scan(model, query.clone()))
                .await;
            let took = started.elapsed();
            let done = this.update(cx, |this, cx| this.search_done(query, found, took, cx));
            if done.is_err() {
                tracing::debug!("terminal closed before its search finished");
            }
        }));
    }

    /// Shows what a search found; a new query jumps to its newest match, the same query keeps
    /// the current one. Output that came meanwhile searches again, no sooner than the last
    /// search took, so a busy shell cannot keep a core searching.
    fn search_done(
        &mut self,
        query: SearchQuery,
        found: Vec<AbsMatch>,
        took: Duration,
        cx: &mut Context<Self>,
    ) {
        let viewport = Viewport::of(self.model.lock().as_ref());
        let Some(search) = self.search.as_mut() else {
            return;
        };
        search.pending = None;
        let previous = search.results.current();
        search.results = SearchResults::new(found, viewport);
        let same_query = search.results_for.as_ref() == Some(&query);
        if same_query && let Some(previous) = previous {
            search.results.reselect(previous);
        }
        search.results_for = Some(query);
        let again = search.stale;
        if !same_query {
            self.reveal_current_match();
        }
        if again {
            self.start_search(SEARCH_DEBOUNCE.max(took), cx);
        }
        cx.notify();
    }
}
