//! Where the cell grid sits in the element and which cell a pixel falls in.

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use moorline_api::term::{GridPoint, TermSize};

/// Smallest grid the terminal is ever resized to.
const MIN_COLS: u16 = 2;
const MIN_ROWS: u16 = 1;

/// The cell grid laid out in an element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GridGeometry {
    /// Top-left corner of cell (0, 0).
    pub origin: Point<Pixels>,
    pub cell: Size<Pixels>,
    pub cols: u16,
    pub rows: u16,
}

/// A pointer position in grid terms: the row may lie outside the viewport (dragging past an
/// edge), the column is clamped to the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellHit {
    pub row: i64,
    pub col: u16,
    /// The pointer is in the right half of the cell.
    pub right_half: bool,
}

impl GridGeometry {
    /// As many whole cells as fit in `bounds` minus `padding` on every side.
    pub(crate) fn fit(bounds: Bounds<Pixels>, padding: Pixels, cell: Size<Pixels>) -> Self {
        let inner_width = (bounds.size.width - padding * 2.0).max(Pixels::ZERO);
        let inner_height = (bounds.size.height - padding * 2.0).max(Pixels::ZERO);
        let count = |space: Pixels, step: Pixels, min: u16| -> u16 {
            if step <= Pixels::ZERO {
                return min;
            }
            let n = (space / step).floor();
            if n.is_finite() && n >= f32::from(min) {
                n.min(f32::from(u16::MAX)) as u16
            } else {
                min
            }
        };
        Self {
            origin: bounds.origin + point(padding, padding),
            cell,
            cols: count(inner_width, cell.width, MIN_COLS),
            rows: count(inner_height, cell.height, MIN_ROWS),
        }
    }

    pub(crate) fn term_size(&self) -> TermSize {
        let px_u16 = |p: Pixels| f32::from(p).round().clamp(1.0, f32::from(u16::MAX)) as u16;
        TermSize {
            cols: self.cols,
            rows: self.rows,
            cell_width_px: px_u16(self.cell.width),
            cell_height_px: px_u16(self.cell.height),
        }
    }

    pub(crate) fn hit(&self, position: Point<Pixels>) -> CellHit {
        let x = (position.x - self.origin.x) / self.cell.width;
        let y = (position.y - self.origin.y) / self.cell.height;
        let max_col = f32::from(self.cols.saturating_sub(1));
        let col_f = x.floor().clamp(0.0, max_col);
        CellHit {
            row: y.floor().clamp(-1e9, 1e9) as i64,
            col: col_f as u16,
            right_half: x - col_f >= 0.5,
        }
    }

    /// The cell under `position`, clamped into the viewport (for mouse reports).
    pub(crate) fn clamped_point(&self, position: Point<Pixels>) -> GridPoint {
        let hit = self.hit(position);
        GridPoint {
            row: hit.row.clamp(0, i64::from(self.rows.saturating_sub(1))),
            col: hit.col,
        }
    }

    pub(crate) fn row_top(&self, row: i64) -> Pixels {
        self.origin.y + self.cell.height * row as f32
    }

    pub(crate) fn col_left(&self, col: u16) -> Pixels {
        self.origin.x + self.cell.width * f32::from(col)
    }

    /// Bounds of `cells` cells from `(row, col)`.
    pub(crate) fn cells_bounds(&self, row: i64, col: u16, cells: u16) -> Bounds<Pixels> {
        Bounds::new(
            point(self.col_left(col), self.row_top(row)),
            size(self.cell.width * f32::from(cells), self.cell.height),
        )
    }

    /// The whole grid.
    pub(crate) fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(
            self.origin,
            size(
                self.cell.width * f32::from(self.cols),
                self.cell.height * f32::from(self.rows),
            ),
        )
    }

    /// Whether `position` is inside the grid (not in the padding around it).
    pub(crate) fn contains(&self, position: Point<Pixels>) -> bool {
        self.bounds().contains(&position)
    }
}

/// Padding around the grid for a density factor (in rems).
pub(crate) fn padding_for(rem: Pixels, factor: f32) -> Pixels {
    px((f32::from(rem) * factor).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry() -> GridGeometry {
        GridGeometry::fit(
            Bounds::new(point(px(10.), px(20.)), size(px(808.), px(492.))),
            px(4.),
            size(px(8.), px(16.)),
        )
    }

    #[test]
    fn fit_counts_whole_cells_inside_the_padding() {
        let g = geometry();
        assert_eq!((g.cols, g.rows), (100, 30));
        assert_eq!(g.origin, point(px(14.), px(24.)));
        let tiny = GridGeometry::fit(
            Bounds::new(point(px(0.), px(0.)), size(px(3.), px(3.))),
            px(4.),
            size(px(8.), px(16.)),
        );
        assert_eq!((tiny.cols, tiny.rows), (MIN_COLS, MIN_ROWS));
    }

    #[test]
    fn hits_clamp_columns_but_not_rows() {
        let g = geometry();
        assert_eq!(
            g.hit(point(px(14. + 8. * 3. + 5.), px(24. + 16. * 2.))),
            CellHit {
                row: 2,
                col: 3,
                right_half: true
            }
        );
        let above = g.hit(point(px(0.), px(0.)));
        assert_eq!((above.row, above.col), (-2, 0));
        assert_eq!(
            g.clamped_point(point(px(5000.), px(5000.))),
            GridPoint { row: 29, col: 99 }
        );
    }

    #[test]
    fn term_size_reports_cell_pixels() {
        let size = geometry().term_size();
        assert_eq!(
            (
                size.cols,
                size.rows,
                size.cell_width_px,
                size.cell_height_px
            ),
            (100, 30, 8, 16)
        );
    }
}
