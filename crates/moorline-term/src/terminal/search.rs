//! Search over the scrollback and screen, one logical (soft-wrapped) line at a time, so a match
//! may span a wrap. A match's `end` is the last cell of its last character.

use super::text::for_each_line;
use super::viewport::{oldest, to_row};
use moorline_api::term::{GridPoint, SearchMatch};
use regex::{Regex, RegexBuilder};
use wezterm_term::{Line, Screen, StableRowIndex};

/// Most matches returned: a search for `e` over the whole scrollback must stay cheap to draw.
const MAX_SEARCH_MATCHES: usize = 10_000;
/// A logical line longer than this many cells is searched in pieces.
const MAX_LOGICAL_CELLS: usize = 1 << 16;
/// Compiled-size limit for a typed pattern.
const REGEX_SIZE_LIMIT: usize = 1 << 20;

pub(super) fn search(
    screen: &mut Screen,
    top: StableRowIndex,
    pattern: &str,
    regex: bool,
    case_sensitive: bool,
) -> Vec<SearchMatch> {
    let Some(re) = compile(pattern, regex, case_sensitive) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let mut logical = LogicalLine::default();
    let first = oldest(screen);
    let last = first.saturating_add(isize::try_from(screen.scrollback_rows()).unwrap_or(0));
    for_each_line(screen, first..last, |row, line| {
        logical.push(row, line);
        if !line.last_cell_was_wrapped() || logical.cells.len() > MAX_LOGICAL_CELLS {
            logical.find(&re, top, &mut found);
            logical.clear();
        }
    });
    logical.find(&re, top, &mut found);
    found
}

fn compile(pattern: &str, regex: bool, case_sensitive: bool) -> Option<Regex> {
    if pattern.is_empty() {
        return None;
    }
    let source = if regex {
        pattern.to_owned()
    } else {
        regex::escape(pattern)
    };
    let compiled = RegexBuilder::new(&source)
        .case_insensitive(!case_sensitive)
        .size_limit(REGEX_SIZE_LIMIT)
        .build();
    if compiled.is_err() {
        // The pattern itself stays out of the log: it is whatever the user typed.
        tracing::debug!("search pattern does not compile");
    }
    compiled.ok()
}

struct CellPos {
    byte: usize,
    row: StableRowIndex,
    col: usize,
    width: usize,
}

#[derive(Default)]
struct LogicalLine {
    text: String,
    cells: Vec<CellPos>,
}

impl LogicalLine {
    fn push(&mut self, row: StableRowIndex, line: &Line) {
        for cell in line.visible_cells() {
            self.cells.push(CellPos {
                byte: self.text.len(),
                row,
                col: cell.cell_index(),
                width: cell.width().max(1),
            });
            self.text.push_str(cell.str());
        }
    }

    fn clear(&mut self) {
        self.text.clear();
        self.cells.clear();
    }

    fn find(&self, re: &Regex, top: StableRowIndex, found: &mut Vec<SearchMatch>) {
        for m in re.find_iter(&self.text).filter(|m| !m.is_empty()) {
            if found.len() >= MAX_SEARCH_MATCHES {
                return;
            }
            let (first, last) = (self.cell_at(m.start()), self.cell_at(m.end() - 1));
            found.push(SearchMatch {
                start: point(first.row, first.col, top),
                end: point(last.row, last.col + last.width - 1, top),
            });
        }
    }

    /// The cell whose text contains byte `byte`.
    fn cell_at(&self, byte: usize) -> &CellPos {
        let index = self
            .cells
            .partition_point(|cell| cell.byte <= byte)
            .saturating_sub(1);
        &self.cells[index]
    }
}

fn point(row: StableRowIndex, col: usize, top: StableRowIndex) -> GridPoint {
    GridPoint {
        row: to_row(row, top),
        col: u16::try_from(col).unwrap_or(u16::MAX),
    }
}
