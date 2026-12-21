//! moorline-app: the desktop window and the headless agent host. Owners: P9 app-shell, I2.
//!
//! - [`launch`]: the command line, the core on the real backends (`moorline_core::open`, or
//!   in-memory fakes with feature `fake`), then the window ([`launch::run_gui`]) or
//!   `--headless-agent` ([`launch::run_headless`]); [`bridge`] serves the agent socket.
//! - [`shell`], [`unlock`], [`workspace`]: the window's views; [`approvals`] and
//!   [`interaction`] are the app's `Approver` and `Interaction`.
//! - [`sidebar`]: the left column (pages of [`sections`] and the hosts); terminals are the
//!   `moorline-ui-term` view, pages and the right panel ([`side_panel`]) are panels of
//!   `moorline-ui-panels`.

rust_i18n::i18n!("locales", fallback = "en");

pub mod agent_modes;
pub mod app_files;
pub mod approvals;
pub mod brand;
pub mod bridge;
pub mod confirm;
pub mod hosts;
pub mod interaction;
pub mod launch;
pub mod layout;
pub mod motion;
pub mod palette;
pub mod prefs;
pub mod sections;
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
