//! moorline-term: the terminal side of Moorline that does not draw.
//!
//! - [`WeztermTerminals`] / [`WeztermTerminal`]: `TerminalFactory` and `TerminalModel` on
//!   wezterm-term (styled runs, damage, events, selection, search, OSC 133 zones, images, input
//!   encoding including the kitty keyboard protocol).
//! - [`TuiProfileSet`]: `TuiProfiles` with the built-in button profiles (`profiles/*.toml`) and
//!   the user's own, plus the key notation ([`parse_keys`]).
//! - [`PtyShells`]: `LocalShellSpawner` on portable-pty, the same `ShellHandle` as an SSH shell.
//!
//! Contracts live in `moorline_api::term`; this crate is owned by package P5 (see PLAN.md).

mod local_shell;
mod sync;
mod terminal;
mod tui;

pub use local_shell::PtyShells;
pub use terminal::{WeztermTerminal, WeztermTerminals};
pub use tui::{ProfileProblem, TuiProfileSet, parse_keys};
