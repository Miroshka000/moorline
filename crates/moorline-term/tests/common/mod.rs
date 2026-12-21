//! Helpers shared by the integration tests.
#![allow(dead_code)]

use moorline_api::term::{StyledRun, TermSize, TerminalFactory, TerminalModel};
use moorline_term::WeztermTerminals;

pub const SIZE: TermSize = TermSize {
    cols: 80,
    rows: 24,
    cell_width_px: 8,
    cell_height_px: 16,
};

pub fn terminal() -> Box<dyn TerminalModel> {
    WeztermTerminals::new().create(SIZE, 1000)
}

pub fn sized(cols: u16, rows: u16) -> Box<dyn TerminalModel> {
    WeztermTerminals::new().create(TermSize { cols, rows, ..SIZE }, 1000)
}

/// Text of every visible row (trailing blanks are not in the runs).
pub fn screen(model: &dyn TerminalModel) -> Vec<String> {
    model
        .visible_lines()
        .iter()
        .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

/// The run covering `col` on viewport row `row`.
pub fn run_at(model: &dyn TerminalModel, row: i64, col: u16) -> StyledRun {
    let lines = model.visible_lines();
    let line = lines
        .iter()
        .find(|line| line.row == row)
        .unwrap_or_else(|| panic!("row {row} is not visible"));
    line.runs
        .iter()
        .find(|run| run.col <= col && col < run.col + run.cells)
        .cloned()
        .unwrap_or_else(|| panic!("nothing at {row}:{col} in {:?}", line.runs))
}

/// Byte offset of `needle` in `haystack`.
pub fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or_else(|| panic!("{:?} not in the stream", String::from_utf8_lossy(needle)))
}
