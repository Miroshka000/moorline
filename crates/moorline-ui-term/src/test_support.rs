//! Builders for unit tests.

use crate::cell_width::graphemes;
use moorline_api::term::{CellAttrs, Line, StyledRun, TermColor};

/// A run of default-coloured `text` from `col`.
pub(crate) fn run(col: u16, text: &str) -> StyledRun {
    let cells: usize = graphemes(text).map(|g| usize::from(g.cells)).sum();
    StyledRun {
        col,
        text: text.to_owned(),
        cells: u16::try_from(cells).unwrap_or(u16::MAX),
        fg: TermColor::Default,
        bg: TermColor::Default,
        underline_color: None,
        attrs: CellAttrs::default(),
        hyperlink: None,
    }
}

/// A line of `runs` at viewport row 0.
pub(crate) fn line(runs: Vec<StyledRun>) -> Line {
    Line {
        row: 0,
        runs,
        wrapped: false,
    }
}
