//! The cursor: block, underline or bar; a solid block shows the character under it in the
//! background colour, an unfocused terminal shows an outline.

use super::{GridGeometry, Overlays, RowStyle, Snapshot, shape};
use crate::cell_width::graphemes;
use gpui::{Bounds, Hsla, Pixels, ShapedLine, WindowTextSystem};
use moorline_api::term::{CellAttrs, Cursor, CursorShape, Line};

#[derive(Debug, Clone)]
pub(crate) struct PreparedCursor {
    pub bounds: Bounds<Pixels>,
    pub shape: CursorShape,
    /// Solid block (focused) rather than an outline.
    pub filled: bool,
    /// It has not reached its cell yet: it passes under the text.
    pub on_its_way: bool,
    pub color: Hsla,
    /// The character under a solid block, in the background colour.
    pub glyph: Option<ShapedLine>,
}

/// The cursor of this frame, if it shows: hidden by the app, scrolled away, in the off phase
/// of the blink or replaced by IME text.
pub(crate) fn prepare_cursor(
    snapshot: &Snapshot,
    overlays: &Overlays,
    style: &RowStyle,
    geometry: &GridGeometry,
    text_system: &WindowTextSystem,
) -> Option<PreparedCursor> {
    let Cursor {
        row,
        col,
        shape: cursor_shape,
        ..
    } = snapshot.cursor;
    let visible = cursor_shape != CursorShape::Hidden
        && (0..i64::from(geometry.rows)).contains(&row)
        && col < geometry.cols
        && (overlays.cursor_on || !overlays.focused)
        && overlays.marked_text.is_none_or(str::is_empty);
    if !visible {
        return None;
    }
    let under = snapshot
        .line_at(row)
        .and_then(|line| grapheme_at(line, col));
    let cells = under.as_ref().map_or(1, |g| g.cells);
    let filled = overlays.focused && cursor_shape == CursorShape::Block;
    let glyph = under.filter(|_| filled).map(|g| {
        let font = style.font_for(g.attrs);
        let color = style.palette.background;
        shape(text_system, &g.text, &font, color, style.font_size)
    });
    Some(PreparedCursor {
        bounds: geometry.cells_bounds(row, col, cells),
        shape: cursor_shape,
        filled,
        on_its_way: false,
        color: style.palette.cursor,
        glyph,
    })
}

/// The grapheme drawn on cell `col` of `line`.
struct CellGrapheme {
    text: String,
    cells: u16,
    attrs: CellAttrs,
}

fn grapheme_at(line: &Line, col: u16) -> Option<CellGrapheme> {
    let run = line
        .runs
        .iter()
        .find(|run| run.col <= col && col < run.col.saturating_add(run.cells))?;
    let mut at = run.col;
    graphemes(&run.text).find_map(|g| {
        let hit = (at..at.saturating_add(g.cells)).contains(&col);
        at = at.saturating_add(g.cells);
        (hit && !run.attrs.invisible && g.text != " ").then(|| CellGrapheme {
            text: g.text.to_owned(),
            cells: g.cells,
            attrs: run.attrs,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{line, run};

    #[test]
    fn the_grapheme_under_a_cell_is_found_across_wide_chars() {
        let mut bold = run(3, "漢x");
        bold.attrs.bold = true;
        let line = line(vec![run(0, "ab "), bold]);
        let wide = grapheme_at(&line, 4).unwrap();
        assert_eq!(
            (wide.text.as_str(), wide.cells, wide.attrs.bold),
            ("漢", 2, true)
        );
        assert_eq!(grapheme_at(&line, 5).unwrap().text, "x");
        assert!(grapheme_at(&line, 2).is_none(), "a space draws nothing");
        assert!(grapheme_at(&line, 9).is_none());
    }
}
