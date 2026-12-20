//! One grid row turned into what gets painted: background spans, shaped text placed on cells
//! and decorations. Depends only on the row's runs and the [`RowStyle`], so it is cached.

use super::{RowStyle, RunColors, Segment, TermPalette, split_text};
use gpui::{Font, Hsla, Pixels, ShapedLine, SharedString, TextRun, WindowTextSystem};
use moorline_api::term::{Line, StyledRun, Underline};

/// Shaped text off its cells by more than this share of a cell is placed grapheme by grapheme.
const WIDTH_TOLERANCE: f32 = 0.25;

/// Cells filled with a colour other than the terminal background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CellFill {
    pub col: u16,
    pub cells: u16,
    pub color: Hsla,
}

/// Shaped text whose first glyph sits on cell `col`.
#[derive(Debug, Clone)]
pub(crate) struct PlacedText {
    pub col: u16,
    pub line: ShapedLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecorationKind {
    Underline(Underline),
    Strikethrough,
    Overline,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Decoration {
    pub col: u16,
    pub cells: u16,
    pub kind: DecorationKind,
    pub color: Hsla,
}

/// A row ready to paint.
#[derive(Debug, Clone, Default)]
pub(crate) struct PreparedRow {
    pub fills: Vec<CellFill>,
    pub texts: Vec<PlacedText>,
    pub decorations: Vec<Decoration>,
}

/// Builds the paint data of `line`.
pub(crate) fn prepare_row(
    line: &Line,
    style: &RowStyle,
    text_system: &WindowTextSystem,
) -> PreparedRow {
    let mut row = PreparedRow::default();
    for run in &line.runs {
        let colors = RunColors::resolve(run, &style.palette);
        if let Some(color) = colors.background {
            push_fill(&mut row.fills, run.col, run.cells, color);
        }
        if run.attrs.invisible {
            continue;
        }
        let font = style.font_for(run.attrs);
        for segment in split_text(run.col, &run.text) {
            if !segment.is_blank() {
                place_text(
                    &mut row.texts,
                    &segment,
                    &font,
                    colors.foreground,
                    style,
                    text_system,
                );
            }
        }
        push_decorations(&mut row.decorations, run, colors.foreground, &style.palette);
    }
    row
}

fn push_fill(fills: &mut Vec<CellFill>, col: u16, cells: u16, color: Hsla) {
    if let Some(last) = fills.last_mut()
        && last.color == color
        && last.col + last.cells == col
    {
        last.cells += cells;
        return;
    }
    fills.push(CellFill { col, cells, color });
}

fn place_text(
    texts: &mut Vec<PlacedText>,
    segment: &Segment,
    font: &Font,
    color: Hsla,
    style: &RowStyle,
    text_system: &WindowTextSystem,
) {
    let line = shape(text_system, &segment.text, font, color, style.font_size);
    let expected = f32::from(style.cell_width) * f32::from(segment.cells);
    let off_grid =
        (f32::from(line.width) - expected).abs() > f32::from(style.cell_width) * WIDTH_TOLERANCE;
    if off_grid && segment.text.chars().nth(1).is_some() {
        for single in segment.per_grapheme().iter().filter(|s| !s.is_blank()) {
            let line = shape(text_system, &single.text, font, color, style.font_size);
            texts.push(PlacedText {
                col: single.col,
                line,
            });
        }
        return;
    }
    texts.push(PlacedText {
        col: segment.col,
        line,
    });
}

/// Shapes `text` as one run, which is what lets font ligatures form.
pub(crate) fn shape(
    text_system: &WindowTextSystem,
    text: &str,
    font: &Font,
    color: Hsla,
    font_size: Pixels,
) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    text_system.shape_line(SharedString::from(text.to_owned()), font_size, &[run], None)
}

fn push_decorations(out: &mut Vec<Decoration>, run: &StyledRun, fg: Hsla, palette: &TermPalette) {
    let attrs = run.attrs;
    let mut push = |kind, color| {
        out.push(Decoration {
            col: run.col,
            cells: run.cells,
            kind,
            color,
        })
    };
    if attrs.underline != Underline::None {
        let color = run.underline_color.map_or(fg, |c| palette.color(c, fg));
        push(DecorationKind::Underline(attrs.underline), color);
    }
    if attrs.strikethrough {
        push(DecorationKind::Strikethrough, fg);
    }
    if attrs.overline {
        push(DecorationKind::Overline, fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_fills_of_one_colour_merge() {
        let mut fills = Vec::new();
        let red = gpui::red();
        push_fill(&mut fills, 0, 2, red);
        push_fill(&mut fills, 2, 3, red);
        push_fill(&mut fills, 6, 1, red);
        assert_eq!(
            fills,
            vec![
                CellFill {
                    col: 0,
                    cells: 5,
                    color: red
                },
                CellFill {
                    col: 6,
                    cells: 1,
                    color: red
                }
            ]
        );
    }
}
