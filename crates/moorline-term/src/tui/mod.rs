//! Button profiles for full-screen TUI apps: which profile matches the running app and what
//! bytes a button sends. Format of a profile file: see `profile_file.rs`; key notation: see
//! [`parse_keys`].

mod builtin;
mod error;
mod label;
mod matcher;
mod notation;
mod problem;
mod profile_file;
mod profile_set;

#[cfg(test)]
mod tests;

pub use notation::parse_keys;
pub use problem::ProfileProblem;
pub use profile_set::TuiProfileSet;
