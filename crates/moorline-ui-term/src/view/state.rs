//! Parts of the view's state that change together.

use super::HoveredLink;
use super::SelectionDrag;
use super::scroll_glide::ScrollGlide;
use super::theme_colours::ThemeColours;
use crate::render::{
    CellMetrics, CursorGlide, GridGeometry, ImageCache, PreparedFrame, RowCache, ScrollbarLayout,
    Snapshot, TerminalFont,
};
use crate::shell::ShellWriter;
use gpui::{Pixels, Point, Task};
use moorline_api::ssh::SessionLease;
use moorline_api::term::MouseButton;
use std::rc::Rc;
use std::time::Instant;

/// The running shell: its input, the session lease and which start it is.
#[derive(Default)]
pub(super) struct ShellRun {
    pub writer: Option<ShellWriter>,
    pub lease: Option<SessionLease>,
    /// Bumped on every shell start: results of an older shell are ignored.
    pub generation: u64,
    /// The session went through `Reconnecting` since the shell started.
    pub saw_reconnect: bool,
    pub last_auto_reopen: Option<Instant>,
    /// Opening, output, input and exit tasks of the current shell.
    pub tasks: Vec<Task<()>>,
}

/// Where the grid is and what the last frames were drawn with.
#[derive(Default)]
pub(super) struct DrawState {
    pub font: Option<TerminalFont>,
    pub cell: Option<CellMeasure>,
    pub geometry: Option<GridGeometry>,
    pub snapshot: Option<Snapshot>,
    pub row_cache: RowCache,
    pub image_cache: ImageCache,
    pub frame: Option<Rc<PreparedFrame>>,
    /// The cursor's way from cell to cell.
    pub cursor_glide: CursorGlide,
    pub scrollbar: Option<ScrollbarLayout>,
    /// The theme colours the model was told last.
    pub theme_colours: Option<ThemeColours>,
}

/// Cell measured for one font.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CellMeasure {
    pub font: TerminalFont,
    pub metrics: CellMetrics,
}

/// The pointer over the grid.
#[derive(Default)]
pub(super) struct PointerState {
    pub position: Option<Point<Pixels>>,
    pub selection: Option<SelectionDrag>,
    /// The selection is a rectangle (Alt+drag).
    pub block_selection: bool,
    pub hovered_link: Option<HoveredLink>,
    /// Part of a wheel line not scrolled yet (trackpads).
    pub scroll_remainder: f32,
    /// The way the wheel sent the scrollback, while it lasts.
    pub scroll_glide: Option<ScrollGlide>,
    /// Button pressed while a full-screen app reports the mouse.
    pub report_button: Option<MouseButton>,
    /// Pointer offset inside the scrollbar thumb while dragging it.
    pub scrollbar_drag: Option<Pixels>,
    pub autoscroll: Option<Task<()>>,
}
