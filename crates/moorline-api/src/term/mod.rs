//! Terminal emulator model. `moorline-term` implements [`TerminalModel`] on top of
//! `wezterm-term`; `moorline-ui-term` renders it with gpui. Neither crate may import
//! the other: they meet only here. Coordinates: `row` 0 = top of the *viewport*,
//! negative rows reach into scrollback via [`TerminalModel::scroll_offset`].
//!
//! Threading: a model is `Send` but not `Sync`. The view keeps it behind a `Mutex`; the output
//! task feeds [`TerminalModel::advance`] at most [`ADVANCE_CHUNK_BYTES`] at a time and releases
//! the lock between chunks, so rendering never waits behind a large burst of output.

mod events;
mod grid;
mod input;
mod local_shell;
mod selection;
mod style;
mod terminal;
mod tui;

pub use events::*;
pub use grid::*;
pub use input::*;
pub use local_shell::*;
pub use selection::*;
pub use style::*;
pub use terminal::*;
pub use tui::*;

/// Largest slice of output fed to [`TerminalModel::advance`] under one lock.
pub const ADVANCE_CHUNK_BYTES: usize = 64 * 1024;
