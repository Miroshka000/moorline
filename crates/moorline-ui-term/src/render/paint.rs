//! Painting a [`PreparedFrame`], bottom to top: cell backgrounds, images below text, search and
//! selection highlights, text and its decorations, images above text, the hovered link, the
//! cursor, IME text and the scrollbar. The terminal background itself is the parent's (so a
//! file drag can tint it).

use super::{GridGeometry, LINE_THICKNESS, PreparedCursor, PreparedFrame, paint_decoration};
use gpui::{
    App, BorderStyle, Bounds, Corners, Hsla, Pixels, ShapedLine, TextAlign, Window, fill, outline,
    point, px, quad, size,
};
use moorline_api::term::CursorShape;

/// Width of bar and underline cursors.
const CURSOR_THICKNESS: Pixels = px(2.);

pub(crate) fn paint_frame(frame: &PreparedFrame, window: &mut Window, cx: &mut App) {
    paint_fills(frame, window);
    paint_images(frame, false, window);
    for (highlight, color) in &frame.highlights {
        window.paint_quad(fill(*highlight, *color));
    }
    let (passing, resting) = match &frame.cursor {
        Some(cursor) if cursor.on_its_way => (Some(cursor), None),
        cursor => (None, cursor.as_ref()),
    };
    if let Some(cursor) = passing {
        paint_cursor(cursor, &frame.geometry, window, cx);
    }
    paint_text(frame, window, cx);
    paint_images(frame, true, window);
    if let Some(underline) = frame.link_underline {
        window.paint_quad(fill(underline, frame.foreground));
    }
    if let Some(cursor) = resting {
        paint_cursor(cursor, &frame.geometry, window, cx);
    }
    paint_marked(frame, window, cx);
    if let Some((thumb, color)) = frame.scrollbar {
        let radius = Corners::all(thumb.size.width / 2.0);
        window.paint_quad(quad(
            thumb,
            radius,
            color,
            px(0.),
            Hsla::transparent_black(),
            BorderStyle::Solid,
        ));
    }
}

fn paint_fills(frame: &PreparedFrame, window: &mut Window) {
    let geometry = &frame.geometry;
    for (row, prepared) in &frame.rows {
        for cell in &prepared.fills {
            let bounds = geometry.cells_bounds(*row, cell.col, cell.cells);
            window.paint_quad(fill(bounds, cell.color));
        }
    }
}

fn paint_text(frame: &PreparedFrame, window: &mut Window, cx: &mut App) {
    let geometry = &frame.geometry;
    for (row, prepared) in &frame.rows {
        let top = geometry.row_top(*row);
        for text in &prepared.texts {
            let origin = point(geometry.col_left(text.col), top);
            paint_line(&text.line, origin, geometry.cell.height, window, cx);
        }
        for decoration in &prepared.decorations {
            paint_decoration(geometry, *row, decoration, frame.baseline, window);
        }
    }
}

fn paint_line(
    line: &ShapedLine,
    origin: gpui::Point<Pixels>,
    height: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    if let Err(error) = line.paint(origin, height, TextAlign::Left, None, window, cx) {
        tracing::debug!(%error, "terminal text could not be painted");
    }
}

fn paint_images(frame: &PreparedFrame, above_text: bool, window: &mut Window) {
    for image in frame.images.iter().filter(|i| i.above_text == above_text) {
        let texture = image.texture.clone();
        let painted = window.paint_image(
            image.bounds,
            image.bounds,
            Corners::default(),
            texture,
            0,
            false,
        );
        if let Err(error) = painted {
            tracing::debug!(%error, "terminal image could not be painted");
        }
    }
}

fn paint_cursor(
    cursor: &PreparedCursor,
    geometry: &GridGeometry,
    window: &mut Window,
    cx: &mut App,
) {
    let b = cursor.bounds;
    match cursor.shape {
        CursorShape::Hidden => {}
        CursorShape::Block if cursor.filled => {
            window.paint_quad(fill(b, cursor.color));
            // The character under it belongs to its cell, which it has not reached on its way.
            if let Some(glyph) = cursor.glyph.as_ref().filter(|_| !cursor.on_its_way) {
                paint_line(glyph, b.origin, geometry.cell.height, window, cx);
            }
        }
        CursorShape::Block => window.paint_quad(outline(b, cursor.color, BorderStyle::Solid)),
        CursorShape::Underline => {
            let bar = Bounds::new(
                point(b.left(), b.bottom() - CURSOR_THICKNESS),
                size(b.size.width, CURSOR_THICKNESS),
            );
            window.paint_quad(fill(bar, cursor.color));
        }
        CursorShape::Bar => {
            let bar = Bounds::new(b.origin, size(CURSOR_THICKNESS, b.size.height));
            window.paint_quad(fill(bar, cursor.color));
        }
    }
}

/// IME composition over the cursor, underlined.
fn paint_marked(frame: &PreparedFrame, window: &mut Window, cx: &mut App) {
    let Some(marked) = &frame.marked else {
        return;
    };
    window.paint_quad(fill(marked.bounds, frame.background));
    paint_line(
        &marked.line,
        marked.bounds.origin,
        frame.geometry.cell.height,
        window,
        cx,
    );
    let under = Bounds::new(
        point(
            marked.bounds.left(),
            marked.bounds.bottom() - LINE_THICKNESS,
        ),
        size(marked.bounds.size.width, LINE_THICKNESS),
    );
    window.paint_quad(fill(under, frame.foreground));
}
