//! Text decorations: underlines (single, double, curly, dotted, dashed), strikethrough and
//! overline, one thickness high, positioned from the font's baseline metrics.

use super::{Baseline, Decoration, DecorationKind, GridGeometry};
use gpui::{
    Bounds, Hsla, Pixels, StrikethroughStyle, UnderlineStyle, Window, fill, point, px, size,
};
use moorline_api::term::Underline;

/// Thickness of decoration lines (and of the IME underline).
pub(crate) const LINE_THICKNESS: Pixels = px(1.);

pub(crate) fn paint_decoration(
    geometry: &GridGeometry,
    row: i64,
    decoration: &Decoration,
    baseline: Baseline,
    window: &mut Window,
) {
    let cell = geometry.cells_bounds(row, decoration.col, decoration.cells);
    let color = decoration.color;
    let line =
        |y: Pixels| Bounds::new(point(cell.left(), y), size(cell.size.width, LINE_THICKNESS));
    match decoration.kind {
        DecorationKind::Underline(kind) => {
            paint_underline(kind, line(cell.top() + baseline.underline), color, window);
        }
        DecorationKind::Strikethrough => window.paint_strikethrough(
            point(cell.left(), cell.top() + baseline.strikethrough),
            cell.size.width,
            &StrikethroughStyle {
                thickness: LINE_THICKNESS,
                color: Some(color),
            },
        ),
        DecorationKind::Overline => window.paint_quad(fill(line(cell.top()), color)),
    }
}

/// An underline of `kind` along `line` (one thickness high).
fn paint_underline(kind: Underline, line: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    match kind {
        Underline::None => {}
        Underline::Single => window.paint_quad(fill(line, color)),
        Underline::Double => {
            window.paint_quad(fill(line, color));
            let below = Bounds::new(line.origin + point(px(0.), LINE_THICKNESS * 2.0), line.size);
            window.paint_quad(fill(below, color));
        }
        Underline::Curly => window.paint_underline(
            line.origin,
            line.size.width,
            &UnderlineStyle {
                thickness: LINE_THICKNESS,
                color: Some(color),
                wavy: true,
            },
        ),
        Underline::Dotted => {
            paint_dashes(window, line, LINE_THICKNESS, LINE_THICKNESS * 2.0, color)
        }
        Underline::Dashed => {
            paint_dashes(
                window,
                line,
                LINE_THICKNESS * 3.0,
                LINE_THICKNESS * 5.0,
                color,
            );
        }
    }
}

/// Dashes `dash` long every `period` along `line`.
fn paint_dashes(
    window: &mut Window,
    line: Bounds<Pixels>,
    dash: Pixels,
    period: Pixels,
    color: Hsla,
) {
    let mut x = Pixels::ZERO;
    while x < line.size.width {
        let length = dash.min(line.size.width - x);
        let piece = Bounds::new(
            line.origin + point(x, px(0.)),
            size(length, line.size.height),
        );
        window.paint_quad(fill(piece, color));
        x += period;
    }
}
