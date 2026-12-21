//! Selection in stable rows, so it stays on its text while output scrolls. Both ends are
//! included; `Word` and `Line` grow the ends to whole words or logical lines.

use super::text::{Point, block_text, cell_at, logical_rows, text_between, with_line};
use super::viewport::{oldest, to_row};
use moorline_api::term::{GridPoint, SelectionMode};
use wezterm_term::{Line, Screen, StableRowIndex};

/// Characters that make up a word for double-click selection (kitty's default set): paths,
/// hosts, addresses and `user@host` select whole.
const WORD_PUNCTUATION: &str = "@-./_~?&=%+#";
/// Most cells a double-click word grows by on each side.
const MAX_WORD_CELLS: usize = 4096;

#[derive(Debug, Clone, Copy)]
pub(super) struct Selection {
    from: Point,
    to: Point,
    mode: SelectionMode,
}

impl Selection {
    pub(super) fn new(from: Point, to: Point, mode: SelectionMode) -> Self {
        let (from, to) = if mode == SelectionMode::Block || from <= to {
            (from, to)
        } else {
            (to, from)
        };
        Self { from, to, mode }
    }

    /// First and last selected cell after growing, or `None` once its lines are gone.
    pub(super) fn bounds(&self, screen: &mut Screen) -> Option<(Point, Point)> {
        let lowest = self.from.row.min(self.to.row);
        if lowest < oldest(screen) {
            return None;
        }
        Some(match self.mode {
            SelectionMode::Simple => (self.from, self.to),
            SelectionMode::Block => (
                Point {
                    row: lowest,
                    col: self.from.col.min(self.to.col),
                },
                Point {
                    row: self.from.row.max(self.to.row),
                    col: self.from.col.max(self.to.col),
                },
            ),
            SelectionMode::Word => (word_start(screen, self.from), word_end(screen, self.to)),
            SelectionMode::Line => line_bounds(screen, self.from, self.to),
        })
    }

    pub(super) fn text(&self, screen: &mut Screen) -> Option<String> {
        let (start, end) = self.bounds(screen)?;
        Some(if self.mode == SelectionMode::Block {
            block_text(
                screen,
                start.row..end.row.saturating_add(1),
                (start.col, end.col),
            )
        } else {
            text_between(screen, start, end)
        })
    }

    /// [`Self::bounds`] in viewport rows (stable row `top` is row 0), columns on screen.
    pub(super) fn grid_bounds(
        &self,
        screen: &mut Screen,
        top: StableRowIndex,
    ) -> Option<(GridPoint, GridPoint)> {
        let (start, end) = self.bounds(screen)?;
        let last_col = screen.physical_cols.saturating_sub(1);
        let grid = |point: Point| GridPoint {
            row: to_row(point.row, top),
            col: u16::try_from(point.col.min(last_col)).unwrap_or(u16::MAX),
        };
        Some((grid(start), grid(end)))
    }
}

fn line_bounds(screen: &mut Screen, from: Point, to: Point) -> (Point, Point) {
    let start = logical_rows(screen, from.row).start;
    let end = logical_rows(screen, to.row).end - 1;
    (
        Point { row: start, col: 0 },
        Point {
            row: end,
            col: usize::MAX,
        },
    )
}

fn is_word(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_alphanumeric() || WORD_PUNCTUATION.contains(c))
        && !text.is_empty()
}

fn word_at(screen: &mut Screen, point: Point) -> bool {
    with_line(screen, point.row, |line| {
        cell_at(line, point.col).is_some_and(|cell| is_word(cell.str()))
    })
    .unwrap_or(false)
}

/// Moves left over word cells, across soft wraps. A point outside a word stays.
fn word_start(screen: &mut Screen, point: Point) -> Point {
    grow_word(screen, point, previous_cell)
}

fn word_end(screen: &mut Screen, point: Point) -> Point {
    grow_word(screen, point, next_cell)
}

/// Follows `step` while the cells belong to the word, at most `MAX_WORD_CELLS` cells: a
/// megabyte of base64 is one "word" too.
fn grow_word(
    screen: &mut Screen,
    point: Point,
    step: fn(&mut Screen, Point) -> Option<Point>,
) -> Point {
    if !word_at(screen, point) {
        return point;
    }
    let mut edge = point;
    for _ in 0..MAX_WORD_CELLS {
        match step(screen, edge) {
            Some(next) if word_at(screen, next) => edge = next,
            _ => break,
        }
    }
    edge
}

/// The cell before `point`: on its row, or the last cell of the row that wraps into it.
fn previous_cell(screen: &mut Screen, point: Point) -> Option<Point> {
    let index = cell_index_at(screen, point)?;
    if index > 0 {
        let before = Point {
            row: point.row,
            col: index - 1,
        };
        let col = cell_index_at(screen, before)?;
        return Some(Point { col, ..before });
    }
    let row = point.row - 1;
    let col = with_line(screen, row, |line| {
        if line.last_cell_was_wrapped() {
            last_cell(line)
        } else {
            None
        }
    })
    .flatten()?;
    Some(Point { row, col })
}

/// Column where the cell covering `point` starts.
fn cell_index_at(screen: &mut Screen, point: Point) -> Option<usize> {
    with_line(screen, point.row, |line| {
        cell_at(line, point.col).map(|cell| cell.cell_index())
    })
    .flatten()
}

/// The cell after `point`: on its row, or the first cell of the row it wraps into.
fn next_cell(screen: &mut Screen, point: Point) -> Option<Point> {
    with_line(screen, point.row, |line| {
        let cell = cell_at(line, point.col)?;
        let next = cell.cell_index() + cell.width().max(1);
        if cell_at(line, next).is_some() {
            return Some(Point {
                row: point.row,
                col: next,
            });
        }
        line.last_cell_was_wrapped().then_some(Point {
            row: point.row.saturating_add(1),
            col: 0,
        })
    })?
}

fn last_cell(line: &Line) -> Option<usize> {
    line.visible_cells().last().map(|cell| cell.cell_index())
}
