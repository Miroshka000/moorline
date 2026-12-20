//! [`FakeTerminal`]: a line-based stand-in for the wezterm model. It understands enough of the
//! VT stream for UI work (SGR colours, OSC 0/2/7/8/9/52/133/777, alternate screen, the input
//! modes) but places text line by line: cursor addressing, as TUIs use it, is not emulated.

mod apply;
mod demo;
mod keys;
mod line;
mod model;
mod osc;
mod parser;
mod select;
mod sgr;
#[cfg(test)]
mod tests;

pub use demo::DEMO_LINK;

use line::LineBuf;
use moorline_api::term::{
    CursorShape, Damage, ImagePlacement, MouseReporting, SelectionMode, TermEvent, TermSize,
};
use parser::Parser;
use sgr::Pen;

/// Input modes the remote side switched on.
#[derive(Debug, Clone, Copy)]
struct Modes {
    app_cursor: bool,
    bracketed_paste: bool,
    focus_events: bool,
    mouse: MouseReporting,
    sgr_mouse: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            app_cursor: false,
            bracketed_paste: false,
            focus_events: false,
            mouse: MouseReporting::Off,
            sgr_mouse: false,
        }
    }
}

/// An OSC 133 zone in absolute line numbers.
#[derive(Debug, Clone)]
struct Zone {
    prompt_start: usize,
    output_start: Option<usize>,
    output_end: Option<usize>,
    exit_code: Option<i32>,
}

/// A selection in absolute line numbers.
#[derive(Debug, Clone, Copy)]
struct Selection {
    from: (usize, u16),
    to: (usize, u16),
    mode: SelectionMode,
}

pub struct FakeTerminal {
    size: TermSize,
    max_scrollback: usize,
    /// Scrollback and screen, oldest first: the screen is the last `rows` lines.
    lines: Vec<LineBuf>,
    /// The main screen while the alternate one is shown.
    saved_main: Option<Vec<LineBuf>>,
    cursor_col: u16,
    cursor_shape: CursorShape,
    cursor_blinking: bool,
    scroll_offset: usize,
    pen: Pen,
    parser: Parser,
    title: String,
    events: Vec<TermEvent>,
    damage: Damage,
    /// Placements with `row` as an absolute line number.
    images: Vec<ImagePlacement>,
    modes: Modes,
    selection: Option<Selection>,
    zones: Vec<Zone>,
}

impl FakeTerminal {
    /// An empty terminal.
    pub fn blank(size: TermSize, scrollback_lines: usize) -> Self {
        Self {
            size,
            max_scrollback: scrollback_lines,
            lines: vec![LineBuf::default()],
            saved_main: None,
            cursor_col: 0,
            cursor_shape: CursorShape::Block,
            cursor_blinking: true,
            scroll_offset: 0,
            pen: Pen::default(),
            parser: Parser::default(),
            title: String::new(),
            events: Vec::new(),
            damage: Damage {
                full: true,
                ..Damage::default()
            },
            images: Vec::new(),
            modes: Modes::default(),
            selection: None,
            zones: Vec::new(),
        }
    }

    fn rows(&self) -> usize {
        usize::from(self.size.rows.max(1))
    }

    /// Absolute line number of viewport row 0.
    fn top(&self) -> usize {
        self.lines
            .len()
            .saturating_sub(self.rows())
            .saturating_sub(self.scroll_offset)
    }

    fn to_row(&self, line: usize) -> i64 {
        i64::try_from(line).unwrap_or(i64::MAX) - i64::try_from(self.top()).unwrap_or(0)
    }

    /// Absolute line number of a viewport row, if that line exists.
    fn to_line(&self, row: i64) -> Option<usize> {
        let line = i64::try_from(self.top()).ok()? + row;
        usize::try_from(line).ok().filter(|&l| l < self.lines.len())
    }
}
