//! Reading text out of wezterm lines: cells by column, ranges in stable rows, soft-wrapped
//! (logical) lines. Soft wraps join without a newline; every hard line loses trailing blanks.

use std::ops::Range;
use std::sync::Arc;
use wezterm_term::{CellRef, Line, Screen, StableRowIndex};

/// Most rows a logical line is followed across soft wraps, so one enormous wrapped line does
/// not turn every click into a walk over the whole scrollback.
const MAX_LOGICAL_ROWS: isize = 4096;

/// A cell in stable coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Point {
    pub(super) row: StableRowIndex,
    pub(super) col: usize,
}

/// Physical indices of the stable `rows` that still exist.
pub(super) fn phys_range(screen: &Screen, rows: Range<StableRowIndex>) -> Option<Range<usize>> {
    let oldest = screen.phys_to_stable_row_index(0);
    let index = |row: StableRowIndex| usize::try_from(row.max(oldest) - oldest).unwrap_or(0);
    let start = index(rows.start);
    let end = index(rows.end).min(screen.scrollback_rows());
    (start < end).then_some(start..end)
}

/// Calls `f` with each existing line of the stable `rows` and its row number.
///
/// Takes `&mut Screen` only to reach `with_phys_lines_mut`: wezterm's `with_phys_lines`
/// (e832d45) slices the wrapped half of its ring buffer at the wrong offset, so after
/// scrolling or line inserts it panics or hands out the wrong lines.
pub(super) fn for_each_line(
    screen: &mut Screen,
    rows: Range<StableRowIndex>,
    mut f: impl FnMut(StableRowIndex, &Line),
) {
    let Some(phys) = phys_range(screen, rows) else {
        return;
    };
    let first = screen.phys_to_stable_row_index(phys.start);
    screen.with_phys_lines_mut(phys, |lines| {
        for (row, line) in (first..).zip(lines.iter()) {
            f(row, line);
        }
    });
}

/// `f` applied to the line at stable `row`, if it exists.
pub(super) fn with_line<R>(
    screen: &mut Screen,
    row: StableRowIndex,
    f: impl FnOnce(&Line) -> R,
) -> Option<R> {
    let mut f = Some(f);
    let mut result = None;
    for_each_line(screen, row..row.saturating_add(1), |_, line| {
        result = f.take().map(|f| f(line));
    });
    result
}

/// The cell covering column `col` (a wide character covers two).
pub(super) fn cell_at(line: &Line, col: usize) -> Option<CellRef<'_>> {
    line.visible_cells()
        .take_while(|cell| cell.cell_index() <= col)
        .find(|cell| col < cell.cell_index() + cell.width().max(1))
}

/// The OSC 8 target of the cell at `point`.
pub(super) fn hyperlink_at(screen: &mut Screen, point: Point) -> Option<Arc<str>> {
    with_line(screen, point.row, |line| {
        let cell = cell_at(line, point.col)?;
        let link = cell.attrs().hyperlink()?;
        Some(Arc::from(link.uri()))
    })
    .flatten()
}

/// Text from `start` to `end`, both included: rows joined by `\n`, soft wraps without one.
pub(super) fn text_between(screen: &mut Screen, start: Point, end: Point) -> String {
    let mut text = String::new();
    let mut joins_next = None;
    for_each_line(screen, start.row..end.row.saturating_add(1), |row, line| {
        if joins_next == Some(false) {
            trim_trailing_blanks(&mut text);
            text.push('\n');
        }
        let from = if row == start.row { start.col } else { 0 };
        let to = if row == end.row { end.col } else { usize::MAX };
        push_cells(line, from, to, &mut text);
        joins_next = Some(line.last_cell_was_wrapped());
    });
    trim_trailing_blanks(&mut text);
    text
}

/// Columns `cols` of every row in `rows`, one line each.
pub(super) fn block_text(
    screen: &mut Screen,
    rows: Range<StableRowIndex>,
    cols: (usize, usize),
) -> String {
    let mut lines = Vec::new();
    for_each_line(screen, rows, |_, line| {
        let mut text = String::new();
        push_cells(line, cols.0, cols.1, &mut text);
        trim_trailing_blanks(&mut text);
        lines.push(text);
    });
    lines.join("\n")
}

/// Stable rows of the logical line that contains `row`.
pub(super) fn logical_rows(screen: &mut Screen, row: StableRowIndex) -> Range<StableRowIndex> {
    let mut wrapped = |row| with_line(screen, row, Line::last_cell_was_wrapped).unwrap_or(false);
    let mut start = row;
    while start > row.saturating_sub(MAX_LOGICAL_ROWS) && wrapped(start - 1) {
        start -= 1;
    }
    let mut end = row;
    while end < row.saturating_add(MAX_LOGICAL_ROWS) && wrapped(end) {
        end += 1;
    }
    start..end.saturating_add(1)
}

/// Appends the cells of `line` that cover columns `from..=to`.
pub(super) fn push_cells(line: &Line, from: usize, to: usize, out: &mut String) {
    for cell in line.visible_cells() {
        if cell.cell_index() > to {
            break;
        }
        if cell.cell_index() + cell.width().max(1) > from {
            out.push_str(cell.str());
        }
    }
}

fn trim_trailing_blanks(text: &mut String) {
    let kept = text.trim_end_matches(' ').len();
    text.truncate(kept);
}
