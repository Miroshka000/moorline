//! A wezterm line as `StyledRun`s: neighbouring cells of one style become one run, so the view
//! shapes a run as one piece of text (ligatures need that). Trailing blanks that would not show
//! are left out.

use super::colors::Palette;
use super::text::for_each_line;
use super::viewport::{to_row, to_stable};
use moorline_api::term::{CellAttrs, Line as ViewLine, StyledRun, TermColor, Underline};
use std::collections::HashMap;
use std::sync::Arc;
use wezterm_term::{Blink, CellAttributes, Hyperlink, Intensity, Line, StableRowIndex, Terminal};

/// How lines become runs at the moment.
struct RunStyle<'a> {
    palette: &'a Palette,
    /// DECSCNM: the whole screen in reverse video.
    reverse: bool,
    /// Screen width: cells past it are not shown, reverse-video lines are padded to it.
    cols: usize,
}

/// One `Arc<str>` per OSC 8 link while a frame is built.
#[derive(Default)]
struct Links(HashMap<usize, Arc<str>>);

/// The viewport rows from stable row `top` down, as the view draws them.
pub(super) fn visible_lines(
    term: &mut Terminal,
    top: StableRowIndex,
    palette: &Palette,
) -> Vec<ViewLine> {
    let reverse = term.get_reverse_video();
    let screen = term.screen_mut();
    let rows = screen.physical_rows;
    let style = RunStyle {
        palette,
        reverse,
        cols: screen.physical_cols,
    };
    let mut links = Links::default();
    let mut lines = Vec::with_capacity(rows);
    let bottom = to_stable(i64::try_from(rows).unwrap_or(i64::MAX), top);
    for_each_line(screen, top..bottom, |row, line| {
        lines.push(ViewLine {
            row: to_row(row, top),
            runs: line_runs(line, &style, &mut links),
            wrapped: line.last_cell_was_wrapped(),
        });
    });
    lines
}

impl Links {
    fn get(&mut self, link: &Arc<Hyperlink>) -> Arc<str> {
        let key = Arc::as_ptr(link).addr();
        Arc::clone(self.0.entry(key).or_insert_with(|| Arc::from(link.uri())))
    }
}

#[derive(PartialEq)]
struct CellStyle {
    fg: TermColor,
    bg: TermColor,
    underline_color: Option<TermColor>,
    attrs: CellAttrs,
    hyperlink: Option<Arc<str>>,
}

fn line_runs(line: &Line, style: &RunStyle, links: &mut Links) -> Vec<StyledRun> {
    let mut runs = Vec::new();
    for cell in line.visible_cells() {
        if cell.cell_index() >= style.cols {
            break;
        }
        let cell_style = cell_style(cell.attrs(), style, links);
        push_cell(
            &mut runs,
            cell.cell_index(),
            cell.str(),
            cell.width(),
            cell_style,
        );
    }
    if style.reverse {
        pad_to_edge(&mut runs, style);
    }
    trim_trailing_blanks(&mut runs);
    runs
}

fn cell_style(attrs: &CellAttributes, style: &RunStyle, links: &mut Links) -> CellStyle {
    CellStyle {
        fg: style.palette.color(attrs.foreground()),
        bg: style.palette.color(attrs.background()),
        underline_color: style.palette.underline(attrs.underline_color()),
        attrs: cell_attrs(attrs, style.reverse),
        hyperlink: attrs.hyperlink().map(|link| links.get(link)),
    }
}

fn cell_attrs(attrs: &CellAttributes, reverse: bool) -> CellAttrs {
    CellAttrs {
        bold: attrs.intensity() == Intensity::Bold,
        dim: attrs.intensity() == Intensity::Half,
        italic: attrs.italic(),
        underline: underline(attrs.underline()),
        blink: attrs.blink() != Blink::None,
        inverse: attrs.reverse() != reverse,
        invisible: attrs.invisible(),
        strikethrough: attrs.strikethrough(),
        overline: attrs.overline(),
    }
}

fn underline(value: wezterm_term::Underline) -> Underline {
    match value {
        wezterm_term::Underline::None => Underline::None,
        wezterm_term::Underline::Single => Underline::Single,
        wezterm_term::Underline::Double => Underline::Double,
        wezterm_term::Underline::Curly => Underline::Curly,
        wezterm_term::Underline::Dotted => Underline::Dotted,
        wezterm_term::Underline::Dashed => Underline::Dashed,
    }
}

fn push_cell(runs: &mut Vec<StyledRun>, col: usize, text: &str, width: usize, style: CellStyle) {
    let col = u16::try_from(col).unwrap_or(u16::MAX);
    let width = u16::try_from(width.max(1)).unwrap_or(u16::MAX);
    if let Some(last) = runs.last_mut()
        && last.col.saturating_add(last.cells) == col
        && same_style(last, &style)
    {
        last.text.push_str(text);
        last.cells = last.cells.saturating_add(width);
        return;
    }
    runs.push(StyledRun {
        col,
        text: text.to_owned(),
        cells: width,
        fg: style.fg,
        bg: style.bg,
        underline_color: style.underline_color,
        attrs: style.attrs,
        hyperlink: style.hyperlink,
    });
}

fn same_style(run: &StyledRun, style: &CellStyle) -> bool {
    run.fg == style.fg
        && run.bg == style.bg
        && run.underline_color == style.underline_color
        && run.attrs == style.attrs
        && run.hyperlink == style.hyperlink
}

/// In reverse video the blank part of a line is inverted too, so it has to exist.
fn pad_to_edge(runs: &mut Vec<StyledRun>, style: &RunStyle) {
    let end = runs
        .last()
        .map_or(0, |run| usize::from(run.col) + usize::from(run.cells));
    let blank = || CellStyle {
        fg: TermColor::Default,
        bg: TermColor::Default,
        underline_color: None,
        attrs: cell_attrs(&CellAttributes::default(), true),
        hyperlink: None,
    };
    for col in end..style.cols {
        push_cell(runs, col, " ", 1, blank());
    }
}

fn trim_trailing_blanks(runs: &mut Vec<StyledRun>) {
    while let Some(last) = runs.last_mut() {
        if !blank_is_invisible(last) {
            return;
        }
        let kept = last.text.trim_end_matches(' ').len();
        if kept == 0 {
            runs.pop();
            continue;
        }
        // Every trimmed space is one byte and one cell.
        let dropped = u16::try_from(last.text.len() - kept).unwrap_or(u16::MAX);
        last.text.truncate(kept);
        last.cells = last.cells.saturating_sub(dropped);
        return;
    }
}

fn blank_is_invisible(run: &StyledRun) -> bool {
    run.bg == TermColor::Default
        && !run.attrs.inverse
        && run.attrs.underline == Underline::None
        && !run.attrs.strikethrough
        && !run.attrs.overline
}
