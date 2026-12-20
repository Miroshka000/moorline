//! Viewport rows against absolute line numbers. The model counts rows from the top of the
//! viewport (negative into the scrollback), which move whenever the view scrolls; absolute
//! numbers count from the oldest scrollback line and stay put.

use moorline_api::term::TerminalModel;

/// The part of scrollback + screen the view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Viewport {
    pub scrollback_len: usize,
    /// Lines scrolled up from the live screen.
    pub scroll_offset: usize,
    pub rows: u16,
}

impl Viewport {
    /// Where `model` is scrolled now.
    pub(crate) fn of(model: &dyn TerminalModel) -> Self {
        Self {
            scrollback_len: model.scrollback_len(),
            scroll_offset: model.scroll_offset(),
            rows: model.size().rows,
        }
    }

    /// Lines of scrollback and screen together: absolute lines run from 0 to this.
    pub(crate) fn lines(&self) -> i64 {
        to_i64(self.scrollback_len) + i64::from(self.rows)
    }

    /// Absolute line number of viewport row 0.
    fn top(&self) -> i64 {
        to_i64(self.scrollback_len) - to_i64(self.scroll_offset)
    }

    pub(crate) fn abs_line(&self, row: i64) -> i64 {
        self.top() + row
    }

    pub(crate) fn row_of(&self, abs_line: i64) -> i64 {
        abs_line - self.top()
    }

    pub(crate) fn contains(&self, abs_line: i64) -> bool {
        (0..i64::from(self.rows)).contains(&self.row_of(abs_line))
    }

    /// Scroll offset that puts `abs_line` near the middle of the viewport.
    pub(crate) fn offset_showing(&self, abs_line: i64) -> usize {
        let wanted = to_i64(self.scrollback_len) - abs_line + i64::from(self.rows / 2);
        usize::try_from(wanted.clamp(0, to_i64(self.scrollback_len))).unwrap_or(0)
    }
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_absolute_lines_round_trip() {
        let view = Viewport {
            scrollback_len: 1000,
            scroll_offset: 10,
            rows: 24,
        };
        assert_eq!(view.abs_line(0), 990);
        assert_eq!(view.row_of(990), 0);
        assert_eq!(view.abs_line(-5), 985);
        assert!(view.contains(1013));
        assert!(!view.contains(1014));
        assert!(!view.contains(989));
    }

    #[test]
    fn offset_showing_centres_and_clamps() {
        let view = Viewport {
            scrollback_len: 1000,
            scroll_offset: 0,
            rows: 24,
        };
        let offset = view.offset_showing(500);
        let shown = Viewport {
            scroll_offset: offset,
            ..view
        };
        assert_eq!(shown.row_of(500), 12);
        assert_eq!(view.offset_showing(0), 1000);
        assert_eq!(view.offset_showing(1020), 0);
    }
}
