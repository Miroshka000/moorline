//! moorline-app: the desktop window and the headless agent host. Owner: P9 app-shell.
//!
//! - [`launch`]: the command line, then the window ([`launch::run_gui`]) or
//!   `--headless-agent` ([`launch::run_headless`]).
//! - [`shell`], [`unlock`], [`workspace`]: the window's views; [`approvals`] and
//!   [`interaction`] are the app's `Approver` and `Interaction`.
//! - Panels of `moorline-ui-panels` and the terminal view of `moorline-ui-term` are wired in
//!   round 2; until then [`terminal`] draws terminals and [`side_panel`] shows empty panels.

rust_i18n::i18n!("locales", fallback = "en");

pub mod agent_modes;
pub mod app_files;
pub mod approvals;
pub mod bridge;
pub mod confirm;
pub mod headless;
pub mod hosts;
pub mod interaction;
pub mod launch;
pub mod layout;
pub mod palette;
pub mod prefs;
pub mod services;
pub mod settings_ui;
pub mod shell;
pub mod side_panel;
pub mod sidebar;
pub mod status;
pub mod terminal;
pub mod theme;
pub mod unlock;
pub mod workspace;

pub use launch::run;

#[cfg(test)]
mod scenario_tests;
