//! Search matches in absolute line numbers, which one is current, and stepping between them.
//! "Previous" goes up into older output, the way terminal search reads.

use super::Viewport;
use moorline_api::term::SearchMatch;

/// Most lines one match spans (a regex across soft-wrapped lines).
const MAX_MATCH_LINES: i64 = 16;

/// A match from `(line, col)` to `(line, col)`, both ends inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AbsMatch {
    pub start: (i64, u16),
    pub end: (i64, u16),
}

/// The matches of one query, oldest first.
#[derive(Debug, Default)]
pub(crate) struct SearchResults {
    matches: Vec<AbsMatch>,
    current: Option<usize>,
}

impl SearchResults {
    /// Matches as the model returned them (rows of `viewport`). The current one is the newest
    /// match at or above the bottom of the viewport.
    pub(crate) fn new(found: &[SearchMatch], viewport: Viewport) -> Self {
        let mut matches: Vec<AbsMatch> = found
            .iter()
            .map(|m| AbsMatch {
                start: (viewport.abs_line(m.start.row), m.start.col),
                end: (viewport.abs_line(m.end.row), m.end.col),
            })
            .collect();
        matches.sort_by_key(|m| m.start);
        let bottom = viewport.abs_line(i64::from(viewport.rows) - 1);
        let current = matches
            .partition_point(|m| m.start.0 <= bottom)
            .checked_sub(1)
            .or((!matches.is_empty()).then_some(0));
        Self { matches, current }
    }

    pub(crate) fn len(&self) -> usize {
        self.matches.len()
    }

    /// 1-based position of the current match.
    pub(crate) fn position(&self) -> Option<usize> {
        self.current.map(|i| i + 1)
    }

    pub(crate) fn current(&self) -> Option<AbsMatch> {
        self.current.map(|i| self.matches[i])
    }

    /// Makes `target` current again if it is still among the matches.
    pub(crate) fn reselect(&mut self, target: AbsMatch) -> bool {
        match self
            .matches
            .binary_search_by_key(&target.start, |m| m.start)
        {
            Ok(index) => {
                self.current = Some(index);
                true
            }
            Err(_) => false,
        }
    }

    /// Moves to the next older match, wrapping to the newest.
    pub(crate) fn previous(&mut self) -> Option<AbsMatch> {
        let len = self.matches.len();
        self.current = self.current.map(|i| (i + len - 1) % len);
        self.current()
    }

    /// Moves to the next newer match, wrapping to the oldest.
    pub(crate) fn next(&mut self) -> Option<AbsMatch> {
        let len = self.matches.len();
        self.current = self.current.map(|i| (i + 1) % len);
        self.current()
    }

    /// Matches that touch the viewport, with whether each is the current one.
    pub(crate) fn visible(&self, viewport: Viewport) -> Vec<(AbsMatch, bool)> {
        let top = viewport.abs_line(0);
        let bottom = viewport.abs_line(i64::from(viewport.rows) - 1);
        // Matches are sorted by start; one that starts far above the top cannot reach it.
        let first = self
            .matches
            .partition_point(|m| m.start.0 < top - MAX_MATCH_LINES);
        self.matches[first..]
            .iter()
            .enumerate()
            .take_while(|(_, m)| m.start.0 <= bottom)
            .filter(|(_, m)| m.end.0 >= top)
            .map(|(i, m)| (*m, Some(first + i) == self.current))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::term::GridPoint;

    fn found(row: i64, col: u16) -> SearchMatch {
        SearchMatch {
            start: GridPoint { row, col },
            end: GridPoint { row, col: col + 2 },
        }
    }

    fn viewport(offset: usize) -> Viewport {
        Viewport {
            scrollback_len: 100,
            scroll_offset: offset,
            rows: 10,
        }
    }

    #[test]
    fn current_starts_at_the_newest_visible_match_and_steps_both_ways() {
        // Rows relative to a viewport scrolled 20 lines up: top line is 80.
        let view = viewport(20);
        let mut results = SearchResults::new(
            &[found(5, 0), found(-50, 1), found(15, 0), found(2, 3)],
            view,
        );
        assert_eq!(results.len(), 4);
        assert_eq!(results.current().map(|m| m.start), Some((85, 0)));
        assert_eq!(results.position(), Some(3));
        assert_eq!(results.previous().map(|m| m.start), Some((82, 3)));
        assert_eq!(results.previous().map(|m| m.start), Some((30, 1)));
        assert_eq!(results.previous().map(|m| m.start), Some((95, 0)));
        assert_eq!(results.next().map(|m| m.start), Some((30, 1)));
    }

    #[test]
    fn visible_lists_only_matches_in_the_viewport() {
        let view = viewport(0);
        let results = SearchResults::new(&[found(-30, 0), found(1, 0), found(9, 4)], view);
        let visible = results.visible(view);
        assert_eq!(visible.len(), 2);
        assert_eq!(visible[0].0.start, (101, 0));
        assert_eq!(visible[1], (results.current().unwrap(), true));
        assert!(SearchResults::new(&[], view).visible(view).is_empty());
        assert_eq!(SearchResults::new(&[], view).current(), None);
    }
}
