//! Search matches and the selection drawn over the cells.

use super::{GridGeometry, Overlays, Snapshot, TermPalette};
use gpui::{Bounds, Hsla, Pixels};

/// Search matches and the selection as rectangles over the cells.
pub(crate) fn highlights(
    snapshot: &Snapshot,
    overlays: &Overlays,
    palette: &TermPalette,
    geometry: &GridGeometry,
) -> Vec<(Bounds<Pixels>, Hsla)> {
    let mut out = Vec::new();
    if let Some(search) = overlays.search {
        for (found, current) in search.visible(snapshot.viewport) {
            let color = if current {
                palette.search_current
            } else {
                palette.search_match
            };
            let start = (snapshot.viewport.row_of(found.start.0), found.start.1);
            let end = (snapshot.viewport.row_of(found.end.0), found.end.1);
            range_rects(geometry, start, end, false, color, &mut out);
        }
    }
    if let Some((from, to)) = snapshot.selection {
        range_rects(
            geometry,
            (from.row, from.col),
            (to.row, to.col),
            overlays.block_selection,
            palette.selection,
            &mut out,
        );
    }
    out
}

/// Cells from `start` to `end` (inclusive) as rectangles per row: running text, or a block.
fn range_rects(
    geometry: &GridGeometry,
    start: (i64, u16),
    end: (i64, u16),
    block: bool,
    color: Hsla,
    out: &mut Vec<(Bounds<Pixels>, Hsla)>,
) {
    let (start, end) = if block || start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let last_col = geometry.cols.saturating_sub(1);
    let (top, bottom) = (start.0.min(end.0), start.0.max(end.0));
    for row in top.max(0)..=bottom.min(i64::from(geometry.rows) - 1) {
        let (from, to) = if block {
            (start.1.min(end.1), start.1.max(end.1))
        } else {
            (
                if row == start.0 { start.1 } else { 0 },
                if row == end.0 { end.1 } else { last_col },
            )
        };
        let (from, to) = (from.min(last_col), to.min(last_col));
        if from <= to {
            out.push((geometry.cells_bounds(row, from, to - from + 1), color));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    fn geometry() -> GridGeometry {
        GridGeometry {
            origin: point(px(0.), px(0.)),
            cell: size(px(10.), px(20.)),
            cols: 10,
            rows: 5,
        }
    }

    fn cells_of(rects: &[(Bounds<Pixels>, Hsla)]) -> Vec<(i64, u16, u16)> {
        rects
            .iter()
            .map(|(b, _)| {
                (
                    (f32::from(b.top()) / 20.) as i64,
                    (f32::from(b.left()) / 10.) as u16,
                    (f32::from(b.size.width) / 10.) as u16,
                )
            })
            .collect()
    }

    #[test]
    fn running_selection_covers_whole_middle_rows() {
        let mut out = Vec::new();
        range_rects(&geometry(), (3, 6), (1, 4), false, gpui::red(), &mut out);
        assert_eq!(cells_of(&out), vec![(1, 4, 6), (2, 0, 10), (3, 0, 7)]);
    }

    #[test]
    fn block_selection_is_a_rectangle_clipped_to_the_viewport() {
        let mut out = Vec::new();
        range_rects(&geometry(), (-3, 7), (1, 2), true, gpui::red(), &mut out);
        assert_eq!(cells_of(&out), vec![(0, 2, 6), (1, 2, 6)]);
    }
}
