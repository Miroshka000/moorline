//! Images on the grid (Sixel, Kitty, iTerm2) as `ImagePlacement`s.
//!
//! wezterm slices an image into one piece per cell, each with texture coordinates. Pieces that
//! continue each other (same image and placement, touching edges) are grouped back into one
//! placement; a placement cut by the viewport edge is followed into the rows beyond it, so its
//! top-left cell may lie above the viewport. Pixels are cropped to the part of the image the
//! placement shows (Kitty source rectangles) and decoded once per image and crop.

use super::image_cache::{ImageCache, ImageKey};
use super::text::for_each_line;
use super::viewport::to_row;
use moorline_api::term::ImagePlacement;
use std::collections::HashMap;
use std::ops::Range;
use wezterm_term::image::ImageCell;
use wezterm_term::{Screen, StableRowIndex};

/// Rows followed past the viewport edge to find where a cut placement starts or ends.
const MAX_EXTENT_ROWS: isize = 1024;
/// Texture coordinates this close continue each other.
const EPSILON: f32 = 1e-3;

/// One image piece found in a cell.
struct Piece {
    row: StableRowIndex,
    col: usize,
    cell: ImageCell,
}

/// The placements that show in `rows` (stable rows of the viewport, `top` first), top to
/// bottom, left to right, lower planes first.
pub(super) fn placements(
    screen: &mut Screen,
    rows: Range<StableRowIndex>,
    cache: &mut ImageCache,
) -> Vec<ImagePlacement> {
    let mut pieces = collect(screen, rows.clone());
    extend(screen, &mut pieces, &rows);
    let mut used = Vec::new();
    let mut placed = Vec::new();
    for group in group(&pieces) {
        if !group.iter().any(|&i| rows.contains(&pieces[i].row)) {
            continue;
        }
        if let Some((placement, key)) = place(&pieces, &group, rows.start, cache) {
            placed.push(placement);
            used.push(key);
        }
    }
    cache.retain(&used);
    placed.sort_by_key(|image| (image.row, image.col, image.z_index, image.image_id));
    placed
}

fn collect(screen: &mut Screen, rows: Range<StableRowIndex>) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for_each_line(screen, rows, |row, line| {
        for cell in line.visible_cells() {
            for image in cell.attrs().images().unwrap_or_default() {
                pieces.push(Piece {
                    row,
                    col: cell.cell_index(),
                    cell: image,
                });
            }
        }
    });
    pieces
}

/// Follows images on the first or last viewport row into the rows beyond.
fn extend(screen: &mut Screen, pieces: &mut Vec<Piece>, rows: &Range<StableRowIndex>) {
    let edges = [(rows.start, -1), (rows.end - 1, 1)];
    for (edge, step) in edges {
        if !pieces.iter().any(|piece| piece.row == edge) {
            continue;
        }
        let mut row = edge + step;
        while (row - edge).abs() <= MAX_EXTENT_ROWS {
            let found = collect(screen, row..row + 1);
            if found.is_empty() {
                break;
            }
            pieces.extend(found);
            row += step;
        }
    }
}

/// Indices of pieces that continue each other, one group per placement.
fn group(pieces: &[Piece]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..pieces.len()).collect();
    let mut at: HashMap<(StableRowIndex, usize), Vec<usize>> = HashMap::new();
    for (index, piece) in pieces.iter().enumerate() {
        at.entry((piece.row, piece.col)).or_default().push(index);
    }
    for (index, piece) in pieces.iter().enumerate() {
        for next in [(piece.row, piece.col + 1), (piece.row + 1, piece.col)] {
            for &other in at.get(&next).into_iter().flatten() {
                if continues(piece, &pieces[other]) {
                    let (a, b) = (root(&mut parent, index), root(&mut parent, other));
                    parent[a] = b;
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for index in 0..pieces.len() {
        groups
            .entry(root(&mut parent, index))
            .or_default()
            .push(index);
    }
    groups.into_values().collect()
}

fn root(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

/// `b` is the right or lower neighbour of `a` and continues the same placement.
fn continues(a: &Piece, b: &Piece) -> bool {
    let (a_cell, b_cell) = (&a.cell, &b.cell);
    let same = a_cell.image_data().hash() == b_cell.image_data().hash()
        && a_cell.image_id() == b_cell.image_id()
        && a_cell.placement_id() == b_cell.placement_id()
        && a_cell.z_index() == b_cell.z_index();
    let close = |x: f32, y: f32| (x - y).abs() < EPSILON;
    let (a_tl, a_br, b_tl) = (a_cell.top_left(), a_cell.bottom_right(), b_cell.top_left());
    let touches = if b.row == a.row {
        close(*a_br.x, *b_tl.x) && close(*a_tl.y, *b_tl.y)
    } else {
        close(*a_br.y, *b_tl.y) && close(*a_tl.x, *b_tl.x)
    };
    same && touches
}

fn place(
    pieces: &[Piece],
    group: &[usize],
    top: StableRowIndex,
    cache: &mut ImageCache,
) -> Option<(ImagePlacement, ImageKey)> {
    let first = &pieces[*group.first()?].cell;
    let mut cells = (isize::MAX, isize::MIN, usize::MAX, 0);
    let mut texture = [1.0_f32, 1.0, 0.0, 0.0];
    for piece in group.iter().map(|&i| &pieces[i]) {
        cells = (
            cells.0.min(piece.row),
            cells.1.max(piece.row),
            cells.2.min(piece.col),
            cells.3.max(piece.col),
        );
        let (tl, br) = (piece.cell.top_left(), piece.cell.bottom_right());
        texture = [
            texture[0].min(*tl.x),
            texture[1].min(*tl.y),
            texture[2].max(*br.x),
            texture[3].max(*br.y),
        ];
    }
    let (key, image) = cache.get(first.image_data(), texture)?;
    let span = |from: usize, to: usize| u16::try_from(to - from + 1).unwrap_or(u16::MAX);
    let row_span = usize::try_from(cells.1 - cells.0).unwrap_or(0);
    let placement = ImagePlacement {
        image_id: image.id,
        row: to_row(cells.0, top),
        col: u16::try_from(cells.2).unwrap_or(u16::MAX),
        cols: span(cells.2, cells.3),
        rows: span(0, row_span),
        z_index: first.z_index(),
        rgba: image.rgba,
        width_px: image.width,
        height_px: image.height,
    };
    Some((placement, key))
}
