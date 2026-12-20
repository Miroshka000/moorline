use super::StyledRun;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSize {
    pub cols: u16,
    pub rows: u16,
    pub cell_width_px: u16,
    pub cell_height_px: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub row: i64,
    pub runs: Vec<StyledRun>,
    /// Soft-wrapped into the next line (selection/copy joins them).
    pub wrapped: bool,
}

/// An image placed on the grid (Sixel, Kitty graphics, iTerm2 inline).
#[derive(Debug, Clone)]
pub struct ImagePlacement {
    pub image_id: u64,
    /// Cell where the top-left corner sits (viewport coords, may be negative).
    pub row: i64,
    pub col: u16,
    pub cols: u16,
    pub rows: u16,
    pub z_index: i32,
    /// Decoded RGBA8, shared; `image_id` stays stable so the view can cache the texture.
    pub rgba: Arc<Vec<u8>>,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Bar,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: i64,
    pub col: u16,
    pub shape: CursorShape,
    pub blinking: bool,
}

/// What changed since the last [`super::TerminalModel::take_damage`].
#[derive(Debug, Clone, Default)]
pub struct Damage {
    pub full: bool,
    pub rows: Vec<i64>,
    pub scrolled_by: i64,
}
