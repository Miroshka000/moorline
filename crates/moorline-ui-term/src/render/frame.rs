//! One frame of the grid: everything the element paints, built from a [`Snapshot`] of the
//! model outside its lock.

use super::{
    Baseline, GridGeometry, ImageCache, PreparedCursor, PreparedRow, RowCache, RowStyle, Snapshot,
    highlights, prepare_cursor, prepare_row, shape,
};
use crate::search::SearchResults;
use gpui::{Bounds, Hsla, Pixels, RenderImage, ShapedLine, WindowTextSystem};
use moorline_api::term::Cursor;
use std::rc::Rc;
use std::sync::Arc;

/// View state drawn over the model's content.
pub(crate) struct Overlays<'a> {
    /// The selection is a rectangle (block mode) rather than running text.
    pub block_selection: bool,
    pub search: Option<&'a SearchResults>,
    /// Focused and in the visible phase of the blink.
    pub cursor_on: bool,
    pub focused: bool,
    /// Link under the pointer while the open modifier is held: row and first/last cell.
    pub hovered_link: Option<(i64, u16, u16)>,
    /// IME composition shown at the cursor.
    pub marked_text: Option<&'a str>,
}

#[derive(Clone)]
pub(crate) struct PreparedImage {
    pub bounds: Bounds<Pixels>,
    pub texture: Arc<RenderImage>,
    pub above_text: bool,
}

/// IME composition text placed at the cursor.
#[derive(Debug, Clone)]
pub(crate) struct PreparedMarked {
    pub bounds: Bounds<Pixels>,
    pub line: ShapedLine,
}

/// Everything the element paints in one frame.
#[derive(Clone)]
pub(crate) struct PreparedFrame {
    pub geometry: GridGeometry,
    pub baseline: Baseline,
    pub background: Hsla,
    pub foreground: Hsla,
    pub rows: Vec<(i64, Rc<PreparedRow>)>,
    pub highlights: Vec<(Bounds<Pixels>, Hsla)>,
    pub cursor: Option<PreparedCursor>,
    pub images: Vec<PreparedImage>,
    pub link_underline: Option<Bounds<Pixels>>,
    pub marked: Option<PreparedMarked>,
    /// Scrollbar thumb and its colour.
    pub scrollbar: Option<(Bounds<Pixels>, Hsla)>,
}

/// Where things go in the element.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FrameLayout {
    pub geometry: GridGeometry,
    pub baseline: Baseline,
    pub scrollbar_thumb: Option<Bounds<Pixels>>,
}

/// Inputs of [`build_frame`] that live in the view.
pub(crate) struct FrameCaches<'a> {
    pub rows: &'a mut RowCache,
    pub images: &'a mut ImageCache,
}

pub(crate) fn build_frame(
    snapshot: &Snapshot,
    overlays: &Overlays,
    style: &RowStyle,
    layout: FrameLayout,
    caches: FrameCaches,
    text_system: &WindowTextSystem,
) -> PreparedFrame {
    let geometry = layout.geometry;
    let rows = prepared_rows(snapshot, style, &geometry, caches.rows, text_system);
    PreparedFrame {
        geometry,
        baseline: layout.baseline,
        background: style.palette.background,
        foreground: style.palette.foreground,
        rows,
        highlights: highlights(snapshot, overlays, &style.palette, &geometry),
        cursor: prepare_cursor(snapshot, overlays, style, &geometry, text_system),
        images: images(snapshot, &geometry, caches.images),
        link_underline: overlays.hovered_link.map(|(row, start, end)| {
            underline_bounds(&geometry, row, start, end.saturating_sub(start) + 1)
        }),
        marked: overlays
            .marked_text
            .filter(|text| !text.is_empty())
            .and_then(|text| marked(snapshot, text, style, &geometry, text_system)),
        scrollbar: layout
            .scrollbar_thumb
            .map(|thumb| (thumb, style.palette.scrollbar)),
    }
}

/// The visible rows, shaped again only where their runs changed.
fn prepared_rows(
    snapshot: &Snapshot,
    style: &RowStyle,
    geometry: &GridGeometry,
    cache: &mut RowCache,
    text_system: &WindowTextSystem,
) -> Vec<(i64, Rc<PreparedRow>)> {
    cache.begin_frame(style);
    let rows = snapshot
        .lines
        .iter()
        .filter(|line| (0..i64::from(geometry.rows)).contains(&line.row))
        .map(|line| {
            let row = cache.get_or_build(&line.runs, || prepare_row(line, style, text_system));
            (line.row, row)
        })
        .collect();
    cache.end_frame();
    rows
}

fn images(
    snapshot: &Snapshot,
    geometry: &GridGeometry,
    cache: &mut ImageCache,
) -> Vec<PreparedImage> {
    let rows = i64::from(geometry.rows);
    snapshot
        .images
        .iter()
        .filter(|p| p.row < rows && p.row + i64::from(p.rows) > 0)
        .filter_map(|p| {
            Some(PreparedImage {
                bounds: Bounds::new(
                    gpui::point(geometry.col_left(p.col), geometry.row_top(p.row)),
                    gpui::size(
                        geometry.cell.width * f32::from(p.cols),
                        geometry.cell.height * f32::from(p.rows),
                    ),
                ),
                texture: cache.texture(p)?,
                above_text: p.z_index >= 0,
            })
        })
        .collect()
}

/// A thin line under `cells` cells from `(row, col)`.
fn underline_bounds(geometry: &GridGeometry, row: i64, col: u16, cells: u16) -> Bounds<Pixels> {
    let cell = geometry.cells_bounds(row, col, cells);
    let thickness = gpui::px(1.);
    Bounds::new(
        gpui::point(cell.left(), cell.bottom() - thickness * 2.0),
        gpui::size(cell.size.width, thickness),
    )
}

fn marked(
    snapshot: &Snapshot,
    text: &str,
    style: &RowStyle,
    geometry: &GridGeometry,
    text_system: &WindowTextSystem,
) -> Option<PreparedMarked> {
    let Cursor { row, col, .. } = snapshot.cursor;
    if !(0..i64::from(geometry.rows)).contains(&row) {
        return None;
    }
    let line = shape(
        text_system,
        text,
        &style.font,
        style.palette.foreground,
        style.font_size,
    );
    let origin = geometry
        .cells_bounds(row, col.min(geometry.cols.saturating_sub(1)), 1)
        .origin;
    Some(PreparedMarked {
        bounds: Bounds::new(origin, gpui::size(line.width, geometry.cell.height)),
        line,
    })
}
